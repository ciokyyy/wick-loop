use std::collections::HashMap;
use std::path::{Component, Path as FsPath, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;
use utoipa::ToSchema;
use wick_core::events::{EventKind, SessionEvent};

use crate::state::AppState;

const MAX_DIFF_BYTES: usize = 12 * 1024;
const MAX_WORKING_TREE_FILES: usize = 50;
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_UNTRACKED_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct FilesQuery {
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionFilesDto {
    pub source: String,
    pub is_git_repo: bool,
    pub files: Vec<SessionFileEntryDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionFileEntryDto {
    pub path: String,
    pub status: String,
    pub added: u32,
    pub removed: u32,
    pub diff: String,
    pub truncated: bool,
}

#[utoipa::path(
    get,
    path = "/api/sessions/{id}/files",
    params(
        ("id" = String, Path, description = "Session id"),
        ("source" = Option<String>, Query, description = "session (default) or working_tree")
    ),
    responses(
        (status = 200, description = "files touched by the session or in its working tree", body = SessionFilesDto),
        (status = 400, description = "unknown source"),
        (status = 404, description = "session not found")
    )
)]
pub async fn list_session_files(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Query(query): Query<FilesQuery>,
) -> Result<Json<SessionFilesDto>, (StatusCode, String)> {
    let meta = state.sessions.get(&session_id).await.ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            format!("Session {session_id} not found"),
        )
    })?;
    let root = state
        .projects
        .get(&meta.project_id)
        .await
        .map(|project| project.root);
    let source = query.source.as_deref().unwrap_or("session");
    match source {
        "session" => {
            let log = state
                .get_event_log(&session_id)
                .await
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
            let events = log
                .replay(None)
                .await
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
            let files = collect_session_files(&events, root.as_deref());
            let is_git_repo = match root.as_deref() {
                Some(root) => is_git_repo(root).await,
                None => false,
            };
            Ok(Json(SessionFilesDto {
                source: "session".to_string(),
                is_git_repo,
                files,
            }))
        }
        "working_tree" => match root.as_deref() {
            Some(root) => match working_tree_files(root).await {
                Some(files) => Ok(Json(SessionFilesDto {
                    source: "working_tree".to_string(),
                    is_git_repo: true,
                    files,
                })),
                None => Ok(Json(SessionFilesDto {
                    source: "working_tree".to_string(),
                    is_git_repo: false,
                    files: Vec::new(),
                })),
            },
            None => Ok(Json(SessionFilesDto {
                source: "working_tree".to_string(),
                is_git_repo: false,
                files: Vec::new(),
            })),
        },
        other => Err((
            StatusCode::BAD_REQUEST,
            format!("Unknown source '{other}'; expected 'session' or 'working_tree'"),
        )),
    }
}

struct Acc {
    path: String,
    status: String,
    added: u32,
    removed: u32,
    diffs: Vec<String>,
}

fn collect_session_files(
    events: &[SessionEvent],
    root: Option<&FsPath>,
) -> Vec<SessionFileEntryDto> {
    let mut started: HashMap<String, (String, Value)> = HashMap::new();
    let mut by_path: HashMap<String, usize> = HashMap::new();
    let mut entries: Vec<Acc> = Vec::new();
    for event in events {
        match event.kind {
            EventKind::ToolStarted => {
                let id = event
                    .data
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let name = event
                    .data
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let input = event.data.get("input").cloned().unwrap_or(Value::Null);
                if !id.is_empty() {
                    started.insert(id, (name, input));
                }
            }
            EventKind::ToolFinished => {
                let id = event
                    .data
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let previous = started.remove(id).unwrap_or_default();
                let name = event
                    .data
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&previous.0);
                let status = event
                    .data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("completed");
                if matches!(status, "failed" | "error") {
                    continue;
                }
                let display = event.data.get("display");
                if is_write_tool(name) {
                    let input = match event.data.get("input") {
                        Some(value) if !value.is_null() => value,
                        _ => &previous.1,
                    };
                    let diff = display
                        .and_then(|display| display.get("diff"))
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if let Some(raw_path) =
                        extract_target_path(input).or_else(|| path_from_diff(diff))
                    {
                        let (added, removed, entry_status) = diff_stats(diff);
                        add_file_entry(
                            &mut entries,
                            &mut by_path,
                            root,
                            &raw_path,
                            entry_status,
                            added,
                            removed,
                            diff,
                        );
                    }
                }
                if let Some(children) = display
                    .and_then(|display| display.get("children"))
                    .and_then(Value::as_array)
                {
                    for child in children {
                        let child_status = child
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("completed");
                        if matches!(child_status, "failed" | "error") {
                            continue;
                        }
                        let Some(files) = child.get("files").and_then(Value::as_array) else {
                            continue;
                        };
                        for file in files {
                            let Some(raw_path) = file.get("path").and_then(Value::as_str) else {
                                continue;
                            };
                            let entry_status =
                                file.get("status").and_then(Value::as_str).unwrap_or("M");
                            let added = file
                                .get("added")
                                .and_then(Value::as_u64)
                                .and_then(|value| u32::try_from(value).ok())
                                .unwrap_or(0);
                            let removed = file
                                .get("removed")
                                .and_then(Value::as_u64)
                                .and_then(|value| u32::try_from(value).ok())
                                .unwrap_or(0);
                            add_file_entry(
                                &mut entries,
                                &mut by_path,
                                root,
                                raw_path,
                                entry_status,
                                added,
                                removed,
                                "",
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
    entries
        .into_iter()
        .map(|acc| {
            let mut diff = acc.diffs.join("\n");
            let mut truncated = false;
            if diff.len() > MAX_DIFF_BYTES {
                diff = truncate_utf8(&diff, MAX_DIFF_BYTES);
                truncated = true;
            }
            SessionFileEntryDto {
                path: acc.path,
                status: acc.status,
                added: acc.added,
                removed: acc.removed,
                diff,
                truncated,
            }
        })
        .collect()
}
#[allow(clippy::too_many_arguments)]
fn add_file_entry(
    entries: &mut Vec<Acc>,
    by_path: &mut HashMap<String, usize>,
    root: Option<&FsPath>,
    raw_path: &str,
    entry_status: &str,
    added: u32,
    removed: u32,
    diff: &str,
) {
    let Some(path) = project_relative(root, raw_path) else {
        return;
    };
    let index = *by_path.entry(path.clone()).or_insert_with(|| {
        entries.push(Acc {
            path: path.clone(),
            status: "M".to_string(),
            added: 0,
            removed: 0,
            diffs: Vec::new(),
        });
        entries.len() - 1
    });
    let acc = &mut entries[index];
    acc.added = acc.added.saturating_add(added);
    acc.removed = acc.removed.saturating_add(removed);
    if entry_status == "D" {
        acc.status = "D".to_string();
    } else if acc.status != "A" && entry_status == "A" {
        acc.status = "A".to_string();
    }
    if !diff.trim().is_empty() {
        acc.diffs.push(diff.to_string());
    }
}

fn is_write_tool(name: &str) -> bool {
    let stripped = name
        .strip_prefix("mcp_wick_")
        .or_else(|| name.strip_prefix("mcp__wick__"))
        .or_else(|| name.strip_prefix("wick_"))
        .unwrap_or(name);
    let short = stripped.rsplit(['/', ':']).next().unwrap_or(stripped);
    matches!(short, "edit" | "write" | "multiedit" | "str_replace")
}

fn extract_target_path(input: &Value) -> Option<String> {
    if let Some(object) = input.as_object() {
        for wrapper in ["arguments", "Arguments"] {
            if let Some(value) = object.get(wrapper) {
                if let Some(path) = extract_target_path(value) {
                    return Some(path);
                }
            }
        }
        for key in ["path", "filePath", "file_path", "file"] {
            if let Some(value) = object.get(key).and_then(Value::as_str) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        for key in ["patch", "text", "input", "content"] {
            if let Some(value) = object.get(key).and_then(Value::as_str) {
                if let Some(path) = patch_header_path(value) {
                    return Some(path);
                }
            }
        }
    }
    if let Some(text) = input.as_str() {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            if let Some(path) = extract_target_path(&parsed) {
                return Some(path);
            }
        }
        return patch_header_path(text);
    }
    None
}

fn patch_header_path(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let header = &rest[..end];
                let path = header.split('#').next().unwrap_or_default().trim();
                if !path.is_empty() {
                    return Some(path.to_string());
                }
            }
        }
    }
    None
}

fn path_from_diff(diff: &str) -> Option<String> {
    let mut deleted = None;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ ") {
            let path = rest.trim();
            if path != "/dev/null" {
                return Some(strip_diff_prefix(path).to_string());
            }
        } else if let Some(rest) = line.strip_prefix("--- ") {
            let path = rest.trim();
            if path != "/dev/null" {
                deleted = Some(strip_diff_prefix(path).to_string());
            }
        }
    }
    deleted
}

fn strip_diff_prefix(path: &str) -> &str {
    path.strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path)
}

fn diff_stats(diff: &str) -> (u32, u32, &'static str) {
    let mut added: u64 = 0;
    let mut removed: u64 = 0;
    let mut new_file = false;
    let mut deleted_file = false;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("--- ") {
            if rest.trim() == "/dev/null" {
                new_file = true;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            if rest.trim() == "/dev/null" {
                deleted_file = true;
            }
            continue;
        }
        if line.starts_with("@@") {
            continue;
        }
        if line.starts_with('+') {
            added = added.saturating_add(1);
        } else if line.starts_with('-') {
            removed = removed.saturating_add(1);
        }
    }
    let status = if deleted_file {
        "D"
    } else if new_file {
        "A"
    } else {
        "M"
    };
    (
        u32::try_from(added).unwrap_or(u32::MAX),
        u32::try_from(removed).unwrap_or(u32::MAX),
        status,
    )
}

fn normalize_lexical(path: &FsPath) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if out.file_name().is_some() {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

fn project_relative(root: Option<&FsPath>, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with("file://") {
        return None;
    }
    let raw_path = FsPath::new(raw);
    if let Some(root) = root {
        let root = normalize_lexical(root);
        let full = if raw_path.is_absolute() {
            normalize_lexical(raw_path)
        } else {
            normalize_lexical(&root.join(raw_path))
        };
        let relative = full.strip_prefix(&root).ok()?;
        if relative.as_os_str().is_empty() {
            return None;
        }
        if !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        {
            return None;
        }
        let parts: Vec<String> = relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        if parts.is_empty() {
            return None;
        }
        return Some(parts.join("/"));
    }
    let normalized = normalize_lexical(raw_path);
    let text = normalized.to_string_lossy().replace('\\', "/");
    (!text.is_empty() && text != ".").then_some(text)
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn cap_diff(diff: String) -> (String, bool) {
    if diff.len() > MAX_DIFF_BYTES {
        (truncate_utf8(&diff, MAX_DIFF_BYTES), true)
    } else {
        (diff, false)
    }
}

async fn run_git(root: &FsPath, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .arg("-c")
        .arg("core.quotepath=false")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(GIT_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

async fn is_git_repo(root: &FsPath) -> bool {
    run_git(root, &["rev-parse", "--is-inside-work-tree"])
        .await
        .map(|output| output.trim() == "true")
        .unwrap_or(false)
}

fn parse_numstat(text: &str) -> HashMap<String, (u32, u32)> {
    let mut counts = HashMap::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let added = parts.next().unwrap_or_default();
        let removed = parts.next().unwrap_or_default();
        let path = parts.next().unwrap_or_default().trim();
        if path.is_empty() {
            continue;
        }
        let added = added.parse::<u32>().unwrap_or(0);
        let removed = removed.parse::<u32>().unwrap_or(0);
        counts.insert(path.to_string(), (added, removed));
    }
    counts
}

fn status_from_xy(xy: &str) -> &'static str {
    let mut chars = xy.chars();
    let x = chars.next().unwrap_or(' ');
    let y = chars.next().unwrap_or(' ');
    if xy.contains('?') || x == 'A' || y == 'A' {
        "A"
    } else if x == 'D' || y == 'D' {
        "D"
    } else {
        "M"
    }
}

fn status_path(rest: &str) -> String {
    let trimmed = rest.strip_prefix(' ').unwrap_or(rest).trim();
    trimmed
        .rsplit_once(" -> ")
        .map(|(_, new)| new.trim().to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

async fn untracked_file_diff(root: &FsPath, path: &str) -> (u32, String) {
    let full = root.join(path);
    let Ok(metadata) = tokio::fs::metadata(&full).await else {
        return (0, String::new());
    };
    if metadata.len() > MAX_UNTRACKED_BYTES {
        return (0, String::new());
    }
    let bytes = match tokio::fs::read(&full).await {
        Ok(bytes) => bytes,
        Err(_) => return (0, String::new()),
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let count = u32::try_from(lines.len()).unwrap_or(u32::MAX);
    let mut diff = format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{count} @@\n");
    for line in &lines {
        diff.push('+');
        diff.push_str(line);
        diff.push('\n');
    }
    (count, diff)
}

async fn working_tree_entry(
    root: &FsPath,
    path: String,
    status: String,
    counts: &HashMap<String, (u32, u32)>,
) -> SessionFileEntryDto {
    let mut diff = run_git(root, &["diff", "--", &path])
        .await
        .unwrap_or_default();
    if diff.is_empty() {
        diff = run_git(root, &["diff", "--cached", "--", &path])
            .await
            .unwrap_or_default();
    }
    let (mut added, mut removed) = counts.get(&path).copied().unwrap_or((0, 0));
    if diff.is_empty() && status == "A" {
        let (lines, synthetic) = untracked_file_diff(root, &path).await;
        added = added.max(lines);
        diff = synthetic;
    }
    if added == 0 && removed == 0 && !diff.is_empty() {
        let (diff_added, diff_removed, _) = diff_stats(&diff);
        added = diff_added;
        removed = diff_removed;
    }
    let (diff, truncated) = cap_diff(diff);
    SessionFileEntryDto {
        path,
        status,
        added,
        removed,
        diff,
        truncated,
    }
}

async fn working_tree_files(root: &FsPath) -> Option<Vec<SessionFileEntryDto>> {
    if !is_git_repo(root).await {
        return None;
    }
    let status_output = run_git(root, &["status", "--porcelain", "--untracked-files=all"])
        .await
        .unwrap_or_default();
    let mut counts = parse_numstat(
        &run_git(root, &["diff", "--numstat"])
            .await
            .unwrap_or_default(),
    );
    counts.extend(parse_numstat(
        &run_git(root, &["diff", "--cached", "--numstat"])
            .await
            .unwrap_or_default(),
    ));
    let mut seen: Vec<(String, String)> = Vec::new();
    for line in status_output.lines() {
        if line.len() < 3 {
            continue;
        }
        let (xy, rest) = line.split_at(2);
        let path = status_path(rest);
        if path.is_empty() || seen.iter().any(|(existing, _)| existing == &path) {
            continue;
        }
        let status = status_from_xy(xy).to_string();
        seen.push((path, status));
        if seen.len() >= MAX_WORKING_TREE_FILES {
            break;
        }
    }
    let mut files = Vec::with_capacity(seen.len());
    for (path, status) in seen {
        files.push(working_tree_entry(root, path, status, &counts).await);
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn execute_child_files_are_listed_for_the_session() {
        let events = vec![
            SessionEvent::new(
                "s",
                1,
                EventKind::ToolStarted,
                json!({"id": "e1", "name": "mcp__wick__execute", "input": {"code": "x"}}),
            ),
            SessionEvent::new(
                "s",
                2,
                EventKind::ToolFinished,
                json!({
                    "id": "e1",
                    "name": "mcp__wick__execute",
                    "status": "completed",
                    "display": {"children": [
                        {"name": "edit", "target": "web/src/a.ts", "status": "completed",
                         "files": [{"path": "web/src/a.ts", "status": "M", "added": 3, "removed": 1}]},
                        {"name": "write", "target": "web/src/b.ts", "status": "completed",
                         "files": [{"path": "web/src/b.ts", "status": "A", "added": 4, "removed": 0}]},
                        {"name": "write", "target": "web/src/bad.ts", "status": "failed",
                         "files": [{"path": "web/src/bad.ts", "status": "A", "added": 9, "removed": 0}]}
                    ]}
                }),
            ),
        ];
        let files = collect_session_files(&events, Some(FsPath::new("/repo")));
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "web/src/a.ts");
        assert_eq!(
            (files[0].status.as_str(), files[0].added, files[0].removed),
            ("M", 3, 1)
        );
        assert_eq!(
            (files[1].status.as_str(), files[1].added, files[1].removed),
            ("A", 4, 0)
        );
    }
}
