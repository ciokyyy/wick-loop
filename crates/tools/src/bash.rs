use std::fs;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;

use crate::greprewrite;
use crate::intercept;
use crate::tag::{content_hash, line_count};
use crate::{ToolError, ToolOutput, ToolResult, Toolbox};

const DEFAULT_TIMEOUT_SECS: u64 = 120;
const MAX_TIMEOUT_SECS: u64 = 600;
const VIEW_LINES: usize = 10;
const REWRITE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Deserialize)]
struct BashArgs {
    command: String,
    #[serde(default)]
    timeout: Option<u64>,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    raw: bool,
}

pub async fn run(toolbox: &Toolbox, args: &Value) -> ToolResult<ToolOutput> {
    let args: BashArgs = serde_json::from_value(args.clone())?;
    if args.command.trim().is_empty() {
        return Err(ToolError::msg("command is required"));
    }
    if toolbox.is_scout() {
        if let Some(reason) = intercept::scout_blocked(&args.command) {
            return Err(ToolError::msg(format!(
                "Blocked: {reason}\nCommand not run: {}",
                args.command.trim()
            )));
        }
    }
    if let Some(rule) = intercept::blocked(&args.command) {
        return Err(ToolError::msg(format!(
            "Blocked: {}\nCommand not run: {}\nUse the {} tool instead.",
            rule.message,
            args.command.trim(),
            rule.tool
        )));
    }
    if args.background {
        let started = toolbox
            .background()
            .spawn(
                &grep_to_rg(&args.command, greprewrite::rg_on_path()),
                &toolbox.env_prelude(),
            )
            .await?;
        return Ok(ToolOutput::structured(
            started.text,
            json!({
                "code": 0, "ok": true, "timed_out": false, "signal": Value::Null,
                "stdout": "", "stderr": "", "stdout_truncated": false,
                "stderr_truncated": false, "bg_id": started.id,
            }),
        ));
    }
    let timeout = toolbox.call_secs(args.timeout, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
    let output = foreground(toolbox, &args.command, timeout, args.raw).await?;
    if let Some(data) = output.data.as_ref() {
        let ok = data["ok"].as_bool().unwrap_or(false);
        let timed_out = data["timed_out"].as_bool().unwrap_or(false);
        let stdout = data["stdout"].as_str().unwrap_or("");
        let stdout_truncated = data["stdout_truncated"].as_bool().unwrap_or(false);
        feed_views(
            toolbox,
            &args.command,
            stdout,
            ok && !timed_out,
            stdout_truncated,
        );
    }
    Ok(output)
}

fn grep_to_rg(command: &str, rg: bool) -> String {
    match rg.then(|| greprewrite::rewrite(command)).flatten() {
        Some(rewritten) => rewritten,
        None => command.to_string(),
    }
}

async fn prepare(command: &str, rg: bool, raw: bool) -> String {
    let command = grep_to_rg(command, rg);
    if raw {
        return command;
    }
    let rewritten = rtk_rewrite(&command).await;
    if !rg && rewritten.contains("rtk rg") {
        command
    } else {
        rewritten
    }
}

/// Asks `rtk rewrite` for the token-compressed form of the command. Exit 0 or 3 means rtk has one
/// and prints it; anything else (rtk missing, a timeout, an empty answer) leaves the command as
/// written.
async fn rtk_rewrite(command: &str) -> String {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed == "rtk" || trimmed.starts_with("rtk ") {
        return command.to_string();
    }
    let asked = tokio::process::Command::new("rtk")
        .arg("rewrite")
        .arg(trimmed)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let Ok(Ok(asked)) = tokio::time::timeout(REWRITE_TIMEOUT, asked).await else {
        return command.to_string();
    };
    if !matches!(asked.status.code(), Some(0) | Some(3)) {
        return command.to_string();
    }
    let rewritten = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    if rewritten.is_empty() {
        command.to_string()
    } else {
        rewritten
    }
}

async fn drain(mut pipe: impl AsyncReadExt + Unpin, cap: usize) -> std::io::Result<(String, bool)> {
    let mut kept = Vec::new();
    let mut truncated = false;
    let mut chunk = [0u8; 8192];
    loop {
        let read = pipe.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        if kept.len() < cap {
            let take = (cap - kept.len()).min(read);
            kept.extend_from_slice(&chunk[..take]);
            if take < read {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }
    Ok((String::from_utf8_lossy(&kept).into_owned(), truncated))
}

pub(crate) async fn foreground(
    toolbox: &Toolbox,
    command: &str,
    timeout_secs: u64,
    raw: bool,
) -> ToolResult<ToolOutput> {
    let command = prepare(command, greprewrite::rg_on_path(), raw).await;
    let mut cmd = tokio::process::Command::new("sh");
    cmd.arg("-c")
        .arg(format!("{}{command}", toolbox.env_prelude()))
        .current_dir(toolbox.root())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    toolbox.apply_session_env(&mut cmd);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn()?;
    let pid = child.id().unwrap_or(0);
    let stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| ToolError::msg("failed to capture bash stdout"))?;
    let stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| ToolError::msg("failed to capture bash stderr"))?;
    let cap = toolbox.max_output_bytes();
    let out_reader = tokio::spawn(drain(stdout_pipe, cap));
    let err_reader = tokio::spawn(drain(stderr_pipe, cap));
    let waited = tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await;
    let (status, timed_out) = match waited {
        Ok(status) => {
            let status = status?;
            kill_group(pid);
            (Some(status), false)
        }
        Err(_) => {
            kill_group(pid);
            let _ = child.wait().await;
            (None, true)
        }
    };
    let (out_result, err_result) = tokio::join!(out_reader, err_reader);
    let (stdout, stdout_truncated) =
        out_result.map_err(|e| ToolError::msg(format!("bash stdout reader failed: {e}")))??;
    let (stderr, stderr_truncated) =
        err_result.map_err(|e| ToolError::msg(format!("bash stderr reader failed: {e}")))??;
    let signal = status.and_then(exit_signal);
    let code = if timed_out {
        -1
    } else {
        status.and_then(|s| s.code()).unwrap_or(-1)
    };
    let ok = code == 0 && !timed_out;
    let header = if timed_out {
        format!("timeout after {timeout_secs}s (process group killed)\n")
    } else {
        format!("exit code: {}\n", exit_label(code, signal))
    };
    let mut text = format!("{header}{stdout}");
    if stdout_truncated {
        text.push_str("\n[stdout truncated]\n");
    }
    if !stderr.is_empty() || stderr_truncated {
        text.push_str("\nstderr:\n");
        text.push_str(&stderr);
        if stderr_truncated {
            text.push_str("\n[stderr truncated]\n");
        }
    }
    Ok(ToolOutput::structured(
        text,
        json!({
            "code": code, "ok": ok, "timed_out": timed_out, "signal": signal,
            "stdout": stdout, "stderr": stderr, "stdout_truncated": stdout_truncated,
            "stderr_truncated": stderr_truncated, "bg_id": Value::Null,
        }),
    ))
}

fn exit_signal(status: std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal()
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

fn exit_label(code: i32, signal: Option<i32>) -> String {
    if let Some(signal) = signal {
        format!("terminated by signal {signal}")
    } else {
        code.to_string()
    }
}

pub(crate) fn kill_group(pid: u32) {
    #[cfg(unix)]
    if pid > 0 {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

pub(crate) fn reap_group(pid: u32) {
    #[cfg(unix)]
    if pid > 0 {
        unsafe {
            libc::waitpid(pid as i32, std::ptr::null_mut(), 0);
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

pub(crate) fn reap_zombies() {
    #[cfg(unix)]
    while unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } > 0 {}
}

type View = (String, Option<Vec<u32>>);

fn feed_views(toolbox: &Toolbox, command: &str, body: &str, ok: bool, truncated: bool) {
    if !ok || truncated || !intercept::is_single_command(command) {
        return;
    }
    let mut parts = command.split_whitespace();
    let Some(program) = parts.next() else {
        return;
    };
    let rest: Vec<&str> = parts.collect();
    let view = match program {
        "cat" => whole_file(&rest),
        "head" => head_tail(&rest, false),
        "tail" => head_tail(&rest, true),
        "sed" => sed_view(&rest),
        "grep" => grep_view(&rest, body),
        _ => None,
    };
    if let Some((path, lines)) = view {
        record(toolbox, &path, lines);
    }
}

fn whole_file(args: &[&str]) -> Option<View> {
    let path = args.iter().find(|arg| !arg.starts_with('-'))?;
    Some((clean(path), None))
}

fn head_tail(args: &[&str], from_tail: bool) -> Option<View> {
    let mut count = VIEW_LINES;
    let mut path = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index];
        if arg == "-n" {
            count = args.get(index + 1)?.parse().ok()?;
            index += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix('-') {
            if let Ok(parsed) = value.parse() {
                count = parsed;
            }
        } else if path.is_none() {
            path = Some(clean(arg));
        }
        index += 1;
    }
    let path = path?;
    let text = String::from_utf8(fs::read(&path).ok()?).ok()?;
    let total = line_count(&text).max(1);
    let count = count.min(total);
    if from_tail {
        let start = total + 1 - count;
        Some((path, Some((start as u32..=total as u32).collect())))
    } else {
        Some((path, Some((1..=count as u32).collect())))
    }
}

fn sed_view(args: &[&str]) -> Option<View> {
    if args.first().copied() != Some("-n") {
        return None;
    }
    let expression = args.get(1)?.trim_matches(|c| c == '\'' || c == '"');
    let (start, end): (usize, usize) = match expression.split_once(',') {
        Some((start, end)) => (start.parse().ok()?, end.parse().ok()?),
        None => {
            let line = expression.parse().ok()?;
            (line, line)
        }
    };
    let path = clean(args.get(2)?);
    Some((path, Some((start as u32..=end.max(start) as u32).collect())))
}

fn grep_view(args: &[&str], body: &str) -> Option<View> {
    let (flags, operands): (Vec<&str>, Vec<&str>) =
        args.iter().partition(|arg| arg.starts_with('-'));
    if operands.len() != 2 || !flags.iter().any(|flag| numbers_lines(flag)) {
        return None;
    }
    let lines: Vec<u32> = body
        .lines()
        .filter_map(|line| line.split_once(':')?.0.parse().ok())
        .collect();
    (!lines.is_empty()).then(|| (clean(operands[1]), Some(lines)))
}

fn numbers_lines(flag: &str) -> bool {
    flag == "--line-number"
        || (!flag.starts_with("--")
            && flag.contains('n')
            && flag[1..].chars().all(|c| "nivwxFEsaoz".contains(c)))
}

fn clean(raw: &str) -> String {
    raw.trim_matches(|c| c == '\'' || c == '"').to_string()
}

fn record(toolbox: &Toolbox, raw: &str, lines: Option<Vec<u32>>) {
    let Ok(path) = toolbox.jail().resolve_any(raw) else {
        return;
    };
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return;
    };
    let hash = content_hash(&bytes);
    let count = line_count(&text) as u32;
    match lines {
        None => toolbox.seen().record_range(&path, &hash, 1, count),
        Some(lines) => toolbox.seen().record(
            &path,
            &hash,
            lines.into_iter().filter(|line| *line <= count),
        ),
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn rtk_rewrite_leaves_rtk_empty_and_missing_rtk_alone() {
        for command in ["", "  ", "rtk git status", "rtk bypass git diff"] {
            assert_eq!(super::rtk_rewrite(command).await, command);
        }
    }

    #[tokio::test]
    async fn grep_runs_as_rg_when_rg_exists_and_rtk_never_gets_a_missing_rg() {
        let command = "grep -rn 'a\\|b' src";
        assert!(super::prepare(command, true, false)
            .await
            .contains("rg -n -e 'a|b' src"));
        assert!(!super::prepare(command, false, false)
            .await
            .contains("rtk rg"));
        assert_eq!(
            super::prepare("rg foo src", false, false).await,
            "rg foo src"
        );
        assert_eq!(
            super::prepare(command, true, true).await,
            "rg -n -e 'a|b' src"
        );
    }
    #[cfg(unix)]
    mod unix_streams {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;
        use std::path::Path;

        use serde_json::json;

        use super::super::{content_hash, run};
        use crate::{ToolConfig, Toolbox};

        fn script(dir: &Path, name: &str, body: &str) {
            fs::create_dir_all(dir).unwrap();
            let path = dir.join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            let mut permissions = fs::metadata(&path).unwrap().permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&path, permissions).unwrap();
        }

        fn toolbox_with_bin(
            dir: &Path,
            bin: Option<&Path>,
            max_output_bytes: Option<usize>,
        ) -> Toolbox {
            let root = dir.join("project");
            fs::create_dir_all(&root).unwrap();
            let mut config = ToolConfig::new(&root, dir.join("spill"));
            config.env_file = None;
            if let Some(bin) = bin {
                let mut path = bin.display().to_string();
                if let Ok(existing) = std::env::var("PATH") {
                    path.push(':');
                    path.push_str(&existing);
                }
                config.project_env.insert("PATH".into(), path);
            }
            if let Some(cap) = max_output_bytes {
                config.max_output_bytes = cap;
            }
            Toolbox::new(config).unwrap()
        }

        #[tokio::test]
        async fn separate_streams_and_stdout_only_views() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            for name in ["grep", "rg"] {
                script(&bin, name, "printf '1:fake\\n' >&2\nprintf '3:foo3\\n'");
            }
            let toolbox = toolbox_with_bin(dir.path(), Some(&bin), None);
            let path = toolbox.root().join("views.txt");
            fs::write(&path, "foo1\nfoo2\nfoo3\n").unwrap();

            let output = run(
                &toolbox,
                &json!({"command": "grep -n foo3 views.txt", "raw": true}),
            )
            .await
            .unwrap();
            let data = output.data.as_ref().unwrap();
            assert_eq!(data["stdout"], "3:foo3\n");
            assert_eq!(data["stderr"], "1:fake\n");
            assert!(output.text.contains("stderr:\n1:fake"), "{}", output.text);

            let bytes = fs::read(&path).unwrap();
            let hash = content_hash(&bytes);
            assert_eq!(toolbox.seen().unseen(&path, &hash, &[1]), Some(vec![1]));
            assert_eq!(toolbox.seen().unseen(&path, &hash, &[3]), Some(Vec::new()));
        }

        #[tokio::test]
        async fn raw_skips_rtk_rewrite() {
            let dir = tempfile::tempdir().unwrap();
            let bin = dir.path().join("bin");
            script(
                &bin,
                "rtk",
                "case \"$2\" in\n  'echo original') printf '%s\\n' 'echo REWRITTEN' ;;\n  *) printf '%s\\n' \"$2\" ;;\nesac",
            );
            let toolbox = toolbox_with_bin(dir.path(), Some(&bin), None);
            let previous = std::env::var("PATH").unwrap_or_default();
            std::env::set_var("PATH", format!("{}:{previous}", bin.display()));
            let rewritten = run(&toolbox, &json!({"command": "echo original"}))
                .await
                .unwrap();
            let raw = run(&toolbox, &json!({"command": "echo original", "raw": true}))
                .await
                .unwrap();
            std::env::set_var("PATH", previous);
            assert_eq!(rewritten.data.as_ref().unwrap()["stdout"], "REWRITTEN\n");
            assert_eq!(raw.data.as_ref().unwrap()["stdout"], "original\n");
        }

        #[tokio::test]
        async fn noisy_stderr_drains_past_cap_to_eof() {
            let dir = tempfile::tempdir().unwrap();
            let toolbox = toolbox_with_bin(dir.path(), None, Some(64));
            let output = run(
                &toolbox,
                &json!({
                    "command": "set -e; head -c 4096 /dev/zero | tr '\\000' x >&2; printf after",
                    "raw": true
                }),
            )
            .await
            .unwrap();
            let data = output.data.as_ref().unwrap();
            assert_eq!(data["code"], 0);
            assert_eq!(data["stdout"], "after");
            assert_eq!(data["stderr_truncated"], true);
            assert_eq!(data["stderr"].as_str().unwrap().len(), 64);
            assert!(
                output.text.contains("[stderr truncated]"),
                "{}",
                output.text
            );
        }
    }
}
