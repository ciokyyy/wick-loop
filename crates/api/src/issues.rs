use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use utoipa::ToSchema;

use crate::attachments;
use crate::state::AppState;

pub const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
const ISSUES_DIRECTORY: &str = ".wick/issues";

#[derive(Serialize, Deserialize, ToSchema)]
pub struct IssueSummaryDto {
    pub id: String,
    pub title: String,
    pub status: String,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct IssueDto {
    pub id: String,
    pub title: String,
    pub status: String,
    pub text: String,
    pub version: String,
    pub path: String,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateIssueRequest {
    pub title: String,
    pub body: String,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateIssueRequest {
    pub text: String,
    #[serde(rename = "baseVersion")]
    pub base_version: String,
    pub force: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
pub struct AttachRequest {
    pub name: String,
    #[serde(rename = "imageBase64")]
    pub image_base64: String,
    #[serde(rename = "originalName")]
    pub original_name: Option<String>,
    #[serde(rename = "originalBase64")]
    pub original_base64: Option<String>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct AttachedDto {
    pub path: String,
}

#[utoipa::path(
    get,
    path = "/api/projects/{id}/issues",
    params(("id" = String, Path, description = "Project id")),
    responses(
        (status = 200, description = "Project Issues, newest first", body = Vec<IssueSummaryDto>),
        (status = 404, description = "Project not found")
    )
)]
pub async fn list_issues(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Vec<IssueSummaryDto>>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let directory = root.join(ISSUES_DIRECTORY);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Json(Vec::new())),
        Err(error) => return Err(io_error(error)),
    };
    let mut issues = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error)?;
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(id) = name.to_str() else {
            continue;
        };
        if !valid_issue_id(id) {
            continue;
        }
        let Some(number) = id_number(id) else {
            continue;
        };
        let Some(text) = read_summary(&entry.path().join("issue.md")) else {
            continue;
        };
        let (title, status) = parse_front(&text);
        issues.push((
            number,
            IssueSummaryDto {
                id: id.to_string(),
                title: title.unwrap_or_else(|| id.to_string()),
                status,
            },
        ));
    }
    issues.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.id.cmp(&left.1.id))
    });
    Ok(Json(issues.into_iter().map(|(_, issue)| issue).collect()))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/issues",
    params(("id" = String, Path, description = "Project id")),
    request_body = CreateIssueRequest,
    responses(
        (status = 201, description = "Issue created", body = IssueDto),
        (status = 400, description = "Empty or invalid title"),
        (status = 404, description = "Project not found")
    )
)]
pub async fn create_issue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<CreateIssueRequest>,
) -> Result<(StatusCode, Json<IssueDto>), (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let title = normalize_title(&payload.title);
    if title.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Issue title is required".to_string(),
        ));
    }
    let slug = slugify(&title);
    let text = format!("---\ntitle: {title}\nstatus: open\n---\n\n{}", payload.body);
    if text.len() > MAX_TEXT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Issue text exceeds {MAX_TEXT_BYTES} bytes"),
        ));
    }
    let issues_root = root.join(ISSUES_DIRECTORY);
    fs::create_dir_all(&issues_root).map_err(io_error)?;
    let mut number = next_number(&root);
    let mut created = None;
    for _ in 0..5 {
        let issue_id = format!("{number:03}-{slug}");
        let directory = issues_root.join(&issue_id);
        match fs::create_dir(&directory) {
            Ok(()) => {
                created = Some((issue_id, directory));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(io_error(error)),
        }
    }
    let Some((issue_id, directory)) = created else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not allocate an Issue number".to_string(),
        ));
    };
    if let Err(error) = attachments::ignore(&root, "issues/") {
        let _ = fs::remove_dir_all(&directory);
        return Err(io_error(error));
    }
    if let Err(error) = fs::write(directory.join("issue.md"), &text) {
        let _ = fs::remove_dir_all(&directory);
        return Err(io_error(error));
    }
    let issue = match load_issue(&root, &issue_id) {
        Ok(issue) => issue,
        Err(error) => {
            let _ = fs::remove_dir_all(&directory);
            return Err(error);
        }
    };
    Ok((StatusCode::CREATED, Json(issue)))
}

#[utoipa::path(
    get,
    path = "/api/projects/{id}/issues/{issue}",
    params(
        ("id" = String, Path, description = "Project id"),
        ("issue" = String, Path, description = "Issue id")
    ),
    responses(
        (status = 200, description = "Issue with its full text and version", body = IssueDto),
        (status = 400, description = "Malformed issue id"),
        (status = 404, description = "Project or Issue not found")
    )
)]
pub async fn get_issue(
    State(state): State<AppState>,
    Path((id, issue)): Path<(String, String)>,
) -> Result<Json<IssueDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    Ok(Json(load_issue(&root, &issue)?))
}

#[utoipa::path(
    put,
    path = "/api/projects/{id}/issues/{issue}",
    params(
        ("id" = String, Path, description = "Project id"),
        ("issue" = String, Path, description = "Issue id")
    ),
    request_body = UpdateIssueRequest,
    responses(
        (status = 200, description = "Issue saved", body = IssueDto),
        (status = 400, description = "Malformed issue id or text over 256 KiB"),
        (status = 404, description = "Project or Issue not found"),
        (status = 409, description = "Issue changed on disk")
    )
)]
pub async fn put_issue(
    State(state): State<AppState>,
    Path((id, issue)): Path<(String, String)>,
    Json(payload): Json<UpdateIssueRequest>,
) -> Result<Json<IssueDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let directory = issue_dir(&root, &issue)?;
    let issue_path = directory.join("issue.md");
    if !issue_path.is_file() {
        return Err((StatusCode::NOT_FOUND, format!("Issue {issue} not found")));
    }
    if payload.text.len() > MAX_TEXT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Issue text exceeds {MAX_TEXT_BYTES} bytes"),
        ));
    }
    let metadata = fs::metadata(&issue_path).map_err(io_error)?;
    let current_version = version(&metadata);
    if payload.base_version != current_version && payload.force != Some(true) {
        return Err((
            StatusCode::CONFLICT,
            "Issue changed since it was loaded".to_string(),
        ));
    }
    write_atomic(&issue_path, &payload.text).map_err(io_error)?;
    Ok(Json(load_issue(&root, &issue)?))
}

#[utoipa::path(
    post,
    path = "/api/projects/{id}/issues/{issue}/attachments",
    params(
        ("id" = String, Path, description = "Project id"),
        ("issue" = String, Path, description = "Issue id")
    ),
    request_body = AttachRequest,
    responses(
        (status = 200, description = "Image saved under the Issue folder", body = AttachedDto),
        (status = 400, description = "Invalid name, base64 or image over 10 MiB"),
        (status = 404, description = "Project or Issue not found")
    )
)]
pub async fn attach_issue_image(
    State(state): State<AppState>,
    Path((id, issue)): Path<(String, String)>,
    Json(payload): Json<AttachRequest>,
) -> Result<Json<AttachedDto>, (StatusCode, String)> {
    let root = project_root(&state, &id).await?;
    let directory = issue_dir(&root, &issue)?;
    if !directory.is_dir() {
        return Err((StatusCode::NOT_FOUND, format!("Issue {issue} not found")));
    }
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
            .ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Stored attachment has no file name".to_string(),
                )
            })?;
        let originals = attachments_directory.join("originals");
        fs::create_dir_all(&originals).map_err(io_error)?;
        fs::write(originals.join(format!("{stem}.{extension}")), bytes).map_err(io_error)?;
    }
    let stored = baked_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Stored attachment has no file name".to_string(),
            )
        })?;
    Ok(Json(AttachedDto {
        path: format!("attachments/{stored}"),
    }))
}

async fn project_root(state: &AppState, id: &str) -> Result<PathBuf, (StatusCode, String)> {
    let project = state
        .projects
        .get(id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Project {id} not found")))?;
    Ok(project.root.clone())
}

fn io_error(error: io::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn issue_dir(root: &std::path::Path, id: &str) -> Result<PathBuf, (StatusCode, String)> {
    if !valid_issue_id(id) {
        return Err((StatusCode::BAD_REQUEST, format!("Invalid Issue id: {id}")));
    }
    Ok(root.join(ISSUES_DIRECTORY).join(id))
}

fn valid_issue_id(id: &str) -> bool {
    let Some((number, slug)) = id.split_once('-') else {
        return false;
    };
    number.len() >= 3
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && !slug.is_empty()
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn id_number(id: &str) -> Option<u64> {
    id.split_once('-')?.0.parse().ok()
}

fn next_number(root: &std::path::Path) -> u64 {
    let Ok(entries) = fs::read_dir(root.join(ISSUES_DIRECTORY)) else {
        return 1;
    };
    let mut maximum = 0;
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if valid_issue_id(name) {
            if let Some(number) = id_number(name) {
                maximum = maximum.max(number);
            }
        }
    }
    maximum + 1
}

fn normalize_title(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ").trim().to_string()
}

fn slugify(title: &str) -> String {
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
        "issue".to_string()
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

fn parse_front(text: &str) -> (Option<String>, String) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, "open".to_string());
    }
    let mut title = None;
    let mut status = "open".to_string();
    let mut closed = false;
    for line in lines {
        let line = line.trim();
        if line == "---" {
            closed = true;
            break;
        }
        if let Some(value) = line.strip_prefix("title:") {
            let value = value.trim();
            if !value.is_empty() {
                title = Some(value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("status:") {
            status = match value.trim() {
                "waiting-approval" => "waiting-approval".to_string(),
                "accepted" => "accepted".to_string(),
                "fixed" => "fixed".to_string(),
                _ => "open".to_string(),
            };
        }
    }
    if !closed {
        return (None, "open".to_string());
    }
    (title, status)
}

fn read_summary(path: &std::path::Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(4096).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn version(metadata: &fs::Metadata) -> String {
    let nanos = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{nanos}-{}", metadata.len())
}

fn load_issue(root: &std::path::Path, id: &str) -> Result<IssueDto, (StatusCode, String)> {
    let directory = issue_dir(root, id)?;
    let issue_path = directory.join("issue.md");
    let text = match fs::read_to_string(&issue_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err((StatusCode::NOT_FOUND, format!("Issue {id} not found")));
        }
        Err(error) => return Err(io_error(error)),
    };
    let metadata = fs::metadata(&issue_path).map_err(io_error)?;
    let (title, status) = parse_front(&text);
    Ok(IssueDto {
        id: id.to_string(),
        title: title.unwrap_or_else(|| id.to_string()),
        status,
        text,
        version: version(&metadata),
        path: format!("{ISSUES_DIRECTORY}/{id}/issue.md"),
    })
}

fn write_atomic(path: &std::path::Path, text: &str) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Issue path has no parent"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temporary = directory.join(format!(".issue.md.{}.{stamp}.tmp", std::process::id()));
    fs::write(&temporary, text)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}
