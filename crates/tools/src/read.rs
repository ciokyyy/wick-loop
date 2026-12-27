use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::tag::{content_hash, lines_of};
use crate::{docs, skillpath, skills, skillstore, ToolError, ToolOutput, ToolResult, Toolbox};

#[derive(Deserialize)]
struct ReadArgs {
    path: String,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    limit: usize,
    #[serde(default)]
    plain: bool,
}

/// Image file a `read` call names: MIME type and base64 data, so the model sees the picture.
/// `None` when the path is not an image extension; checked after the jail and size limit.
pub fn image(toolbox: &Toolbox, args: &Value) -> Option<ToolResult<(&'static str, String)>> {
    let raw = args.get("path")?.as_str()?;
    let mime = match raw.rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    if !toolbox.image_input() {
        return Some(Err(ToolError::msg(format!(
            "{raw} is an image and the current model takes no image input"
        ))));
    }
    Some((|| {
        let path = toolbox.resolve_read(raw)?;
        let meta = fs::metadata(&path)?;
        if meta.len() > toolbox.max_read_bytes() as u64 {
            return Err(ToolError::msg(format!(
                "{} is {} bytes, over the {} byte read limit",
                path.display(),
                meta.len(),
                toolbox.max_read_bytes()
            )));
        }
        Ok((mime, wick_core::media::base64(&fs::read(&path)?)))
    })())
}

fn media(path: &Path, mime: &str) -> ToolResult<ToolOutput> {
    let len = fs::metadata(path)?.len();
    if len > wick_core::media::MAX_BYTES {
        return Err(ToolError::msg(format!(
            "{} is {len} bytes, over the {} byte media limit",
            path.display(),
            wick_core::media::MAX_BYTES
        )));
    }
    let kind = if mime.starts_with("audio/") {
        "Audio"
    } else {
        "Video"
    };
    Ok(ToolOutput::text(format!(
        "{kind} attached: {} [{mime}]\n{}",
        path.display(),
        wick_core::media::marker(mime, path)
    )))
}

/// Lines a plain read shows; `path:raw` asks for the whole file. Skills are never capped.
pub(crate) const DEFAULT_LINES: usize = 300;

/// Splits the `:raw` suffix off a path; the URL reader has the same suffix for its own raw mode.
fn split_raw(raw: &str) -> (String, bool) {
    match raw.strip_suffix(":raw") {
        Some(base) if !base.is_empty() => (base.to_string(), true),
        _ => (raw.to_string(), false),
    }
}

pub fn run(toolbox: &Toolbox, args: &Value) -> ToolResult<ToolOutput> {
    let args: ReadArgs = serde_json::from_value(args.clone())?;
    let (path_arg, raw) = split_raw(&args.path);
    if let Some(target) = skillpath::parse(&path_arg) {
        return read_skill(toolbox, &target, args.offset, args.limit);
    }
    if let Some(target) = docs::parse_target(&path_arg) {
        let text = docs::read(toolbox, target)?;
        let lines = lines_of(&text);
        return Ok(ToolOutput::structured(
            text.clone(),
            json!({
                "kind": "doc", "path": path_arg, "tag": Value::Null,
                "content": text, "offset": 1, "end_line": lines.len(),
                "total_lines": lines.len(), "truncated": false, "plain": false,
                "entries": [], "mime": Value::Null,
            }),
        ));
    }
    let path = toolbox.resolve_read(&path_arg)?;
    if path.is_dir() {
        return render_dir(&path, args.offset, args.limit);
    }
    if let Some(mime) = wick_core::media::mime(&path) {
        return media(&path, mime);
    }
    let limit = if raw {
        0
    } else if args.limit == 0 {
        DEFAULT_LINES
    } else {
        args.limit
    };
    let rendered = render_file(
        toolbox,
        &path,
        &path,
        None,
        (args.offset, limit),
        args.plain,
        "file",
    )?;
    skillstore::log_view(toolbox, &path_arg);
    Ok(rendered)
}

fn read_skill(
    toolbox: &Toolbox,
    target: &skillpath::SkillPath,
    offset: usize,
    limit: usize,
) -> ToolResult<ToolOutput> {
    if matches!(target, skillpath::SkillPath::Index) {
        let index = skills::index_in(
            toolbox.global_skills(),
            toolbox.root(),
            &toolbox.skill_scope(),
        );
        if index.is_empty() {
            let text = "No skills found.\n".to_string();
            return Ok(ToolOutput::structured(
                text,
                json!({
                    "kind": "skill", "path": "wick://skills", "tag": Value::Null,
                    "content": "", "offset": 1, "end_line": 0, "total_lines": 0,
                    "truncated": false, "plain": false, "entries": [], "mime": Value::Null,
                }),
            ));
        }
        let lines = lines_of(&index);
        return Ok(ToolOutput::structured(
            index.clone(),
            json!({
                "kind": "skill", "path": "wick://skills", "tag": Value::Null,
                "content": index, "offset": 1, "end_line": lines.len(),
                "total_lines": lines.len(), "truncated": false, "plain": false,
                "entries": [], "mime": Value::Null,
            }),
        ));
    }
    let resolved = skillpath::resolve(toolbox, target)?;
    if resolved.path.is_dir() {
        return render_dir(&resolved.path, offset, limit);
    }
    let text = fs::read_to_string(&resolved.path)?;
    let total = text.lines().count();
    let page = skill_page(&text, offset);
    let mut rendered = render_file(
        toolbox,
        &resolved.path,
        &resolved.key,
        Some((
            &skillpath::display(&resolved),
            &skillpath::folder(&resolved),
        )),
        (offset, page),
        false,
        "skill",
    )?;
    let last = (offset.max(1) - 1 + page).min(total);
    if last < total {
        rendered.text.push_str(&format!(
            "\n[skill continues at line {}: read again with offset {}]\n",
            last + 1,
            last + 1
        ));
    }
    if let Some(data) = rendered.data.as_mut() {
        data["tag"] = Value::Null;
    }
    skillpath::log_view(toolbox, &resolved);
    Ok(rendered)
}

/// See .wick/docs/adr/0078-tools-runtime-skills-and-mcp.md.
const SKILL_PAGE_BYTES: usize = 16 * 1024;

fn skill_page(text: &str, offset: usize) -> usize {
    let mut bytes = 0;
    let mut lines = 0;
    for line in text.lines().skip(offset.saturating_sub(1)) {
        bytes += line.len() + 1;
        if bytes > SKILL_PAGE_BYTES && lines > 0 {
            break;
        }
        lines += 1;
    }
    lines.max(1)
}

fn render_file(
    toolbox: &Toolbox,
    path: &Path,
    key: &Path,
    label: Option<(&str, &Path)>,
    page: (usize, usize),
    plain: bool,
    kind: &'static str,
) -> ToolResult<ToolOutput> {
    let (offset, limit) = page;
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(ToolError::msg(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    if meta.len() > toolbox.max_read_bytes() as u64 {
        return Err(ToolError::msg(format!(
            "{} is {} bytes, over the {} byte read limit; search it with grep or print a range with bash `sed -n 'START,ENDp'`",
            path.display(),
            meta.len(),
            toolbox.max_read_bytes()
        )));
    }
    let bytes = fs::read(path)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| {
        ToolError::msg(format!(
            "{} is binary; use bash to inspect it",
            path.display()
        ))
    })?;
    if text.contains('\0') {
        return Err(ToolError::msg(format!(
            "{} is binary; use bash to inspect it",
            path.display()
        )));
    }
    let lines = lines_of(&text);
    let (start, end) = window(&lines, offset, limit);
    let data_path = match label {
        Some((label, _)) => label.to_string(),
        None => path.display().to_string(),
    };
    let content = lines[start..end].join("\n");
    let data = |tag: Value, content: &str| {
        json!({
            "kind": kind, "path": data_path, "tag": tag, "content": content,
            "offset": start + 1, "end_line": end, "total_lines": lines.len(),
            "truncated": end < lines.len(), "plain": plain, "entries": [],
            "mime": Value::Null,
        })
    };
    if plain {
        let plain_text = render_plain(&lines, &text, start, end);
        return Ok(ToolOutput::structured(
            plain_text.clone(),
            data(Value::Null, &plain_text),
        ));
    }
    let hash = content_hash(&bytes);
    let tag = &hash[..4];
    let already_shown = end > start
        && toolbox
            .seen()
            .has_all_lines(key, &hash, (start + 1) as u32..=end as u32);
    let owned_lines: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
    toolbox.seen().record_with_content(
        key,
        &hash,
        owned_lines,
        (start + 1) as u32..=end as u32,
        false,
    );
    let (name, folder) = match label {
        Some((label, folder)) => (label.to_string(), Some(folder)),
        None => (path.display().to_string(), None),
    };
    let rendered = if already_shown {
        let mut out = format!(
            "[{name}#{tag}] (lines {}-{} unchanged; already shown \u{2014} use .content/.lines or plain=True to re-read)\n",
            start + 1,
            end
        );
        if let Some(folder) = folder {
            out.push_str(&format!("Folder: {}\n", folder.display()));
        }
        out
    } else {
        render_window(&format!("{name}#{tag}"), folder, &lines, start, end, true)
    };
    Ok(ToolOutput::structured(rendered, data(json!(tag), &content)))
}

fn render_dir(path: &Path, offset: usize, limit: usize) -> ToolResult<ToolOutput> {
    let mut entries = fs::read_dir(path)?
        .filter_map(|entry| entry.ok())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let meta = entry.metadata().ok();
            match meta {
                Some(meta) if meta.is_dir() => format!("{name}/"),
                Some(meta) => format!("{name}  {} B", meta.len()),
                None => name,
            }
        })
        .collect::<Vec<_>>();
    entries.sort();
    let start = (offset.max(1) - 1).min(entries.len());
    let end = if limit == 0 {
        entries.len()
    } else {
        (start + limit).min(entries.len())
    };
    let selected = entries[start..end].to_vec();
    let mut out = format!("[{}] {} entries\n", path.display(), entries.len());
    for entry in &selected {
        out.push_str(entry);
        out.push('\n');
    }
    Ok(ToolOutput::structured(
        out,
        json!({
            "kind": "dir", "path": path.display().to_string(), "tag": Value::Null,
            "content": selected.join("\n"), "offset": start + 1, "end_line": end,
            "total_lines": entries.len(), "truncated": end < entries.len(),
            "plain": false, "entries": selected, "mime": Value::Null,
        }),
    ))
}

/// Turns 1-based offset/limit into slice bounds. `limit == 0` means the rest.
fn window(lines: &[&str], offset: usize, limit: usize) -> (usize, usize) {
    let start = (offset.max(1) - 1).min(lines.len());
    let end = if limit == 0 {
        lines.len()
    } else {
        (start + limit).min(lines.len())
    };
    (start, end)
}

fn render_window(
    label: &str,
    folder: Option<&Path>,
    lines: &[&str],
    start: usize,
    end: usize,
    numbered: bool,
) -> String {
    let (first, last) = if end > start {
        (start + 1, end)
    } else {
        (0, 0)
    };
    let mut out = format!("[{label}] (lines {first}-{last})\n");
    if let Some(folder) = folder {
        out.push_str(&format!("Folder: {}\n", folder.display()));
    }
    for (index, line) in lines[start..end].iter().enumerate() {
        if numbered {
            out.push_str(&format!("{}\u{2192}{line}\n", start + index + 1));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Raw lines of the window, with the file's own terminal newline and no header or numbers.
fn render_plain(lines: &[&str], text: &str, start: usize, end: usize) -> String {
    let mut out = String::new();
    for (index, line) in lines[start..end].iter().enumerate() {
        out.push_str(line);
        if start + index + 1 < lines.len() || text.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

pub fn resolve(toolbox: &Toolbox, raw: &str) -> ToolResult<PathBuf> {
    toolbox.resolve_read(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ToolConfig;
    use serde_json::json;

    fn toolbox(dir: &Path) -> Toolbox {
        let root = dir.join("project");
        fs::create_dir_all(&root).unwrap();
        Toolbox::new(ToolConfig::new(&root, dir.join("spill"))).unwrap()
    }

    fn recorded(toolbox: &Toolbox, path: &Path) -> bool {
        let hash = content_hash(&fs::read(path).unwrap());
        toolbox.seen().unseen(path, &hash, &[]).is_some()
    }

    #[test]
    fn audio_and_video_read_as_a_media_marker() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = toolbox(dir.path());
        fs::write(dir.path().join("project/clip.mp4"), b"\0\0\0 ftyp").unwrap();
        let out = run(&toolbox, &json!({"path": "clip.mp4"})).unwrap();
        let text = out.to_string();
        let found = wick_core::media::markers(&text);
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(found[0].1, "video/mp4");
        assert!(found[0].2.ends_with("project/clip.mp4"), "{text}");
    }

    #[test]
    fn plain_read_returns_raw_lines_and_records_no_seen_state() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = toolbox(dir.path());
        let path = dir.path().join("project/a.txt");
        fs::write(&path, "one\ntwo\nthree\n").unwrap();

        let plain = run(&toolbox, &json!({"path": "a.txt", "plain": true})).unwrap();
        assert_eq!(plain, "one\ntwo\nthree\n");
        assert!(!recorded(&toolbox, &path), "plain read recorded seen state");

        let numbered = run(&toolbox, &json!({"path": "a.txt"})).unwrap();
        assert!(numbered.starts_with('['), "{numbered}");
        assert!(numbered.contains("\u{2192}one"), "{numbered}");
        assert!(recorded(&toolbox, &path), "numbered read recorded nothing");
    }

    #[test]
    fn plain_read_keeps_the_terminal_newline_and_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = toolbox(dir.path());
        fs::write(dir.path().join("project/a.txt"), "one\ntwo\nthree").unwrap();

        let plain = run(&toolbox, &json!({"path": "a.txt", "plain": true})).unwrap();
        assert_eq!(plain, "one\ntwo\nthree");

        let window = run(
            &toolbox,
            &json!({"path": "a.txt", "plain": true, "offset": 2, "limit": 1}),
        )
        .unwrap();
        assert_eq!(window, "two\n");

        let raw = run(&toolbox, &json!({"path": "a.txt:raw", "plain": true})).unwrap();
        assert_eq!(raw, "one\ntwo\nthree");
    }

    #[test]
    fn plain_read_leaves_a_directory_listing_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = toolbox(dir.path());
        fs::write(dir.path().join("project/a.txt"), "one\n").unwrap();

        let plain = run(&toolbox, &json!({"path": ".", "plain": true})).unwrap();
        assert!(plain.starts_with('['), "{plain}");
        assert!(plain.contains("a.txt"), "{plain}");
    }

    #[test]
    fn plain_read_still_refuses_binary() {
        let dir = tempfile::tempdir().unwrap();
        let toolbox = toolbox(dir.path());
        fs::write(dir.path().join("project/blob.bin"), b"a\0b").unwrap();

        let error = run(&toolbox, &json!({"path": "blob.bin", "plain": true})).unwrap_err();
        assert!(error.to_string().contains("binary"), "{error}");
    }
    #[test]
    fn plain_read_still_enforces_the_size_cap() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = ToolConfig::new(dir.path().join("project"), dir.path().join("spill"));
        config.max_read_bytes = 8;
        fs::create_dir_all(&config.root).unwrap();
        let toolbox = Toolbox::new(config).unwrap();
        fs::write(dir.path().join("project/big.txt"), "0123456789\n").unwrap();

        let too_big = run(&toolbox, &json!({"path": "big.txt", "plain": true})).unwrap_err();
        assert!(too_big.to_string().contains("read limit"), "{too_big}");
    }
}
