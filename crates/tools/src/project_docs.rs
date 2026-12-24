use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use utoipa::ToSchema;

pub const DOCS_ROOT: &str = ".wick/docs";
pub const EXCLUDE_START: &str = "# >>> wick-docs-local";
pub const EXCLUDE_END: &str = "# <<< wick-docs-local";
pub const PRE_COMMIT_START: &str = "# >>> wick-docs-pre-commit";
pub const PRE_COMMIT_END: &str = "# <<< wick-docs-pre-commit";

const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const PRE_COMMIT_SCRIPT: &str = include_str!("../../../.githooks/pre-commit");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DocStatus {
    Open,
    InProgress,
    Blocked,
    Done,
}

impl DocStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in-progress",
            Self::Blocked => "blocked",
            Self::Done => "done",
        }
    }
}

impl fmt::Display for DocStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DocResolution {
    Fixed,
    Accepted,
    Parked,
}

impl DocResolution {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Accepted => "accepted",
            Self::Parked => "parked",
        }
    }
}

impl fmt::Display for DocResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DocTemplate {
    Decisions,
    Design,
    Issue,
    Adr,
    Guide,
}

impl DocTemplate {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "decisions" => Some(Self::Decisions),
            "design" => Some(Self::Design),
            "issue" => Some(Self::Issue),
            "adr" => Some(Self::Adr),
            "guide" => Some(Self::Guide),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TrackingMode {
    Tracked,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateMeta {
    pub id: &'static str,
    pub required_headings: &'static [&'static str],
    pub allowed_components: &'static [&'static str],
}

pub fn template_meta(template: DocTemplate) -> TemplateMeta {
    match template {
        DocTemplate::Decisions => TemplateMeta {
            id: "decisions",
            required_headings: &["Problem", "Facts", "Decisions", "Open questions"],
            allowed_components: &["Callout", "DataTable", "MetricGrid", "ActionBar"],
        },
        DocTemplate::Design => TemplateMeta {
            id: "design",
            required_headings: &[
                "Overview",
                "The problem",
                "Goals",
                "Non-goals",
                "Open questions",
                "Critical user journeys",
                "Technical plan",
                "Alternatives considered",
                "Risks & Limits",
                "Detailed implementation plan",
            ],
            allowed_components: &[
                "Callout",
                "DataTable",
                "MetricGrid",
                "BarChart",
                "ActionBar",
            ],
        },
        DocTemplate::Issue => TemplateMeta {
            id: "issue",
            required_headings: &["Problem", "Acceptance", "Notes"],
            allowed_components: &[
                "CodeDiff",
                "Board",
                "Callout",
                "DataTable",
                "MetricGrid",
                "Grill",
            ],
        },
        DocTemplate::Adr => TemplateMeta {
            id: "adr",
            required_headings: &[],
            allowed_components: &["Callout", "DataTable"],
        },
        DocTemplate::Guide => TemplateMeta {
            id: "guide",
            required_headings: &["Overview", "Usage", "Example"],
            allowed_components: &["Callout", "DataTable", "MetricGrid", "ActionBar"],
        },
    }
}

pub fn render_template(template: DocTemplate, title: &str, local: bool) -> String {
    let mut fm = Frontmatter::default();
    let heading = if title.trim().is_empty() {
        template_meta(template).id
    } else {
        title.trim()
    };
    let body = match template {
        DocTemplate::Decisions => {
            if local {
                fm.set_local(true);
            }
            format!(
                "\n# {heading}\n\n## Problem\n\n## Facts\n\n## Decisions\n\n## Open questions\n"
            )
        }
        DocTemplate::Design => {
            if local {
                fm.set_local(true);
            }
            format!(
                "\n# {heading}\n\n- Status: Draft\n- Decisions: ./decisions.md\n\n## Overview\n\n## The problem\n\n## Goals\n\n## Non-goals\n\n## Open questions\n\n## Critical user journeys\n\n## Technical plan\n\n## Alternatives considered\n\n## Risks & Limits\n\n## Detailed implementation plan\n"
            )
        }
        DocTemplate::Issue => {
            fm.set_status(DocStatus::Open, None);
            fm.set_title(heading);
            if local {
                fm.set_local(true);
            }
            format!("\n# {heading}\n\n## Problem\n\n## Acceptance\n\n## Notes\n")
        }
        DocTemplate::Adr => {
            if local {
                fm.set_local(true);
            }
            format!("\n# {heading}\n\nWrite 1-3 sentences: the context, the decision, and why.\n")
        }
        DocTemplate::Guide => {
            fm.set_title(heading);
            fm.set("description", "\"\"");
            if local {
                fm.set_local(true);
            }
            format!("\n# {heading}\n\n## Overview\n\n## Usage\n\n## Example\n")
        }
    };
    fm.to_markdown(&body)
}

pub fn normalize_title(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn parse_resolution(raw: Option<&str>) -> Option<DocResolution> {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("fixed") => Some(DocResolution::Fixed),
        Some("accepted") => Some(DocResolution::Accepted),
        Some("parked") => Some(DocResolution::Parked),
        _ => None,
    }
}

pub fn normalize_status(
    raw_status: Option<&str>,
    raw_resolution: Option<&str>,
) -> (DocStatus, Option<DocResolution>) {
    let explicit = parse_resolution(raw_resolution);
    match raw_status.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("open" | "todo") => (DocStatus::Open, explicit),
        Some("in-progress" | "in-review" | "waiting-approval") => (DocStatus::InProgress, explicit),
        Some("blocked") => (DocStatus::Blocked, explicit),
        Some("done") => (DocStatus::Done, explicit),
        Some("fixed") => (DocStatus::Done, explicit.or(Some(DocResolution::Fixed))),
        Some("accepted") => (DocStatus::Done, explicit.or(Some(DocResolution::Accepted))),
        Some("parked") => (DocStatus::Blocked, explicit.or(Some(DocResolution::Parked))),
        _ => (DocStatus::Open, explicit),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FmLine {
    Entry {
        key: String,
        value: String,
        extra: Vec<String>,
    },
    Raw(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    lines: Vec<FmLine>,
    had_block: bool,
}

impl Frontmatter {
    pub fn parse(text: &str) -> (Self, &str) {
        let Some((block, body)) = split_frontmatter_slice(text) else {
            return (Self::default(), text);
        };
        let mut lines = Vec::new();
        for raw_line in block.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if line.starts_with(' ') || line.starts_with('\t') {
                if let Some(FmLine::Entry { extra, .. }) = lines.last_mut() {
                    extra.push(line.to_string());
                    continue;
                }
            }
            if !line.trim_start().starts_with('#') {
                if let Some((raw_key, raw_value)) = line.split_once(':') {
                    let key = raw_key.trim().to_ascii_lowercase();
                    if !key.is_empty() && is_valid_key(&key) {
                        lines.push(FmLine::Entry {
                            key,
                            value: raw_value.trim().to_string(),
                            extra: Vec::new(),
                        });
                        continue;
                    }
                }
            }
            lines.push(FmLine::Raw(line.to_string()));
        }
        (
            Self {
                lines,
                had_block: true,
            },
            body,
        )
    }

    pub fn has_frontmatter(&self) -> bool {
        self.had_block
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        let needle = key.trim().to_ascii_lowercase();
        self.lines.iter().find_map(|item| match item {
            FmLine::Entry { key, value, .. } if key == &needle => Some(value.as_str()),
            _ => None,
        })
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let norm_key = key.trim().to_ascii_lowercase();
        let val = value.into();
        if norm_key == "local" && !val.trim().eq_ignore_ascii_case("true") {
            self.remove("local");
            return;
        }
        for item in &mut self.lines {
            if let FmLine::Entry {
                key,
                value: existing,
                extra,
            } = item
            {
                if key == &norm_key {
                    *existing = val;
                    extra.clear();
                    return;
                }
            }
        }
        self.lines.push(FmLine::Entry {
            key: norm_key,
            value: val,
            extra: Vec::new(),
        });
    }

    pub fn remove(&mut self, key: &str) {
        let needle = key.trim().to_ascii_lowercase();
        self.lines
            .retain(|item| !matches!(item, FmLine::Entry { key, .. } if key == &needle));
    }

    pub fn title(&self) -> Option<String> {
        self.get("title")
            .map(unquote_yaml_scalar)
            .filter(|s| !s.is_empty())
    }

    pub fn set_title(&mut self, title: &str) {
        self.set("title", quote_yaml_scalar(title.trim()));
    }

    pub fn raw_status(&self) -> Option<&str> {
        self.get("status").filter(|s| !s.trim().is_empty())
    }

    pub fn raw_resolution(&self) -> Option<&str> {
        self.get("resolution").filter(|s| !s.trim().is_empty())
    }

    pub fn normalized_status(&self) -> (DocStatus, Option<DocResolution>) {
        normalize_status(self.raw_status(), self.raw_resolution())
    }

    pub fn set_status(&mut self, status: DocStatus, resolution: Option<DocResolution>) {
        self.set("status", status.as_str());
        match resolution {
            Some(res) => self.set("resolution", res.as_str()),
            None => self.remove("resolution"),
        }
    }

    pub fn is_local(&self) -> bool {
        self.get("local")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    }

    pub fn set_local(&mut self, local: bool) {
        if local {
            self.set("local", "true");
        } else {
            self.remove("local");
        }
    }

    pub fn doc_type(&self) -> Option<String> {
        self.get("type")
            .map(unquote_yaml_scalar)
            .filter(|s| !s.is_empty())
    }

    pub fn is_note(&self) -> bool {
        self.doc_type()
            .is_some_and(|t| t.eq_ignore_ascii_case("note"))
    }

    pub fn blocked_by(&self) -> Vec<String> {
        for item in &self.lines {
            let FmLine::Entry { key, value, extra } = item else {
                continue;
            };
            if key != "blocked_by" {
                continue;
            }
            let trimmed = value.trim();
            if trimmed.is_empty() && !extra.is_empty() {
                return extra
                    .iter()
                    .filter_map(|line| {
                        line.trim()
                            .strip_prefix('-')
                            .map(|item| unquote_yaml_scalar(item.trim()))
                    })
                    .filter(|item| !item.is_empty())
                    .collect();
            }
            let inner = trimmed
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(trimmed);
            return inner
                .split(',')
                .map(|part| unquote_yaml_scalar(part.trim()))
                .filter(|item| !item.is_empty())
                .collect();
        }
        Vec::new()
    }

    pub fn to_markdown(&self, body: &str) -> String {
        let mut rendered_lines = Vec::new();
        for item in &self.lines {
            match item {
                FmLine::Entry { key, value, extra } => {
                    if key == "local" && !value.trim().eq_ignore_ascii_case("true") {
                        continue;
                    }
                    if value.is_empty() {
                        rendered_lines.push(format!("{key}:"));
                    } else {
                        rendered_lines.push(format!("{key}: {value}"));
                    }
                    for cont in extra {
                        rendered_lines.push(cont.clone());
                    }
                }
                FmLine::Raw(raw) => rendered_lines.push(raw.clone()),
            }
        }
        if rendered_lines.is_empty() && !self.had_block {
            return body.to_string();
        }
        let mut out = String::from("---\n");
        for line in rendered_lines {
            out.push_str(&line);
            out.push('\n');
        }
        out.push_str("---\n");
        out.push_str(body);
        out
    }
}

pub fn is_note_doc(frontmatter: &Frontmatter, rel_path: &str) -> bool {
    frontmatter.is_note() || rel_path.ends_with("/build-log.md")
}

fn split_frontmatter_slice(text: &str) -> Option<(&str, &str)> {
    let after_open = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let mut offset = 0;
    for chunk in after_open.split_inclusive('\n') {
        let line = chunk.trim_end_matches(['\r', '\n']);
        if line == "---" || line == "..." {
            let block = after_open[..offset].trim_end_matches(['\r', '\n']);
            let body = &after_open[offset + chunk.len()..];
            return Some((block, body));
        }
        offset += chunk.len();
    }
    let tail = after_open[offset..].trim_end_matches(['\r', '\n']);
    if tail == "---" || tail == "..." {
        let block = after_open[..offset].trim_end_matches(['\r', '\n']);
        return Some((block, ""));
    }
    None
}

fn is_valid_key(key: &str) -> bool {
    key.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        return trimmed[1..trimmed.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        return trimmed[1..trimmed.len() - 1].replace("''", "'");
    }
    trimmed.to_string()
}

fn quote_yaml_scalar(raw: &str) -> String {
    let needs_quote = raw.is_empty()
        || raw.contains(':')
        || raw.contains('#')
        || raw.contains('"')
        || raw.contains('\'')
        || raw.starts_with(['[', '{', '-', '>', '|', '!', '&', '*']);
    if !needs_quote {
        return raw.to_string();
    }
    format!("\"{}\"", raw.replace('\\', "\\\\").replace('"', "\\\""))
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PathError {
    #[error("path is empty")]
    Empty,
    #[error("invalid relative path: {0}")]
    Invalid(String),
    #[error("path escapes project root: {0}")]
    EscapesRoot(String),
    #[error("project root could not be resolved: {0}")]
    UnresolvedRoot(String),
}

pub fn is_valid_spec_slug(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let valid_char = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if !bytes.iter().copied().all(valid_char) {
        return false;
    }
    bytes[0] != b'-' && bytes[bytes.len() - 1] != b'-'
}

pub fn normalize_rel_path(rel: &str) -> Result<String, PathError> {
    if rel.is_empty() {
        return Err(PathError::Empty);
    }
    if rel.contains('\0') || rel.contains('\\') || rel.starts_with('/') {
        return Err(PathError::Invalid(rel.to_string()));
    }
    let mut parts = Vec::new();
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PathError::Invalid(rel.to_string()));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

pub fn is_tracking_managed(rel: &str) -> bool {
    let Ok(norm) = normalize_rel_path(rel) else {
        return false;
    };
    norm.starts_with(".wick/docs/") && norm.len() > ".wick/docs/".len()
}

pub fn is_repo_doc(rel: &str) -> bool {
    let Ok(norm) = normalize_rel_path(rel) else {
        return false;
    };
    matches!(
        norm.as_str(),
        "README.md" | "GLOSSARY.md" | "CLAUDE.md" | "AGENTS.md"
    ) || (norm.starts_with("docs/") && norm.ends_with(".md"))
}

pub fn ticket_dir_for_rel(rel: &str) -> Option<String> {
    let norm = normalize_rel_path(rel).ok()?;
    if !is_tracking_managed(&norm) {
        return None;
    }
    let parent = norm.strip_suffix("/issue.md")?;
    Some(format!("{parent}/"))
}

pub fn confine_path(root: &Path, rel: &str) -> Result<(String, PathBuf), PathError> {
    let norm = normalize_rel_path(rel)?;
    let canon_root =
        fs::canonicalize(root).map_err(|e| PathError::UnresolvedRoot(e.to_string()))?;
    let mut candidate = root.to_path_buf();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(part) => candidate.push(part),
            _ => return Err(PathError::Invalid(rel.to_string())),
        }
    }
    let mut probe = candidate.as_path();
    let mut tail = Vec::new();
    while !probe.exists() && fs::symlink_metadata(probe).is_err() {
        let Some(name) = probe.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = probe.parent() else {
            break;
        };
        probe = parent;
    }
    let canon_anchor =
        fs::canonicalize(probe).map_err(|_| PathError::EscapesRoot(rel.to_string()))?;
    if !canon_anchor.starts_with(&canon_root) {
        return Err(PathError::EscapesRoot(rel.to_string()));
    }
    let mut resolved = canon_anchor;
    for part in tail.into_iter().rev() {
        resolved.push(part);
    }
    Ok((norm, resolved))
}

pub fn file_version(metadata: &fs::Metadata) -> String {
    let nanos = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{nanos}-{}", metadata.len())
}

pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let directory = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Document path has no parent")
    })?;
    fs::create_dir_all(directory)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = directory.join(format!(".tmp-{stamp}-{}", std::process::id()));
    fs::write(&temp, text)?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreHit {
    pub source: String,
    pub line: usize,
    pub pattern: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreFixPreview {
    pub source: String,
    pub line: usize,
    pub pattern: String,
    pub affected_paths: Vec<String>,
    pub source_version: String,
    pub source_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreFixResult {
    pub source: String,
    pub line: usize,
    pub affected_paths: Vec<String>,
    pub remaining_hits: Vec<IgnoreHit>,
}

#[derive(Debug, Error)]
pub enum DocGitError {
    #[error("git command failed: {0}")]
    Git(String),
    #[error("path error: {0}")]
    Path(#[from] PathError),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("document is not ignored by git: {0}")]
    NotIgnored(String),
    #[error("ignore source escapes project root: {0}")]
    IgnoreSourceOutsideRoot(String),
    #[error("ignore rule changed before fix (expected {expected_source}:{expected_line}, found {actual_source}:{actual_line})")]
    StaleIgnoreRule {
        expected_source: String,
        expected_line: usize,
        actual_source: String,
        actual_line: usize,
    },
    #[error("ignore file version conflict")]
    VersionConflict,
}

async fn run_git_raw(
    root: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
) -> Result<std::process::Output, DocGitError> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .arg("-c")
        .arg("core.quotepath=false")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(bytes) = stdin_bytes {
        command.stdin(Stdio::piped());
        let mut child = command.spawn()?;
        let mut child_stdin = child.stdin.take();
        let io_fut = async move {
            let write_fut = async {
                if let Some(mut stdin) = child_stdin.take() {
                    let res = match stdin.write_all(bytes).await {
                        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                        other => other,
                    };
                    drop(stdin);
                    res
                } else {
                    Ok(())
                }
            };
            tokio::try_join!(write_fut, child.wait_with_output()).map(|((), out)| out)
        };
        tokio::time::timeout(GIT_TIMEOUT, io_fut)
            .await
            .map_err(|_| DocGitError::Git("git command timed out".to_string()))?
            .map_err(DocGitError::Io)
    } else {
        command.stdin(Stdio::null());
        tokio::time::timeout(GIT_TIMEOUT, command.output())
            .await
            .map_err(|_| DocGitError::Git("git command timed out".to_string()))?
            .map_err(DocGitError::Io)
    }
}

async fn run_git_stdout(root: &Path, args: &[&str]) -> Result<String, DocGitError> {
    let output = run_git_raw(root, args, None).await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(DocGitError::Git(if stderr.is_empty() {
            format!("git {:?} exited with {}", args, output.status)
        } else {
            stderr
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub async fn is_git_repo(root: &Path) -> bool {
    run_git_stdout(root, &["rev-parse", "--is-inside-work-tree"])
        .await
        .is_ok_and(|out| out.trim() == "true")
}

pub async fn unstage_cached(root: &Path, rel: &str) -> Result<(), DocGitError> {
    if !is_git_repo(root).await {
        return Ok(());
    }
    let output = run_git_raw(
        root,
        &["rm", "--cached", "--ignore-unmatch", "--", rel],
        None,
    )
    .await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !stderr.contains("did not match any files") {
            return Err(DocGitError::Git(stderr));
        }
    }
    Ok(())
}

pub async fn exists_in_head(root: &Path, rel: &str) -> Result<bool, DocGitError> {
    if !is_git_repo(root).await {
        return Ok(false);
    }
    let spec = format!("HEAD:{rel}");
    let output = run_git_raw(root, &["cat-file", "-e", &spec], None).await?;
    Ok(output.status.success())
}

pub async fn stage_path(root: &Path, rel: &str) -> Result<(), DocGitError> {
    if !is_git_repo(root).await {
        return Ok(());
    }
    run_git_stdout(root, &["add", "--", rel]).await?;
    Ok(())
}
async fn git_path(root: &Path, rel: &str) -> Result<PathBuf, DocGitError> {
    let out = run_git_stdout(root, &["rev-parse", "--git-path", rel]).await?;
    let p = PathBuf::from(out.trim());
    Ok(if p.is_absolute() { p } else { root.join(p) })
}

async fn git_common_dir(root: &Path) -> Result<PathBuf, DocGitError> {
    let out = run_git_stdout(root, &["rev-parse", "--git-common-dir"]).await?;
    let p = PathBuf::from(out.trim());
    Ok(if p.is_absolute() { p } else { root.join(p) })
}

pub async fn check_ignored_paths(
    root: &Path,
    paths: &[String],
) -> Result<Vec<IgnoreHit>, DocGitError> {
    if paths.is_empty() || !is_git_repo(root).await {
        return Ok(Vec::new());
    }
    let mut payload = Vec::new();
    for path in paths {
        payload.extend_from_slice(path.as_bytes());
        payload.push(0);
    }
    let output = run_git_raw(
        root,
        &["check-ignore", "-v", "--no-index", "-z", "--stdin"],
        Some(&payload),
    )
    .await?;
    match output.status.code() {
        Some(1) => Ok(Vec::new()),
        Some(0) => parse_check_ignore_z(&output.stdout),
        _ => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(DocGitError::Git(if stderr.is_empty() {
                format!("git check-ignore exited with {}", output.status)
            } else {
                stderr
            }))
        }
    }
}

fn parse_check_ignore_z(raw: &[u8]) -> Result<Vec<IgnoreHit>, DocGitError> {
    let text = String::from_utf8_lossy(raw);
    let mut fields = text.split('\0');
    let mut hits = Vec::new();
    while let Some(source) = fields.next() {
        if source.is_empty() {
            break;
        }
        let line_str = fields
            .next()
            .ok_or_else(|| DocGitError::Git("truncated check-ignore line".to_string()))?;
        let pattern = fields
            .next()
            .ok_or_else(|| DocGitError::Git("truncated check-ignore pattern".to_string()))?;
        let path = fields
            .next()
            .ok_or_else(|| DocGitError::Git("truncated check-ignore path".to_string()))?;
        // git check-ignore -v also emits the winning `!negation` rule; skip un-ignored paths.
        if pattern.starts_with('!') {
            continue;
        }
        let line = line_str
            .parse::<usize>()
            .map_err(|_| DocGitError::Git(format!("invalid check-ignore line: {line_str}")))?;
        hits.push(IgnoreHit {
            source: source.to_string(),
            line,
            pattern: pattern.to_string(),
            path: path.to_string(),
        });
    }
    Ok(hits)
}

fn collect_worktree_docs(root: &Path) -> io::Result<(BTreeSet<String>, Vec<String>)> {
    let docs_dir = root.join(DOCS_ROOT);
    if !docs_dir.is_dir() {
        return Ok((BTreeSet::new(), Vec::new()));
    }
    let mut local_entries = BTreeSet::new();
    let mut tracked_paths = Vec::new();
    let mut stack = vec![docs_dir];
    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if !ft.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Ok(rel_path) = path.strip_prefix(root) else {
                continue;
            };
            let rel = rel_path
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => s.to_str(),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            if !is_tracking_managed(&rel) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let (fm, _) = Frontmatter::parse(&text);
            if fm.is_local() {
                local_entries.insert(rel.clone());
                if let Some(ticket_dir) = ticket_dir_for_rel(&rel) {
                    local_entries.insert(ticket_dir);
                }
            } else {
                tracked_paths.push(rel);
            }
        }
    }
    tracked_paths.sort();
    Ok((local_entries, tracked_paths))
}

pub async fn sync_exclude(root: &Path) -> Result<(), DocGitError> {
    sync_exclude_removing(root, &[]).await
}

pub async fn sync_exclude_removing(
    root: &Path,
    explicitly_removed: &[String],
) -> Result<(), DocGitError> {
    if !is_git_repo(root).await {
        return Ok(());
    }
    let exclude_path = git_path(root, "info/exclude").await?;
    let common_dir = git_common_dir(root).await?;
    let lock_path = common_dir.join("wick-docs-exclude.lock");
    let root_owned = root.to_path_buf();
    let removed_set: HashSet<String> = explicitly_removed.iter().cloned().collect();

    tokio::task::spawn_blocking(move || -> Result<(), DocGitError> {
        let (local_entries, _) = collect_worktree_docs(&root_owned)?;
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)?;
        lock_file.lock()?;

        let existing_text = match fs::read_to_string(&exclude_path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(DocGitError::Io(err)),
        };

        let updated = merge_exclude_text(&existing_text, &root_owned, &local_entries, &removed_set);
        if updated != existing_text {
            write_atomic(&exclude_path, &updated)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| DocGitError::Git(format!("sync_exclude task failed: {e}")))?
}

fn worktree_entry_exists_on_disk(root: &Path, entry: &str) -> bool {
    if let Some(dir) = entry.strip_suffix('/') {
        root.join(dir).join("issue.md").exists()
    } else {
        root.join(entry).exists()
    }
}

fn split_exclude_sections(existing_text: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut before = Vec::new();
    let mut block_entries = Vec::new();
    let mut after = Vec::new();
    let mut state = 0u8;

    for raw in existing_text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if state == 0 && line == EXCLUDE_START {
            state = 1;
            continue;
        }
        if state == 1 {
            if line == EXCLUDE_END {
                state = 2;
            } else if !line.trim().is_empty() {
                block_entries.push(line.trim().to_string());
            }
            continue;
        }
        if state == 0 {
            before.push(line.to_string());
        } else {
            after.push(line.to_string());
        }
    }

    (before, block_entries, after)
}

fn merge_exclude_text(
    existing_text: &str,
    root: &Path,
    local_entries: &BTreeSet<String>,
    explicitly_removed: &HashSet<String>,
) -> String {
    let (before, block_entries, after) = split_exclude_sections(existing_text);
    let mut merged = BTreeSet::new();
    // Preserve entries absent in this worktree so one branch does not strip another branch's locals.
    for entry in block_entries {
        if explicitly_removed.contains(&entry) {
            continue;
        }
        if local_entries.contains(&entry) || !worktree_entry_exists_on_disk(root, &entry) {
            merged.insert(entry);
        }
    }
    for entry in local_entries {
        if !explicitly_removed.contains(entry) {
            merged.insert(entry.clone());
        }
    }

    let mut lines = before;
    if !merged.is_empty() {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.is_empty()) {
            lines.push(String::new());
        }
        lines.push(EXCLUDE_START.to_string());
        lines.extend(merged);
        lines.push(EXCLUDE_END.to_string());
    }
    if !after.is_empty() {
        if !lines.is_empty() && !after.first().is_some_and(|l| l.is_empty()) {
            lines.push(String::new());
        }
        lines.extend(after);
    }

    if lines.is_empty() {
        String::new()
    } else {
        let mut out = lines.join("\n");
        out.push('\n');
        out
    }
}

pub async fn preview_ignore_fix(
    root: &Path,
    doc_rel: &str,
) -> Result<IgnoreFixPreview, DocGitError> {
    let (norm_doc, _) = confine_path(root, doc_rel)?;
    if !is_tracking_managed(&norm_doc) {
        return Err(PathError::Invalid(doc_rel.to_string()).into());
    }
    let hits = check_ignored_paths(root, std::slice::from_ref(&norm_doc)).await?;
    let hit = hits
        .into_iter()
        .next()
        .ok_or_else(|| DocGitError::NotIgnored(norm_doc.clone()))?;

    let (norm_source, source_path) = confine_path(root, &hit.source).map_err(|err| match err {
        PathError::Invalid(_) | PathError::EscapesRoot(_) => {
            DocGitError::IgnoreSourceOutsideRoot(hit.source.clone())
        }
        other => DocGitError::Path(other),
    })?;

    let root_owned = root.to_path_buf();
    let (_, tracked_paths) =
        tokio::task::spawn_blocking(move || collect_worktree_docs(&root_owned))
            .await
            .map_err(|e| DocGitError::Git(format!("scan docs failed: {e}")))??;

    let mut check_list = tracked_paths;
    if !check_list.contains(&norm_doc) {
        check_list.push(norm_doc.clone());
        check_list.sort();
    }
    let all_hits = check_ignored_paths(root, &check_list).await?;
    let mut affected_paths: Vec<String> = all_hits
        .into_iter()
        .filter(|h| h.source == hit.source && h.line == hit.line)
        .map(|h| h.path)
        .collect();
    affected_paths.sort();
    affected_paths.dedup();

    let source_meta = fs::metadata(&source_path)?;
    let source_text = fs::read_to_string(&source_path)?;

    Ok(IgnoreFixPreview {
        source: norm_source,
        line: hit.line,
        pattern: hit.pattern,
        affected_paths,
        source_version: file_version(&source_meta),
        source_text,
    })
}

pub async fn apply_ignore_fix(
    root: &Path,
    doc_rel: &str,
    expected_source: &str,
    expected_line: usize,
    expected_version: Option<&str>,
    updated_source_text: &str,
) -> Result<IgnoreFixResult, DocGitError> {
    let preview = preview_ignore_fix(root, doc_rel).await?;
    let norm_expected_source = normalize_rel_path(expected_source)?;
    if preview.source != norm_expected_source || preview.line != expected_line {
        return Err(DocGitError::StaleIgnoreRule {
            expected_source: norm_expected_source,
            expected_line,
            actual_source: preview.source,
            actual_line: preview.line,
        });
    }
    if let Some(expected_ver) = expected_version {
        if preview.source_version != expected_ver {
            return Err(DocGitError::VersionConflict);
        }
    }
    let (_, source_path) = confine_path(root, &preview.source)?;
    write_atomic(&source_path, updated_source_text)?;

    let (norm_doc, _) = confine_path(root, doc_rel)?;
    let mut recheck = preview.affected_paths.clone();
    if !recheck.contains(&norm_doc) {
        recheck.push(norm_doc);
        recheck.sort();
    }
    let remaining_hits = check_ignored_paths(root, &recheck).await?;
    Ok(IgnoreFixResult {
        source: preview.source,
        line: preview.line,
        affected_paths: preview.affected_paths,
        remaining_hits,
    })
}

fn managed_pre_commit_block() -> &'static str {
    if let (Some(start), Some(end)) = (
        PRE_COMMIT_SCRIPT.find(PRE_COMMIT_START),
        PRE_COMMIT_SCRIPT.find(PRE_COMMIT_END),
    ) {
        &PRE_COMMIT_SCRIPT[start..end + PRE_COMMIT_END.len()]
    } else {
        PRE_COMMIT_SCRIPT
    }
}

pub async fn ensure_pre_commit_hook(root: &Path) -> Result<bool, DocGitError> {
    if !is_git_repo(root).await {
        return Ok(false);
    }
    let hook_path = git_path(root, "hooks/pre-commit").await?;
    let common_dir = git_common_dir(root).await?;
    let lock_path = common_dir.join("wick-docs-hook.lock");
    tokio::task::spawn_blocking(move || -> Result<bool, DocGitError> {
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)?;
        lock_file.lock()?;
        if let Some(parent) = hook_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let block = managed_pre_commit_block();
        let user_backup = hook_path.with_file_name("pre-commit.wick-user");
        let existing = match fs::read_to_string(&hook_path) {
            Ok(text) => Some(text),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(DocGitError::Io(err)),
        };

        let next_content = match existing {
            Some(ref text) if text.contains(PRE_COMMIT_START) && text.contains(PRE_COMMIT_END) => {
                let start = text.find(PRE_COMMIT_START).unwrap_or(0);
                let end = text.find(PRE_COMMIT_END).unwrap_or(text.len()) + PRE_COMMIT_END.len();
                let mut replaced = String::with_capacity(text.len());
                replaced.push_str(&text[..start]);
                replaced.push_str(block);
                replaced.push_str(&text[end..]);
                if replaced == *text {
                    return Ok(false);
                }
                replaced
            }
            Some(_) => {
                fs::rename(&hook_path, &user_backup)?;
                render_installed_hook(block)
            }
            None => render_installed_hook(block),
        };

        write_atomic(&hook_path, &next_content)?;
        let mut perms = fs::metadata(&hook_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&hook_path, perms)?;
        Ok(true)
    })
    .await
    .map_err(|e| DocGitError::Git(format!("ensure_pre_commit_hook task failed: {e}")))?
}

fn render_installed_hook(block: &str) -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\n{block}\n\nwick_hook_dir=\"$(cd \"$(dirname \"$0\")\" && pwd)\"\nif [ -x \"$wick_hook_dir/pre-commit.wick-user\" ]; then\n  exec \"$wick_hook_dir/pre-commit.wick-user\" \"$@\"\nfi\n"
    )
}

fn has_exclude_block(root: &Path) -> bool {
    let direct_exclude = root.join(".git/info/exclude");
    if direct_exclude.is_file() {
        return fs::read_to_string(&direct_exclude).is_ok_and(|text| text.contains(EXCLUDE_START));
    }
    root.join(".git").is_file()
}

pub async fn startup_sync(root: &Path) -> Result<bool, DocGitError> {
    let has_docs = root.join(DOCS_ROOT).is_dir();
    if !has_docs && !has_exclude_block(root) {
        return Ok(false);
    }
    if !is_git_repo(root).await {
        return Ok(false);
    }
    sync_exclude(root).await?;
    if has_docs {
        ensure_pre_commit_hook(root).await?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    fn git_sync(cwd: &Path, args: &[&str]) -> std::process::Output {
        std::process::Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args(args)
            .output()
            .expect("git command should run")
    }

    fn init_git_repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        assert!(git_sync(dir.path(), &["init", "-q"]).status.success());
        assert!(
            git_sync(dir.path(), &["config", "user.email", "test@example.com"])
                .status
                .success()
        );
        assert!(git_sync(dir.path(), &["config", "user.name", "Tester"])
            .status
            .success());
        dir
    }

    #[test]
    fn status_normalization_handles_canonical_and_aliases() {
        assert_eq!(normalize_status(None, None), (DocStatus::Open, None));
        assert_eq!(
            normalize_status(Some("todo"), None),
            (DocStatus::Open, None)
        );
        assert_eq!(
            normalize_status(Some("in-review"), None),
            (DocStatus::InProgress, None)
        );
        assert_eq!(
            normalize_status(Some("waiting-approval"), None),
            (DocStatus::InProgress, None)
        );
        assert_eq!(
            normalize_status(Some("fixed"), None),
            (DocStatus::Done, Some(DocResolution::Fixed))
        );
        assert_eq!(
            normalize_status(Some("accepted"), None),
            (DocStatus::Done, Some(DocResolution::Accepted))
        );
        assert_eq!(
            normalize_status(Some("parked"), None),
            (DocStatus::Blocked, Some(DocResolution::Parked))
        );
        assert_eq!(
            normalize_status(Some("done"), Some("accepted")),
            (DocStatus::Done, Some(DocResolution::Accepted))
        );
    }

    #[test]
    fn frontmatter_preserves_unknown_keys_and_omits_false_local() {
        let input = "---\nTITLE: Auth Flow\nStatus: waiting-approval\nCustom_Tag: alpha\nblocked_by:\n  - 01\n  - 02\nlocal: false\n---\n\n# Auth Flow\n";
        let (mut fm, body) = Frontmatter::parse(input);
        assert!(fm.has_frontmatter());
        assert_eq!(fm.title().as_deref(), Some("Auth Flow"));
        assert_eq!(fm.normalized_status(), (DocStatus::InProgress, None));
        assert_eq!(fm.get("custom_tag"), Some("alpha"));
        assert_eq!(fm.blocked_by(), vec!["01", "02"]);
        assert!(!fm.is_local());

        fm.set_status(DocStatus::Done, Some(DocResolution::Fixed));
        let rendered = fm.to_markdown(body);
        assert!(rendered.contains("custom_tag: alpha\n"));
        assert!(rendered.contains("status: done\n"));
        assert!(rendered.contains("resolution: fixed\n"));
        assert!(rendered.contains("blocked_by:\n  - 01\n  - 02\n"));
        assert!(!rendered.contains("local:"));

        fm.set_local(true);
        let local_rendered = fm.to_markdown(body);
        assert!(local_rendered.contains("local: true\n"));
        fm.set_local(false);
        assert!(!fm.to_markdown(body).contains("local:"));
    }

    #[test]
    fn templates_and_note_docs_expose_expected_metadata() {
        for tpl in [
            DocTemplate::Decisions,
            DocTemplate::Design,
            DocTemplate::Issue,
            DocTemplate::Guide,
        ] {
            let meta = template_meta(tpl);
            assert!(!meta.allowed_components.is_empty());
            if tpl == DocTemplate::Issue {
                assert_eq!(
                    meta.allowed_components,
                    [
                        "CodeDiff",
                        "Board",
                        "Callout",
                        "DataTable",
                        "MetricGrid",
                        "Grill"
                    ]
                );
            }
            let doc = render_template(tpl, "Test Title", false);
            assert!(!meta.required_headings.is_empty());
            for heading in meta.required_headings {
                assert!(doc.contains(&format!("## {heading}")));
            }
            assert!(!doc.contains("local:"));
        }
        let local_issue = render_template(DocTemplate::Issue, "Local Bug", true);
        assert!(local_issue.contains("local: true\n"));
        assert!(local_issue.contains("status: open\n"));

        let (fm, _) = Frontmatter::parse("---\ntype: note\ntitle: Build Log\n---\n");
        assert!(is_note_doc(&fm, ".wick/docs/specs/foo/build-log.md"));
    }

    #[test]
    fn adr_template_exposes_expected_metadata() {
        let meta = template_meta(DocTemplate::Adr);
        assert!(!meta.allowed_components.is_empty());
        let doc = render_template(DocTemplate::Adr, "Test Title", false);
        assert!(meta.required_headings.is_empty());
        assert!(doc.contains(
            "# Test Title\n\nWrite 1-3 sentences: the context, the decision, and why.\n"
        ));
        assert!(!doc.contains("## Context"));
        assert!(!doc.contains("- Status:"));
        assert!(!doc.contains("local:"));
    }

    #[test]
    fn slugs_and_tracking_scoping_enforce_wick_docs_boundary() {
        assert!(is_valid_spec_slug("readable-specs"));
        assert!(is_valid_spec_slug("a"));
        let long_slug = "a".repeat(65);
        for bad in ["-bad", "bad-", "BadSlug", long_slug.as_str()] {
            assert!(!is_valid_spec_slug(bad));
        }

        for managed in [
            ".wick/docs/specs/foo/decisions.md",
            ".wick/docs/issues/001-a/issue.md",
        ] {
            assert!(is_tracking_managed(managed));
        }
        for unmanaged in [
            "README.md",
            "CLAUDE.md",
            "AGENTS.md",
            "GLOSSARY.md",
            "docs/guide/docs.md",
            ".wick/docs/../README.md",
        ] {
            assert!(!is_tracking_managed(unmanaged));
        }

        assert!(is_repo_doc("README.md"));
        assert!(is_repo_doc("docs/guide/docs.md"));
        assert!(!is_repo_doc(".wick/docs/specs/foo/decisions.md"));
    }

    #[test]
    fn confine_path_rejects_traversal_and_symlinks() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(".wick/docs/specs")).unwrap();
        symlink(outside.path(), dir.path().join(".wick/docs/escape")).unwrap();

        assert!(confine_path(dir.path(), "../secret.md").is_err());
        assert!(confine_path(dir.path(), "/etc/passwd").is_err());
        assert!(confine_path(dir.path(), ".wick/docs/escape/new.md").is_err());
        assert!(confine_path(dir.path(), ".wick/docs/specs/ok/decisions.md").is_ok());
    }

    #[tokio::test]
    async fn worktree_safe_exclude_sync_preserves_other_branches_and_handles_ticket_dirs() {
        let dir = init_git_repo();
        let root = dir.path();
        fs::write(root.join("README.md"), "# repo\n").unwrap();
        assert!(git_sync(root, &["add", "README.md"]).status.success());
        assert!(git_sync(root, &["commit", "-m", "init"]).status.success());

        let wt_parent = TempDir::new().unwrap();
        let wt_path = wt_parent.path().join("wt2");
        assert!(git_sync(
            root,
            &[
                "worktree",
                "add",
                wt_path.to_str().unwrap(),
                "-b",
                "branch-b"
            ],
        )
        .status
        .success());

        let main_issue = root.join(".wick/docs/issues/001-local/issue.md");
        fs::create_dir_all(main_issue.parent().unwrap()).unwrap();
        fs::write(&main_issue, "---\ntitle: Local\nlocal: true\n---\n").unwrap();
        sync_exclude(root).await.unwrap();

        let exclude_path = git_path(root, "info/exclude").await.unwrap();
        let text = fs::read_to_string(&exclude_path).unwrap();
        assert!(text.contains(".wick/docs/issues/001-local/issue.md\n"));
        assert!(text.contains(".wick/docs/issues/001-local/\n"));

        let wt_doc = wt_path.join(".wick/docs/specs/s1/decisions.md");
        fs::create_dir_all(wt_doc.parent().unwrap()).unwrap();
        fs::write(&wt_doc, "---\nlocal: true\n---\n").unwrap();
        sync_exclude(&wt_path).await.unwrap();

        let text_after_wt = fs::read_to_string(&exclude_path).unwrap();
        assert!(text_after_wt.contains(".wick/docs/issues/001-local/issue.md\n"));
        assert!(text_after_wt.contains(".wick/docs/issues/001-local/\n"));
        assert!(text_after_wt.contains(".wick/docs/specs/s1/decisions.md\n"));

        fs::write(&main_issue, "---\ntitle: Tracked\n---\n").unwrap();
        sync_exclude(root).await.unwrap();
        let text_after_toggle = fs::read_to_string(&exclude_path).unwrap();
        assert!(!text_after_toggle.contains("001-local"));
        assert!(text_after_toggle.contains(".wick/docs/specs/s1/decisions.md\n"));
    }

    #[tokio::test]
    async fn batched_check_ignore_and_ignore_fix_blast_radius_work() {
        let dir = init_git_repo();
        let root = dir.path();
        fs::write(root.join(".gitignore"), ".wick/\n").unwrap();
        let d1 = root.join(".wick/docs/specs/alpha/decisions.md");
        let d2 = root.join(".wick/docs/specs/beta/design.md");
        fs::create_dir_all(d1.parent().unwrap()).unwrap();
        fs::create_dir_all(d2.parent().unwrap()).unwrap();
        fs::write(&d1, "# alpha\n").unwrap();
        fs::write(&d2, "# beta\n").unwrap();

        let hits = check_ignored_paths(
            root,
            &[
                ".wick/docs/specs/alpha/decisions.md".to_string(),
                ".wick/docs/specs/beta/design.md".to_string(),
            ],
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].source, ".gitignore");
        assert_eq!(hits[0].line, 1);

        let preview = preview_ignore_fix(root, ".wick/docs/specs/alpha/decisions.md")
            .await
            .unwrap();
        assert_eq!(preview.affected_paths.len(), 2);

        let stale = apply_ignore_fix(
            root,
            ".wick/docs/specs/alpha/decisions.md",
            ".gitignore",
            99,
            None,
            "",
        )
        .await;
        assert!(matches!(stale, Err(DocGitError::StaleIgnoreRule { .. })));

        let fixed = apply_ignore_fix(
            root,
            ".wick/docs/specs/alpha/decisions.md",
            ".gitignore",
            1,
            Some(&preview.source_version),
            "",
        )
        .await
        .unwrap();
        assert!(fixed.remaining_hits.is_empty());

        fs::write(
            root.join(".gitignore"),
            "*.md\n!.wick/docs/specs/alpha/decisions.md\n",
        )
        .unwrap();
        let negated_hits = check_ignored_paths(
            root,
            &[
                ".wick/docs/specs/alpha/decisions.md".to_string(),
                ".wick/docs/specs/beta/design.md".to_string(),
            ],
        )
        .await
        .unwrap();
        assert_eq!(negated_hits.len(), 1);
        assert_eq!(negated_hits[0].path, ".wick/docs/specs/beta/design.md");

        let clean = check_ignored_paths(root, &[".wick/docs/specs/alpha/decisions.md".to_string()])
            .await
            .unwrap();
        assert!(clean.is_empty());

        let git_err = check_ignored_paths(root, &["../outside.md".to_string()])
            .await
            .unwrap_err();
        assert!(matches!(git_err, DocGitError::Git(_)));
    }

    #[tokio::test]
    async fn startup_sync_skips_clean_repos_and_pre_commit_preserves_user_hook() {
        let dir = init_git_repo();
        let root = dir.path();

        assert!(!startup_sync(root).await.unwrap());
        assert!(!root.join(".git/hooks/pre-commit").exists());

        let hooks_dir = root.join(".git/hooks");
        fs::create_dir_all(&hooks_dir).unwrap();
        let user_hook_marker = root.join("user-hook-ran");
        let existing_hook = hooks_dir.join("pre-commit");
        fs::write(
            &existing_hook,
            format!(
                "#!/usr/bin/env bash\ntouch \"{}\"\nexit 0\n",
                user_hook_marker.display()
            ),
        )
        .unwrap();
        let mut perms = fs::metadata(&existing_hook).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&existing_hook, perms).unwrap();

        let local_doc = root.join(".wick/docs/specs/foo/decisions.md");
        fs::create_dir_all(local_doc.parent().unwrap()).unwrap();
        fs::write(&local_doc, "---\ntitle: Local\nlocal: true\n---\nBody\n").unwrap();

        assert!(startup_sync(root).await.unwrap());
        assert!(hooks_dir.join("pre-commit.wick-user").exists());
        assert!(!ensure_pre_commit_hook(root).await.unwrap());

        assert!(
            git_sync(root, &["add", "-f", ".wick/docs/specs/foo/decisions.md"])
                .status
                .success()
        );
        let blocked = git_sync(root, &["commit", "-m", "should fail"]);
        assert!(!blocked.status.success());
        assert!(!user_hook_marker.exists());

        fs::write(
            &local_doc,
            "---\ntitle: Tracked\n---\nIn prose:\nlocal: true\n",
        )
        .unwrap();
        assert!(
            git_sync(root, &["add", ".wick/docs/specs/foo/decisions.md"])
                .status
                .success()
        );
        let allowed = git_sync(root, &["commit", "-m", "should pass"]);
        assert!(
            allowed.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&allowed.stderr)
        );
        assert!(user_hook_marker.exists());
        let outside_doc = root.join("docs/guide.md");
        fs::create_dir_all(outside_doc.parent().unwrap()).unwrap();
        fs::write(&outside_doc, "---\ntitle: Guide\nlocal: true\n---\n").unwrap();
        assert!(git_sync(root, &["add", "docs/guide.md"]).status.success());
        assert!(git_sync(root, &["commit", "-m", "outside docs allowed"])
            .status
            .success());
    }

    #[tokio::test]
    async fn excludes_outside_root_symlink_and_concurrent_sync_edges() {
        let dir = init_git_repo();
        let root = dir.path();
        fs::write(root.join("README.md"), "hi\n").unwrap();
        assert!(git_sync(root, &["add", "README.md"]).status.success());
        assert!(git_sync(root, &["commit", "-m", "init"]).status.success());

        let outside = TempDir::new().unwrap();
        let outside_excludes = outside.path().join("global-ignore");
        fs::write(&outside_excludes, "*.local.md\n").unwrap();
        assert!(git_sync(
            root,
            &[
                "config",
                "core.excludesFile",
                outside_excludes.to_str().unwrap()
            ],
        )
        .status
        .success());
        let ignored_doc = root.join(".wick/docs/specs/s1/note.local.md");
        fs::create_dir_all(ignored_doc.parent().unwrap()).unwrap();
        fs::write(&ignored_doc, "# note\n").unwrap();
        let err = preview_ignore_fix(root, ".wick/docs/specs/s1/note.local.md")
            .await
            .unwrap_err();
        assert!(matches!(err, DocGitError::IgnoreSourceOutsideRoot(_)));

        let escape_target = outside.path().join("secret.md");
        fs::write(&escape_target, "secret").unwrap();
        let link = root.join(".wick/docs/specs/s1/escape.md");
        std::os::unix::fs::symlink(&escape_target, &link).unwrap();
        assert!(matches!(
            confine_path(root, ".wick/docs/specs/s1/escape.md"),
            Err(PathError::EscapesRoot(_))
        ));
        fs::remove_file(&link).unwrap();

        let wt_parent = TempDir::new().unwrap();
        let wt_path = wt_parent.path().join("wt-concurrent");
        assert!(git_sync(
            root,
            &[
                "worktree",
                "add",
                wt_path.to_str().unwrap(),
                "-b",
                "wt-conc"
            ],
        )
        .status
        .success());
        let d1 = root.join(".wick/docs/specs/a/decisions.md");
        let d2 = wt_path.join(".wick/docs/specs/b/design.md");
        fs::create_dir_all(d1.parent().unwrap()).unwrap();
        fs::create_dir_all(d2.parent().unwrap()).unwrap();
        fs::write(&d1, "---\nlocal: true\n---\n").unwrap();
        fs::write(&d2, "---\nlocal: true\n---\n").unwrap();
        let (r1, r2) = tokio::join!(sync_exclude(root), sync_exclude(&wt_path));
        r1.unwrap();
        r2.unwrap();
        let exclude_path = git_path(root, "info/exclude").await.unwrap();
        let text = fs::read_to_string(&exclude_path).unwrap();
        assert!(text.contains(".wick/docs/specs/a/decisions.md\n"));
        assert!(text.contains(".wick/docs/specs/b/design.md\n"));

        fs::remove_file(&d1).unwrap();
        sync_exclude_removing(root, &[".wick/docs/specs/a/decisions.md".to_string()])
            .await
            .unwrap();
        let after_rm = fs::read_to_string(&exclude_path).unwrap();
        assert!(!after_rm.contains(".wick/docs/specs/a/decisions.md"));
        assert!(after_rm.contains(".wick/docs/specs/b/design.md\n"));
    }
}
