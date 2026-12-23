use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::attachments;
use crate::project_docs::{
    self, confine_path, is_note_doc, is_repo_doc, is_tracking_managed, is_valid_spec_slug,
    render_template, ticket_dir_for_rel, write_atomic, DocGitError, DocTemplate, Frontmatter,
    IgnoreFixPreview, IgnoreFixResult, IgnoreHit, PathError, DOCS_ROOT,
};
use crate::state::AppState;

pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DocKind {
    Decisions,
    Design,
    Issue,
    Adr,
    Guide,
    Note,
    Repo,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocSummaryDto {
    pub path: String,
    pub title: String,
    pub kind: DocKind,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    pub local: bool,
    pub tracking_managed: bool,
    pub ignored: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignore_hit: Option<IgnoreHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocDto {
    pub path: String,
    pub title: String,
    pub kind: DocKind,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    pub local: bool,
    pub tracking_managed: bool,
    pub text: String,
    pub version: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub ignore_hits: Vec<IgnoreHit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct DocPathQuery {
    pub path: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateDocRequest {
    pub template: String,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default)]
    pub local: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDocRequest {
    pub path: String,
    pub text: String,
    pub base_version: String,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveDocRequest {
    pub path: String,
    pub spec: String,
    #[serde(default)]
    pub base_version: Option<String>,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrackingRequest {
    pub path: String,
    pub local: bool,
    pub base_version: String,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyIgnoreFixRequest {
    pub path: String,
    pub source: String,
    pub line: usize,
    #[serde(default)]
    pub base_version: Option<String>,
    pub edit: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachDocRequest {
    pub path: String,
    pub name: String,
    pub image_base64: String,
    #[serde(default)]
    pub original_name: Option<String>,
    #[serde(default)]
    pub original_base64: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachedDocDto {
    pub path: String,
}

#[utoipa::path(
    get,
    path = "/api/projects/{id}/docs",
    params(("id" = String, Path, description = "Project id")),
    responses(
        (status = 200, description = "Project Docs (managed and repo Docs)", body = Vec<DocSummaryDto>),
        (status = 404, description = "Project not found")
    )
)]
pub async fn list_docs(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Vec<DocSummaryDto>>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let root_clone = root.clone();
    let entries = tokio::task::spawn_blocking(move || scan_docs(&root_clone))
        .await
        .map_err(|e| internal_error(e.to_string()))?
        .map_err(io_error)?;

    let tracked_paths: Vec<String> = entries
        .iter()
        .filter(|entry| entry.tracking_managed && !entry.local)
        .map(|entry| entry.path.clone())
        .collect();
    let hits = project_docs::check_ignored_paths(&root, &tracked_paths)
        .await
        .map_err(git_error)?;
    let mut hit_by_path: HashMap<String, IgnoreHit> = HashMap::new();
    for hit in hits {
        hit_by_path.entry(hit.path.clone()).or_insert(hit);
    }

    let list = entries
        .into_iter()
        .map(|entry| {
            let ignore_hit = hit_by_path.remove(&entry.path);
            DocSummaryDto {
                path: entry.path,
                title: entry.title,
                kind: entry.kind,
                status: entry.status,
                resolution: entry.resolution,
                spec: entry.spec,
                local: entry.local,
                tracking_managed: entry.tracking_managed,
                ignored: ignore_hit.is_some(),
                ignore_hit,
            }
        })
        .collect();
    Ok(Json(list))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/docs",
    params(("id" = String, Path, description = "Project id")),
    request_body = CreateDocRequest,
    responses(
        (status = 201, description = "Doc created", body = DocDto),
        (status = 400, description = "Invalid template, title, slug, or size"),
        (status = 404, description = "Project not found"),
        (status = 409, description = "Doc already exists")
    )
)]
pub async fn create_doc(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<CreateDocRequest>,
) -> Result<(StatusCode, Json<DocDto>), (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let template = DocTemplate::parse(&payload.template).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Unknown template: {}", payload.template),
        )
    })?;
    let title = normalize_title(&payload.title);
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Doc title is required".to_string()));
    }
    let spec = match payload.spec.as_deref() {
        Some(raw) => {
            let trimmed = raw.trim();
            if !is_valid_spec_slug(trimmed) {
                return Err((StatusCode::BAD_REQUEST, format!("Invalid spec slug: {raw}")));
            }
            Some(trimmed.to_string())
        }
        None => None,
    };

    let text = build_doc_markdown(template, &title, payload.body.as_deref(), payload.local);
    if text.len() > MAX_TEXT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Doc text exceeds {MAX_TEXT_BYTES} bytes"),
        ));
    }

    let rel = allocate_and_write_doc(
        &root,
        template,
        &title,
        payload.slug.as_deref(),
        spec.as_deref(),
        &text,
    )?;

    if payload.local {
        project_docs::sync_exclude(&root).await.map_err(git_error)?;
        project_docs::ensure_pre_commit_hook(&root)
            .await
            .map_err(git_error)?;
    }

    let mut dto = load_doc(&root, &rel)?;
    if !dto.local {
        dto.ignore_hits = project_docs::check_ignored_paths(&root, std::slice::from_ref(&rel))
            .await
            .map_err(git_error)?;
    }
    Ok((StatusCode::CREATED, Json(dto)))
}

#[utoipa::path(
    get,
    path = "/api/projects/{id}/docs/item",
    params(
        ("id" = String, Path, description = "Project id"),
        DocPathQuery
    ),
    responses(
        (status = 200, description = "Doc with text and version", body = DocDto),
        (status = 400, description = "Invalid Doc path"),
        (status = 404, description = "Project or Doc not found")
    )
)]
pub async fn get_doc(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<DocPathQuery>,
) -> Result<Json<DocDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let (norm, _) = validate_doc_path(&root, &query.path)?;
    let mut dto = load_doc(&root, &norm)?;
    if dto.tracking_managed && !dto.local {
        dto.ignore_hits = project_docs::check_ignored_paths(&root, &[norm])
            .await
            .map_err(git_error)?;
    }
    Ok(Json(dto))
}

#[utoipa::path(
    put,
    path = "/api/projects/{id}/docs/item",
    params(("id" = String, Path, description = "Project id")),
    request_body = UpdateDocRequest,
    responses(
        (status = 200, description = "Doc saved", body = DocDto),
        (status = 400, description = "Invalid Doc path, local: true on repo Doc, or text over 256 KiB"),
        (status = 404, description = "Project or Doc not found"),
        (status = 409, description = "Doc changed on disk")
    )
)]
pub async fn put_doc(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<UpdateDocRequest>,
) -> Result<Json<DocDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let (norm, abs_path) = validate_doc_path(&root, &payload.path)?;
    if !abs_path.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Doc {norm} not found")));
    }
    if payload.text.len() > MAX_TEXT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Doc text exceeds {MAX_TEXT_BYTES} bytes"),
        ));
    }
    let managed = is_tracking_managed(&norm);
    let (fm, _) = Frontmatter::parse(&payload.text);
    if !managed && fm.is_local() {
        return Err((
            StatusCode::BAD_REQUEST,
            "local: true tracking is only allowed for Docs under .wick/docs/".to_string(),
        ));
    }

    let metadata = fs::metadata(&abs_path).map_err(io_error)?;
    let current_version = project_docs::file_version(&metadata);
    if payload.base_version != current_version && payload.force != Some(true) {
        return Err((
            StatusCode::CONFLICT,
            "Doc changed since it was loaded".to_string(),
        ));
    }
    write_atomic(&abs_path, &payload.text).map_err(io_error)?;

    if managed {
        if fm.is_local() {
            project_docs::sync_exclude(&root).await.map_err(git_error)?;
            project_docs::ensure_pre_commit_hook(&root)
                .await
                .map_err(git_error)?;
        } else {
            let mut removed = vec![norm.clone()];
            if let Some(dir) = ticket_dir_for_rel(&norm) {
                removed.push(dir);
            }
            project_docs::sync_exclude_removing(&root, &removed)
                .await
                .map_err(git_error)?;
        }
    }

    let mut dto = load_doc(&root, &norm)?;
    if dto.tracking_managed && !dto.local {
        dto.ignore_hits = project_docs::check_ignored_paths(&root, &[norm])
            .await
            .map_err(git_error)?;
    }
    Ok(Json(dto))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/docs/move",
    params(("id" = String, Path, description = "Project id")),
    request_body = MoveDocRequest,
    responses(
        (status = 200, description = "Loose Issue moved into spec", body = DocDto),
        (status = 400, description = "Invalid loose Issue path or spec slug"),
        (status = 404, description = "Project or Doc not found"),
        (status = 409, description = "Doc changed on disk")
    )
)]
pub async fn move_doc(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<MoveDocRequest>,
) -> Result<Json<DocDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let spec = payload.spec.trim();
    if !is_valid_spec_slug(spec) {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Invalid spec slug: {}", payload.spec),
        ));
    }
    let (norm, src_file) = confine_path(&root, &payload.path).map_err(path_error)?;
    let loose_folder = parse_loose_issue_folder(&norm).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Only loose Issues under .wick/docs/issues/ can be moved: {norm}"),
        )
    })?;
    if !src_file.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Doc {norm} not found")));
    }
    if let Some(base_ver) = payload.base_version.as_deref() {
        let meta = fs::metadata(&src_file).map_err(io_error)?;
        if base_ver != project_docs::file_version(&meta) && payload.force != Some(true) {
            return Err((
                StatusCode::CONFLICT,
                "Doc changed since it was loaded".to_string(),
            ));
        }
    }

    let slug = loose_folder
        .split_once('-')
        .map(|(_, s)| s)
        .unwrap_or("issue");
    let src_dir = src_file
        .parent()
        .ok_or_else(|| internal_error("Loose issue has no parent directory".to_string()))?;
    let spec_issues_rel = format!("{DOCS_ROOT}/specs/{spec}/issues");
    let (_, spec_issues_dir) = confine_path(&root, &spec_issues_rel).map_err(path_error)?;
    fs::create_dir_all(&spec_issues_dir).map_err(io_error)?;

    let mut number = next_prefixed_number(&spec_issues_dir, 2, true);
    let mut new_folder = None;
    for _ in 0..32 {
        let folder = format!("{number:02}-{slug}");
        let dest_dir = spec_issues_dir.join(&folder);
        if dest_dir.exists() {
            number += 1;
            continue;
        }
        match fs::rename(src_dir, &dest_dir) {
            Ok(()) => {
                new_folder = Some(folder);
                break;
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(err) => return Err(io_error(err)),
        }
    }
    let Some(new_folder) = new_folder else {
        return Err(internal_error(
            "Could not allocate target ticket folder".to_string(),
        ));
    };

    let mut removed = vec![norm.clone()];
    if let Some(old_dir) = ticket_dir_for_rel(&norm) {
        removed.push(old_dir);
    }
    project_docs::sync_exclude_removing(&root, &removed)
        .await
        .map_err(git_error)?;

    let new_rel = format!("{spec_issues_rel}/{new_folder}/issue.md");
    let mut dto = load_doc(&root, &new_rel)?;
    if !dto.local {
        dto.ignore_hits = project_docs::check_ignored_paths(&root, &[new_rel])
            .await
            .map_err(git_error)?;
    }
    Ok(Json(dto))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/docs/tracking",
    params(("id" = String, Path, description = "Project id")),
    request_body = TrackingRequest,
    responses(
        (status = 200, description = "Doc tracking updated", body = DocDto),
        (status = 400, description = "Doc is not under .wick/docs/"),
        (status = 404, description = "Project or Doc not found"),
        (status = 409, description = "Doc changed on disk")
    )
)]
pub async fn set_doc_tracking(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<TrackingRequest>,
) -> Result<Json<DocDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let (norm, abs_path) = confine_path(&root, &payload.path).map_err(path_error)?;
    if !is_tracking_managed(&norm) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Tracking toggle is only supported for Docs under .wick/docs/".to_string(),
        ));
    }
    if !abs_path.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Doc {norm} not found")));
    }

    let metadata = fs::metadata(&abs_path).map_err(io_error)?;
    let current_version = project_docs::file_version(&metadata);
    if payload.base_version != current_version && payload.force != Some(true) {
        return Err((
            StatusCode::CONFLICT,
            "Doc changed since it was loaded".to_string(),
        ));
    }

    let raw = fs::read_to_string(&abs_path).map_err(io_error)?;
    let (mut fm, body) = Frontmatter::parse(&raw);
    fm.set_local(payload.local);
    let updated = fm.to_markdown(body);
    write_atomic(&abs_path, &updated).map_err(io_error)?;

    let mut warning = None;
    let mut ignore_hits = Vec::new();
    if payload.local {
        project_docs::sync_exclude(&root).await.map_err(git_error)?;
        project_docs::ensure_pre_commit_hook(&root)
            .await
            .map_err(git_error)?;
        project_docs::unstage_cached(&root, &norm)
            .await
            .map_err(git_error)?;
        if project_docs::exists_in_head(&root, &norm)
            .await
            .map_err(git_error)?
        {
            warning = Some(
                "next commit deletes this Doc for everyone; git history retains earlier versions."
                    .to_string(),
            );
        }
    } else {
        let mut removed = vec![norm.clone()];
        if let Some(dir) = ticket_dir_for_rel(&norm) {
            removed.push(dir);
        }
        project_docs::sync_exclude_removing(&root, &removed)
            .await
            .map_err(git_error)?;
        ignore_hits = project_docs::check_ignored_paths(&root, std::slice::from_ref(&norm))
            .await
            .map_err(git_error)?;
        if ignore_hits.is_empty() {
            project_docs::stage_path(&root, &norm)
                .await
                .map_err(git_error)?;
        }
    }

    let mut dto = load_doc(&root, &norm)?;
    dto.ignore_hits = ignore_hits;
    dto.warning = warning;
    Ok(Json(dto))
}

#[utoipa::path(
    get,
    path = "/api/projects/{id}/docs/ignore-fix",
    params(
        ("id" = String, Path, description = "Project id"),
        DocPathQuery
    ),
    responses(
        (status = 200, description = "Ignore rule and blast-radius preview", body = IgnoreFixPreview),
        (status = 400, description = "Doc is not ignored or ignore file is outside Project root"),
        (status = 404, description = "Project not found")
    )
)]
pub async fn preview_ignore_fix_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<DocPathQuery>,
) -> Result<Json<IgnoreFixPreview>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let preview = project_docs::preview_ignore_fix(&root, &query.path)
        .await
        .map_err(git_error)?;
    Ok(Json(preview))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/docs/ignore-fix",
    params(("id" = String, Path, description = "Project id")),
    request_body = ApplyIgnoreFixRequest,
    responses(
        (status = 200, description = "Ignore file updated and re-checked", body = IgnoreFixResult),
        (status = 400, description = "Doc is not ignored or ignore source is outside Project root"),
        (status = 404, description = "Project not found"),
        (status = 409, description = "Ignore rule or ignore file version changed")
    )
)]
pub async fn apply_ignore_fix_handler(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<ApplyIgnoreFixRequest>,
) -> Result<Json<IgnoreFixResult>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let result = project_docs::apply_ignore_fix(
        &root,
        &payload.path,
        &payload.source,
        payload.line,
        payload.base_version.as_deref(),
        &payload.edit,
    )
    .await
    .map_err(git_error)?;
    Ok(Json(result))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/docs/attachments",
    params(("id" = String, Path, description = "Project id")),
    request_body = AttachDocRequest,
    responses(
        (status = 200, description = "Image saved under ticket attachments", body = AttachedDocDto),
        (status = 400, description = "Invalid path, attachment name, base64, or size over 10 MiB"),
        (status = 404, description = "Project or ticket Doc not found")
    )
)]
pub async fn attach_doc_image(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(payload): Json<AttachDocRequest>,
) -> Result<Json<AttachedDocDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let (norm, issue_file) = confine_path(&root, &payload.path).map_err(path_error)?;
    if ticket_dir_for_rel(&norm).is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Attachments are only supported for Issue docs: {norm}"),
        ));
    }
    if !issue_file.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Doc {norm} not found")));
    }
    let directory = issue_file
        .parent()
        .ok_or_else(|| internal_error("Issue has no parent directory".to_string()))?;

    let stored_name =
        safe_name(&payload.name).map_err(|message| (StatusCode::BAD_REQUEST, message))?;
    let max_encoded = MAX_ATTACHMENT_BYTES.div_ceil(3) * 4;
    if payload.image_base64.len() > max_encoded {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Attachment image exceeds {MAX_ATTACHMENT_BYTES} bytes"),
        ));
    }
    let baked = attachments::decode(&payload.image_base64)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
    if baked.len() > MAX_ATTACHMENT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Attachment image exceeds {MAX_ATTACHMENT_BYTES} bytes"),
        ));
    }
    let original = match &payload.original_base64 {
        Some(encoded) => {
            let original_name = payload.original_name.as_deref().ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    "originalName is required with originalBase64".to_string(),
                )
            })?;
            let extension = original_extension(original_name)
                .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
            if encoded.len() > max_encoded {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("Original image exceeds {MAX_ATTACHMENT_BYTES} bytes"),
                ));
            }
            let bytes = attachments::decode(encoded)
                .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
            if bytes.len() > MAX_ATTACHMENT_BYTES {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("Original image exceeds {MAX_ATTACHMENT_BYTES} bytes"),
                ));
            }
            Some((extension, bytes))
        }
        None => None,
    };

    let attachments_directory = directory.join("attachments");
    fs::create_dir_all(&attachments_directory).map_err(io_error)?;
    let baked_path = attachments::write_unique(&attachments_directory, &stored_name, &baked)
        .map_err(io_error)?;
    if let Some((extension, bytes)) = original {
        let stem = baked_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| internal_error("Stored attachment has no file name".to_string()))?;
        let originals = attachments_directory.join("originals");
        fs::create_dir_all(&originals).map_err(io_error)?;
        fs::write(originals.join(format!("{stem}.{extension}")), bytes).map_err(io_error)?;
    }
    let stored = baked_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| internal_error("Stored attachment has no file name".to_string()))?;
    Ok(Json(AttachedDocDto {
        path: format!("attachments/{stored}"),
    }))
}

struct ScannedDoc {
    path: String,
    title: String,
    kind: DocKind,
    status: String,
    resolution: Option<String>,
    spec: Option<String>,
    local: bool,
    tracking_managed: bool,
}

fn scan_docs(root: &Path) -> io::Result<Vec<ScannedDoc>> {
    let Ok(canon_root) = fs::canonicalize(root) else {
        return Ok(Vec::new());
    };
    let mut found: BTreeMap<String, ScannedDoc> = BTreeMap::new();

    let managed_root = root.join(DOCS_ROOT);
    if managed_root.is_dir() {
        walk_markdown(root, &canon_root, &managed_root, &mut found, true)?;
    }

    for name in ["README.md", "GLOSSARY.md", "CLAUDE.md", "AGENTS.md"] {
        let candidate = root.join(name);
        if is_safe_markdown_file(&canon_root, &candidate) {
            if let Some(entry) = read_scanned_doc(name, &candidate) {
                found.insert(entry.path.clone(), entry);
            }
        }
    }

    let repo_docs_dir = root.join("docs");
    if repo_docs_dir.is_dir() {
        walk_markdown(root, &canon_root, &repo_docs_dir, &mut found, false)?;
    }

    let mut items: Vec<ScannedDoc> = found.into_values().collect();
    items.sort_by_key(sort_key);
    Ok(items)
}

fn walk_markdown(
    root: &Path,
    canon_root: &Path,
    start: &Path,
    out: &mut BTreeMap<String, ScannedDoc>,
    managed: bool,
) -> io::Result<()> {
    let mut stack = vec![start.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(canon_dir) = fs::canonicalize(&dir) else {
            continue;
        };
        if !canon_dir.starts_with(canon_root) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name();
            if ft.is_dir() {
                if managed && name == "attachments" {
                    continue;
                }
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
            let allowed = if managed {
                is_tracking_managed(&rel)
            } else {
                is_repo_doc(&rel)
            };
            if !allowed {
                continue;
            }
            if let Some(doc) = read_scanned_doc(&rel, &path) {
                out.insert(doc.path.clone(), doc);
            }
        }
    }
    Ok(())
}

fn is_safe_markdown_file(canon_root: &Path, path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return false;
    }
    fs::canonicalize(path).is_ok_and(|canon| canon.starts_with(canon_root))
}

fn read_scanned_doc(rel: &str, path: &Path) -> Option<ScannedDoc> {
    let text = fs::read_to_string(path).ok()?;
    let (fm, body) = Frontmatter::parse(&text);
    let (status, resolution) = fm.normalized_status();
    let tracking_managed = is_tracking_managed(rel);
    let local = tracking_managed && fm.is_local();
    let kind = classify_kind(rel, &fm);
    let title = extract_title(&fm, body, rel);
    Some(ScannedDoc {
        path: rel.to_string(),
        title,
        kind,
        status: status.as_str().to_string(),
        resolution: resolution.map(|r| r.as_str().to_string()),
        spec: spec_slug_for_rel(rel),
        local,
        tracking_managed,
    })
}

fn sort_key(doc: &ScannedDoc) -> (u8, String, std::cmp::Reverse<u64>, String) {
    let group = match (&doc.spec, doc.kind) {
        (Some(_), _) => 0,
        (None, DocKind::Issue) => 1,
        (None, DocKind::Adr) => 2,
        (None, DocKind::Guide) => 3,
        (None, _) => 4,
    };
    let num = extract_leading_number(&doc.path).unwrap_or(0);
    (
        group,
        doc.spec.clone().unwrap_or_default(),
        std::cmp::Reverse(num),
        doc.path.clone(),
    )
}

fn extract_leading_number(rel: &str) -> Option<u64> {
    let file_or_dir = if let Some(rest) = rel.strip_prefix(".wick/docs/issues/") {
        rest.split('/').next()?
    } else if let Some(rest) = rel.strip_prefix(".wick/docs/adr/") {
        rest
    } else {
        let rest = rel.strip_prefix(".wick/docs/specs/")?;
        let mut parts = rest.split('/');
        let _spec = parts.next()?;
        if parts.next()? != "issues" {
            return None;
        }
        parts.next()?
    };
    file_or_dir.split('-').next()?.parse::<u64>().ok()
}

fn classify_kind(rel: &str, fm: &Frontmatter) -> DocKind {
    if !is_tracking_managed(rel) {
        return DocKind::Repo;
    }
    if is_note_doc(fm, rel) {
        return DocKind::Note;
    }
    if let Some(doc_type) = fm.doc_type() {
        match doc_type.as_str() {
            "decisions" => return DocKind::Decisions,
            "design" => return DocKind::Design,
            "issue" => return DocKind::Issue,
            "adr" => return DocKind::Adr,
            "guide" => return DocKind::Guide,
            "note" => return DocKind::Note,
            _ => {}
        }
    }
    if rel.ends_with("/decisions.md") {
        DocKind::Decisions
    } else if rel.ends_with("/design.md") {
        DocKind::Design
    } else if rel.starts_with(".wick/docs/adr/") {
        DocKind::Adr
    } else if rel.starts_with(".wick/docs/guides/") {
        DocKind::Guide
    } else {
        DocKind::Issue
    }
}

fn spec_slug_for_rel(rel: &str) -> Option<String> {
    let rest = rel.strip_prefix(".wick/docs/specs/")?;
    let slug = rest.split('/').next()?;
    if slug.is_empty() {
        None
    } else {
        Some(slug.to_string())
    }
}

fn extract_title(fm: &Frontmatter, body: &str, rel: &str) -> String {
    if let Some(title) = fm.title() {
        return title;
    }
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            let heading = heading.trim();
            if !heading.is_empty() {
                return heading.to_string();
            }
        }
    }
    if let Some(parent) = rel.strip_suffix("/issue.md") {
        if let Some(folder) = parent.rsplit('/').next() {
            return folder.to_string();
        }
    }
    Path::new(rel)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel)
        .to_string()
}

fn build_doc_markdown(
    template: DocTemplate,
    title: &str,
    custom_body: Option<&str>,
    local: bool,
) -> String {
    if let Some(body) = custom_body {
        if template == DocTemplate::Issue {
            let mut text = format!("---\ntitle: {title}\nstatus: open\n");
            if local {
                text.push_str("local: true\n");
            }
            text.push_str("---\n\n");
            text.push_str(body);
            return text;
        }
    }
    let mut rendered = render_template(template, title, local);
    if let Some(body) = custom_body.filter(|b| !b.is_empty()) {
        if !rendered.ends_with('\n') {
            rendered.push('\n');
        }
        rendered.push('\n');
        rendered.push_str(body);
    }
    rendered
}

fn allocate_and_write_doc(
    root: &Path,
    template: DocTemplate,
    title: &str,
    slug_opt: Option<&str>,
    spec: Option<&str>,
    text: &str,
) -> Result<String, (StatusCode, String)> {
    match template {
        DocTemplate::Decisions | DocTemplate::Design => {
            let Some(spec) = spec else {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("spec is required for {} template", template_name(template)),
                ));
            };
            let filename = if template == DocTemplate::Decisions {
                "decisions.md"
            } else {
                "design.md"
            };
            let rel = format!("{DOCS_ROOT}/specs/{spec}/{filename}");
            write_new_file(root, &rel, text)?;
            Ok(rel)
        }
        DocTemplate::Issue => {
            let slug = slugify_or(slug_opt, title, "issue")?;
            let (parent_rel, width) = match spec {
                Some(spec) => (format!("{DOCS_ROOT}/specs/{spec}/issues"), 2usize),
                None => (format!("{DOCS_ROOT}/issues"), 3usize),
            };
            let (_, parent_dir) = confine_path(root, &parent_rel).map_err(path_error)?;
            fs::create_dir_all(&parent_dir).map_err(io_error)?;
            let mut number = next_prefixed_number(&parent_dir, width, true);
            for _ in 0..32 {
                let folder = format!("{number:0width$}-{slug}");
                let dir = parent_dir.join(&folder);
                match fs::create_dir(&dir) {
                    Ok(()) => {
                        let rel = format!("{parent_rel}/{folder}/issue.md");
                        if let Err(err) = fs::write(dir.join("issue.md"), text) {
                            let _ = fs::remove_dir_all(&dir);
                            return Err(io_error(err));
                        }
                        return Ok(rel);
                    }
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => number += 1,
                    Err(err) => return Err(io_error(err)),
                }
            }
            Err(internal_error(
                "Could not allocate an Issue number".to_string(),
            ))
        }
        DocTemplate::Adr => {
            let slug = slugify_or(slug_opt, title, "adr")?;
            let parent_rel = format!("{DOCS_ROOT}/adr");
            let (_, parent_dir) = confine_path(root, &parent_rel).map_err(path_error)?;
            fs::create_dir_all(&parent_dir).map_err(io_error)?;
            let mut number = next_prefixed_number(&parent_dir, 4, false);
            for _ in 0..32 {
                let filename = format!("{number:04}-{slug}.md");
                let path = parent_dir.join(&filename);
                match OpenOptions::new().write(true).create_new(true).open(&path) {
                    Ok(mut file) => {
                        file.write_all(text.as_bytes()).map_err(io_error)?;
                        return Ok(format!("{parent_rel}/{filename}"));
                    }
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => number += 1,
                    Err(err) => return Err(io_error(err)),
                }
            }
            Err(internal_error(
                "Could not allocate an ADR number".to_string(),
            ))
        }
        DocTemplate::Guide => {
            let slug = slugify_or(slug_opt, title, "guide")?;
            let rel = format!("{DOCS_ROOT}/guides/{slug}.md");
            write_new_file(root, &rel, text)?;
            Ok(rel)
        }
    }
}

fn write_new_file(root: &Path, rel: &str, text: &str) -> Result<(), (StatusCode, String)> {
    let (_, abs) = confine_path(root, rel).map_err(path_error)?;
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(&abs) {
        Ok(mut file) => file.write_all(text.as_bytes()).map_err(io_error),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            Err((StatusCode::CONFLICT, format!("Doc already exists: {rel}")))
        }
        Err(err) => Err(io_error(err)),
    }
}

fn template_name(template: DocTemplate) -> &'static str {
    match template {
        DocTemplate::Decisions => "decisions",
        DocTemplate::Design => "design",
        DocTemplate::Issue => "issue",
        DocTemplate::Adr => "adr",
        DocTemplate::Guide => "guide",
    }
}

fn slugify_or(
    explicit: Option<&str>,
    title: &str,
    fallback: &str,
) -> Result<String, (StatusCode, String)> {
    if let Some(raw) = explicit {
        let trimmed = raw.trim();
        if !is_valid_spec_slug(trimmed) {
            return Err((StatusCode::BAD_REQUEST, format!("Invalid slug: {raw}")));
        }
        return Ok(trimmed.to_string());
    }
    Ok(slugify(title, fallback))
}

fn next_prefixed_number(parent: &Path, min_digits: usize, want_dir: bool) -> u64 {
    let Ok(entries) = fs::read_dir(parent) else {
        return 1;
    };
    let mut max_num = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let matches_kind = if want_dir {
            path.is_dir()
        } else {
            path.is_file()
        };
        if !matches_kind {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some((prefix, _)) = name.split_once('-') else {
            continue;
        };
        if prefix.len() >= min_digits && prefix.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(num) = prefix.parse::<u64>() {
                max_num = max_num.max(num);
            }
        }
    }
    max_num + 1
}

fn parse_loose_issue_folder(norm: &str) -> Option<&str> {
    let rest = norm.strip_prefix(".wick/docs/issues/")?;
    let folder = rest.strip_suffix("/issue.md")?;
    if folder.is_empty() || folder.contains('/') {
        return None;
    }
    Some(folder)
}

fn validate_doc_path(root: &Path, raw: &str) -> Result<(String, PathBuf), (StatusCode, String)> {
    let (norm, abs) = confine_path(root, raw).map_err(path_error)?;
    if !norm.ends_with(".md") || (!is_tracking_managed(&norm) && !is_repo_doc(&norm)) {
        return Err((StatusCode::BAD_REQUEST, format!("Invalid Doc path: {norm}")));
    }
    Ok((norm, abs))
}

fn load_doc(root: &Path, rel: &str) -> Result<DocDto, (StatusCode, String)> {
    let (norm, abs) = validate_doc_path(root, rel)?;
    if !abs.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Doc {norm} not found")));
    }
    let metadata = fs::metadata(&abs).map_err(io_error)?;
    let text = fs::read_to_string(&abs).map_err(io_error)?;
    let (fm, body) = Frontmatter::parse(&text);
    let (status, resolution) = fm.normalized_status();
    let tracking_managed = is_tracking_managed(&norm);
    Ok(DocDto {
        path: norm.clone(),
        title: extract_title(&fm, body, &norm),
        kind: classify_kind(&norm, &fm),
        status: status.as_str().to_string(),
        resolution: resolution.map(|r| r.as_str().to_string()),
        spec: spec_slug_for_rel(&norm),
        local: tracking_managed && fm.is_local(),
        tracking_managed,
        text,
        version: project_docs::file_version(&metadata),
        ignore_hits: Vec::new(),
        warning: None,
    })
}

async fn project_root(state: &AppState, id: &str) -> Result<PathBuf, (StatusCode, String)> {
    let project = state
        .projects
        .get(id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Project {id} not found")))?;
    Ok(project.root.clone())
}

fn normalize_title(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

fn slugify(title: &str, fallback: &str) -> String {
    let mut slug = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    slug = slug.trim_matches('-').to_string();
    if slug.len() > 40 {
        slug.truncate(40);
        slug = slug.trim_end_matches('-').to_string();
    }
    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

fn safe_name(raw: &str) -> Result<String, String> {
    let lower = raw.to_ascii_lowercase();
    let allowed = [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|extension| lower.ends_with(extension));
    if raw.is_empty()
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains("..")
        || raw.chars().any(|character| character.is_control())
        || !allowed
    {
        return Err("Invalid attachment name".to_string());
    }
    let mapped = raw
        .chars()
        .map(|character| {
            let lowered = character.to_ascii_lowercase();
            if lowered.is_ascii_lowercase()
                || lowered.is_ascii_digit()
                || matches!(lowered, '.' | '_' | '-')
            {
                lowered
            } else {
                '-'
            }
        })
        .collect::<String>();
    if mapped.starts_with('.') || mapped.starts_with('-') {
        return Err("Invalid attachment name".to_string());
    }
    Ok(mapped)
}

fn original_extension(name: &str) -> Result<String, String> {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return Err("originalName must include an extension".to_string());
    };
    let extension = extension.to_ascii_lowercase();
    if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return Err("originalName has an invalid extension".to_string());
    }
    Ok(extension)
}

fn path_error(err: PathError) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, err.to_string())
}

fn git_error(err: DocGitError) -> (StatusCode, String) {
    match err {
        DocGitError::Path(e) => path_error(e),
        DocGitError::NotIgnored(_) | DocGitError::IgnoreSourceOutsideRoot(_) => {
            (StatusCode::BAD_REQUEST, err.to_string())
        }
        DocGitError::StaleIgnoreRule { .. } | DocGitError::VersionConflict => {
            (StatusCode::CONFLICT, err.to_string())
        }
        DocGitError::Git(_) | DocGitError::Io(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
        }
    }
}

fn io_error(error: io::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn internal_error(message: String) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, message)
}
