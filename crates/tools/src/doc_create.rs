use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::project_docs::{
    check_ignored_paths, confine_path, ensure_pre_commit_hook, is_valid_spec_slug, normalize_title,
    render_template, sync_exclude, sync_exclude_removing, template_meta, ticket_dir_for_rel,
    DocTemplate, DOCS_ROOT,
};
use crate::tag::{content_hash, content_tag, line_count, lines_of};
use crate::{ToolError, ToolOutput, ToolResult, Toolbox};

#[derive(Deserialize)]
struct DocCreateArgs {
    template: String,
    slug: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    spec: Option<String>,
    #[serde(default)]
    local: bool,
}

pub async fn run(toolbox: &Toolbox, args: &Value) -> ToolResult<ToolOutput> {
    let args: DocCreateArgs = serde_json::from_value(args.clone())?;
    let template = DocTemplate::parse(&args.template)
        .ok_or_else(|| ToolError::msg(format!("unknown template {:?}", args.template)))?;
    let slug = args.slug.trim();
    if !is_valid_spec_slug(slug) {
        return Err(ToolError::msg(format!("invalid slug {:?}", args.slug)));
    }
    let spec = args.spec.as_deref().map(str::trim);
    if let Some(spec) = spec {
        if !is_valid_spec_slug(spec) {
            return Err(ToolError::msg(format!(
                "invalid spec {:?}",
                args.spec.unwrap_or_default()
            )));
        }
    }
    let normalized = normalize_title(args.title.as_deref().unwrap_or_default());
    let title = if normalized.is_empty() {
        slug
    } else {
        normalized.as_str()
    };
    let text = render_template(template, title, args.local);
    let root = toolbox.root();
    let (rel, abs) = create_doc(root, template, slug, spec, &text)?;
    let warnings = if args.local {
        if let Err(error) = sync_exclude(root).await {
            rollback_created(root, &rel, &abs, true).await;
            return Err(ToolError::msg(error.to_string()));
        }
        if let Err(error) = ensure_pre_commit_hook(root).await {
            rollback_created(root, &rel, &abs, true).await;
            return Err(ToolError::msg(error.to_string()));
        }
        Vec::new()
    } else {
        match check_ignored_paths(root, std::slice::from_ref(&rel)).await {
            Ok(hits) => hits
                .into_iter()
                .map(|hit| format!("{}:{} {}", hit.source, hit.line, hit.pattern))
                .collect(),
            Err(error) => {
                rollback_created(root, &rel, &abs, false).await;
                return Err(ToolError::msg(error.to_string()));
            }
        }
    };
    let hash = content_hash(text.as_bytes());
    let tag = content_tag(text.as_bytes());
    let count = line_count(&text);
    let owned_lines: Vec<String> = lines_of(&text).into_iter().map(str::to_string).collect();
    toolbox
        .seen()
        .record_with_content(&abs, &hash, owned_lines, 1..=count.max(1) as u32, true);
    let mut output_text = format!("[{rel}#{tag}] created ({count} lines)");
    for warning in &warnings {
        output_text.push_str("\nwarning: ");
        output_text.push_str(warning);
    }
    Ok(ToolOutput::structured(
        output_text,
        json!({
            "path": rel,
            "tag": tag,
            "template": template_meta(template).id,
            "local": args.local,
            "warnings": warnings,
        }),
    ))
}

async fn rollback_created(root: &Path, rel: &str, abs: &Path, clean_exclude: bool) {
    if abs.file_name().is_some_and(|name| name == "issue.md") {
        if let Some(parent) = abs.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    } else {
        let _ = fs::remove_file(abs);
    }
    if clean_exclude {
        let mut removed = vec![rel.to_string()];
        if let Some(ticket_dir) = ticket_dir_for_rel(rel) {
            removed.push(ticket_dir);
        }
        let _ = sync_exclude_removing(root, &removed).await;
    }
}

fn create_doc(
    root: &Path,
    template: DocTemplate,
    slug: &str,
    spec: Option<&str>,
    text: &str,
) -> ToolResult<(String, PathBuf)> {
    match template {
        DocTemplate::Decisions | DocTemplate::Design => {
            let target = spec.unwrap_or(slug);
            let file = if template == DocTemplate::Decisions {
                "decisions.md"
            } else {
                "design.md"
            };
            let rel = format!("{DOCS_ROOT}/specs/{target}/{file}");
            let abs = write_singleton(root, &rel, text)?;
            Ok((rel, abs))
        }
        DocTemplate::Issue => create_issue(root, spec, slug, text),
        DocTemplate::Adr => create_adr(root, slug, text),
        DocTemplate::Guide => {
            let rel = format!("{DOCS_ROOT}/guides/{slug}.md");
            let abs = write_singleton(root, &rel, text)?;
            Ok((rel, abs))
        }
    }
}

fn abs_for(root: &Path, rel: &str) -> ToolResult<PathBuf> {
    confine_path(root, rel)
        .map(|(_, abs)| abs)
        .map_err(|error| ToolError::msg(error.to_string()))
}

fn write_new(root: &Path, rel: &str, text: &str) -> ToolResult<Option<PathBuf>> {
    let abs = abs_for(root, rel)?;
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(&abs) {
        Ok(mut file) => {
            file.write_all(text.as_bytes())?;
            Ok(Some(abs))
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn write_singleton(root: &Path, rel: &str, text: &str) -> ToolResult<PathBuf> {
    write_new(root, rel, text)?.ok_or_else(|| ToolError::msg(format!("Doc already exists: {rel}")))
}

fn next_number(parent: &Path, width: usize) -> usize {
    let mut max = 0usize;
    let Ok(entries) = fs::read_dir(parent) else {
        return 1;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(prefix) = name.split('-').next() else {
            continue;
        };
        if prefix.len() < width {
            continue;
        }
        if let Ok(number) = prefix.parse::<usize>() {
            max = max.max(number);
        }
    }
    max + 1
}

fn create_issue(
    root: &Path,
    spec: Option<&str>,
    slug: &str,
    text: &str,
) -> ToolResult<(String, PathBuf)> {
    let parent_rel = match spec {
        Some(spec) => format!("{DOCS_ROOT}/specs/{spec}/issues"),
        None => format!("{DOCS_ROOT}/issues"),
    };
    let parent = abs_for(root, &parent_rel)?;
    fs::create_dir_all(&parent)?;
    let width = if spec.is_some() { 2 } else { 3 };
    let start = next_number(&parent, width);
    for number in start..start.saturating_add(1000) {
        let folder = format!("{number:0width$}-{slug}");
        match fs::create_dir(parent.join(&folder)) {
            Ok(()) => {
                let rel = format!("{parent_rel}/{folder}/issue.md");
                let abs = abs_for(root, &rel)?;
                if let Err(error) = fs::write(&abs, text) {
                    let _ = fs::remove_dir_all(parent.join(&folder));
                    return Err(error.into());
                }
                return Ok((rel, abs));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(ToolError::msg("could not allocate an issue number"))
}

fn create_adr(root: &Path, slug: &str, text: &str) -> ToolResult<(String, PathBuf)> {
    let parent_rel = format!("{DOCS_ROOT}/adr");
    let parent = abs_for(root, &parent_rel)?;
    fs::create_dir_all(&parent)?;
    let start = next_number(&parent, 4);
    for number in start..start.saturating_add(1000) {
        let rel = format!("{parent_rel}/{number:04}-{slug}.md");
        if let Some(abs) = write_new(root, &rel, text)? {
            return Ok((rel, abs));
        }
    }
    Err(ToolError::msg("could not allocate an ADR number"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ToolConfig;
    use std::process::Command;

    fn setup(init_git: bool) -> (tempfile::TempDir, Toolbox) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir_all(&root).unwrap();
        if init_git {
            let status = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["init", "-q"])
                .status()
                .unwrap();
            assert!(status.success());
        }
        let spill = dir.path().join("spill");
        let toolbox = Toolbox::new(ToolConfig::new(&root, &spill)).unwrap();
        (dir, toolbox)
    }

    fn create(toolbox: &Toolbox, args: Value) -> ToolResult<ToolOutput> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run(toolbox, &args))
    }

    fn assert_seen(toolbox: &Toolbox, rel: &str, content: &str) {
        let abs = toolbox.jail().resolve_writable(rel).unwrap();
        let hash = content_hash(content.as_bytes());
        let count = line_count(content) as u32;
        assert!(
            toolbox.seen().has_all_lines(&abs, &hash, 1..=count),
            "missing seen snapshot for {rel}"
        );
    }

    #[test]
    fn creates_decisions_design_and_issue_templates_with_skeletons_and_seen_snapshots() {
        let (dir, tb) = setup(false);
        let root = dir.path().join("project");

        let decisions = create(
            &tb,
            json!({"template": "decisions", "slug": "alpha", "title": "Alpha Decisions"}),
        )
        .unwrap();
        assert_eq!(
            decisions.data.as_ref().unwrap()["path"],
            ".wick/docs/specs/alpha/decisions.md"
        );
        let decisions_text =
            fs::read_to_string(root.join(".wick/docs/specs/alpha/decisions.md")).unwrap();
        for heading in [
            "# Alpha Decisions",
            "## Problem",
            "## Facts",
            "## Decisions",
            "## Open questions",
        ] {
            assert!(decisions_text.contains(heading), "missing {heading}");
        }
        assert_seen(&tb, ".wick/docs/specs/alpha/decisions.md", &decisions_text);

        let design = create(
            &tb,
            json!({"template": "design", "slug": "unused", "spec": "alpha", "title": "Alpha Design"}),
        )
        .unwrap();
        assert_eq!(
            design.data.as_ref().unwrap()["path"],
            ".wick/docs/specs/alpha/design.md"
        );
        let design_text =
            fs::read_to_string(root.join(".wick/docs/specs/alpha/design.md")).unwrap();
        for needle in [
            "# Alpha Design",
            "- Status: Draft",
            "- Decisions: ./decisions.md",
            "## Overview",
            "## The problem",
            "## Goals",
            "## Non-goals",
            "## Open questions",
            "## Critical user journeys",
            "## Technical plan",
            "## Alternatives considered",
            "## Risks & Limits",
            "## Detailed implementation plan",
        ] {
            assert!(design_text.contains(needle), "missing {needle}");
        }
        assert_seen(&tb, ".wick/docs/specs/alpha/design.md", &design_text);

        let issue = create(
            &tb,
            json!({"template": "issue", "slug": "fix-bug", "title": "Fix Bug"}),
        )
        .unwrap();
        assert_eq!(
            issue.data.as_ref().unwrap()["path"],
            ".wick/docs/issues/001-fix-bug/issue.md"
        );
        let issue_text =
            fs::read_to_string(root.join(".wick/docs/issues/001-fix-bug/issue.md")).unwrap();
        assert!(issue_text.contains("status: open"));
        assert!(issue_text.contains("# Fix Bug"));
        assert!(issue_text.contains("## Acceptance"));
        assert_seen(&tb, ".wick/docs/issues/001-fix-bug/issue.md", &issue_text);
        let next_issue = create(&tb, json!({"template": "issue", "slug": "next"})).unwrap();
        assert_eq!(
            next_issue.data.as_ref().unwrap()["path"],
            ".wick/docs/issues/002-next/issue.md"
        );
        let spec_issue = create(
            &tb,
            json!({"template": "issue", "slug": "ticket", "spec": "alpha", "title": "Ticket"}),
        )
        .unwrap();
        assert_eq!(
            spec_issue.data.as_ref().unwrap()["path"],
            ".wick/docs/specs/alpha/issues/01-ticket/issue.md"
        );
    }

    #[test]
    fn creates_adr_and_guide_templates_with_skeletons_and_seen_snapshots() {
        let (dir, tb) = setup(false);
        let root = dir.path().join("project");
        let adr = create(
            &tb,
            json!({"template": "adr", "slug": "use-rust", "title": "Use Rust"}),
        )
        .unwrap();
        assert_eq!(
            adr.data.as_ref().unwrap()["path"],
            ".wick/docs/adr/0001-use-rust.md"
        );
        let adr_text = fs::read_to_string(root.join(".wick/docs/adr/0001-use-rust.md")).unwrap();
        for needle in [
            "# Use Rust",
            "Write 1-3 sentences: the context, the decision, and why.",
        ] {
            assert!(adr_text.contains(needle), "missing {needle}");
        }
        for absent in [
            "- Status: Proposed",
            "## Context",
            "## Decision",
            "## Consequences",
        ] {
            assert!(!adr_text.contains(absent), "unexpected {absent}");
        }
        let next_adr = create(&tb, json!({"template": "adr", "slug": "second"})).unwrap();
        assert_eq!(
            next_adr.data.as_ref().unwrap()["path"],
            ".wick/docs/adr/0002-second.md"
        );

        let guide = create(
            &tb,
            json!({"template": "guide", "slug": "getting-started", "title": "Getting Started"}),
        )
        .unwrap();
        let guide_data = guide.data.as_ref().unwrap();
        assert_eq!(guide_data["path"], ".wick/docs/guides/getting-started.md");
        assert_eq!(guide_data["template"], "guide");
        assert_eq!(guide_data["local"], false);
        assert_eq!(guide_data["warnings"], json!([]));
        let guide_text =
            fs::read_to_string(root.join(".wick/docs/guides/getting-started.md")).unwrap();
        for needle in [
            "title: Getting Started",
            "# Getting Started",
            "## Overview",
            "## Usage",
            "## Example",
        ] {
            assert!(guide_text.contains(needle), "missing {needle}");
        }
        assert_seen(&tb, ".wick/docs/guides/getting-started.md", &guide_text);
    }

    #[test]
    fn refuses_to_overwrite_existing_singleton_files() {
        let (_dir, tb) = setup(false);
        create(
            &tb,
            json!({"template": "guide", "slug": "dup", "title": "First"}),
        )
        .unwrap();
        let err = create(
            &tb,
            json!({"template": "guide", "slug": "dup", "title": "Second"}),
        )
        .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
        create(
            &tb,
            json!({"template": "decisions", "slug": "spec", "title": "First"}),
        )
        .unwrap();
        let err = create(
            &tb,
            json!({"template": "decisions", "slug": "spec", "title": "Second"}),
        )
        .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
        create(
            &tb,
            json!({"template": "design", "slug": "spec", "title": "First"}),
        )
        .unwrap();
        let err = create(
            &tb,
            json!({"template": "design", "slug": "spec", "title": "Second"}),
        )
        .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn local_true_syncs_exclude_and_installs_hook() {
        let (dir, tb) = setup(true);
        let root = dir.path().join("project");
        let out = create(
            &tb,
            json!({"template": "guide", "slug": "local-guide", "local": true}),
        )
        .unwrap();
        assert_eq!(out.data.as_ref().unwrap()["local"], true);
        let exclude = fs::read_to_string(root.join(".git/info/exclude")).unwrap();
        assert!(
            exclude.contains(".wick/docs/guides/local-guide.md"),
            "{exclude}"
        );
        assert!(root.join(".git/hooks/pre-commit").exists());
        let guide = fs::read_to_string(root.join(".wick/docs/guides/local-guide.md")).unwrap();
        assert!(guide.contains("local: true"), "{guide}");
    }

    #[test]
    fn local_false_reports_gitignore_hits_as_file_line_pattern() {
        let (dir, tb) = setup(true);
        let root = dir.path().join("project");
        fs::write(root.join(".gitignore"), ".wick/docs/\n").unwrap();
        let out = create(
            &tb,
            json!({"template": "guide", "slug": "ignored-guide", "local": false}),
        )
        .unwrap();
        let warnings = out.data.as_ref().unwrap()["warnings"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0], ".gitignore:1 .wick/docs/");
        assert!(out.contains(".gitignore:1 .wick/docs/"), "got: {out}");
        let guide = fs::read_to_string(root.join(".wick/docs/guides/ignored-guide.md")).unwrap();
        assert!(!guide.contains("local: true"), "{guide}");
    }

    #[test]
    fn rejects_unknown_template_and_invalid_slugs() {
        let (_dir, tb) = setup(false);
        assert!(create(&tb, json!({"template": "unknown", "slug": "ok"})).is_err());
        assert!(create(&tb, json!({"template": "guide", "slug": "Bad_Slug"})).is_err());
        assert!(create(
            &tb,
            json!({"template": "design", "slug": "ok", "spec": "Bad_Spec"})
        )
        .is_err());
        assert!(create(&tb, json!({"template": "guide", "slug": "-bad"})).is_err());
    }
    #[test]
    fn blank_and_multiline_titles_fall_back_or_sanitize() {
        let (dir, tb) = setup(false);
        let root = dir.path().join("project");
        let blank = create(
            &tb,
            json!({"template": "guide", "slug": "blank-title", "title": " \r\n "}),
        )
        .unwrap();
        assert_eq!(
            blank.data.as_ref().unwrap()["path"],
            ".wick/docs/guides/blank-title.md"
        );
        let blank_text = fs::read_to_string(root.join(".wick/docs/guides/blank-title.md")).unwrap();
        assert!(blank_text.contains("# blank-title"), "{blank_text}");
        assert_seen(&tb, ".wick/docs/guides/blank-title.md", &blank_text);

        let messy = create(
            &tb,
            json!({"template": "guide", "slug": "messy-title", "title": "  Hello\r\nWorld  "}),
        )
        .unwrap();
        assert_eq!(
            messy.data.as_ref().unwrap()["path"],
            ".wick/docs/guides/messy-title.md"
        );
        let messy_text = fs::read_to_string(root.join(".wick/docs/guides/messy-title.md")).unwrap();
        assert!(messy_text.contains("# Hello  World"), "{messy_text}");
        assert!(!messy_text.contains('\r'), "{messy_text}");
        assert_seen(&tb, ".wick/docs/guides/messy-title.md", &messy_text);
    }

    #[test]
    fn local_sync_failure_rolls_back_file_before_recording_seen() {
        let (dir, tb) = setup(true);
        let root = dir.path().join("project");
        let info = root.join(".git/info");
        if info.exists() {
            fs::remove_dir_all(&info).unwrap();
        }
        fs::write(&info, "not a directory").unwrap();
        let err = create(
            &tb,
            json!({"template": "guide", "slug": "rollback-guide", "local": true}),
        )
        .unwrap_err();
        assert!(!err.to_string().is_empty());
        let rel = ".wick/docs/guides/rollback-guide.md";
        assert!(!root.join(rel).exists());
        let abs = tb.jail().resolve_writable(rel).unwrap();
        let content = render_template(DocTemplate::Guide, "rollback-guide", true);
        let hash = content_hash(content.as_bytes());
        let count = line_count(&content) as u32;
        assert!(!tb.seen().has_all_lines(&abs, &hash, 1..=count));
    }
}
