use crate::routes::{ProjectDto, UpdateProjectRequest};
use crate::state::AppState;
use axum::http::StatusCode;
use axum::Json;
use store::ProjectKind;

fn project_override(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub async fn list(state: &AppState) -> Json<Vec<ProjectDto>> {
    let list = state.projects.list_projects().await;
    let dtos = list
        .into_iter()
        .map(|p| {
            if p.enabled_tools()
                .any(|name| name == tools::figcraft::SERVER)
            {
                let _ = tools::figcraft::ensure_design_file(&p.root);
            }
            ProjectDto::from(p)
        })
        .collect();
    Json(dtos)
}

pub async fn update(
    state: &AppState,
    id: &str,
    payload: UpdateProjectRequest,
) -> Result<Json<ProjectDto>, (StatusCode, String)> {
    let UpdateProjectRequest {
        name,
        root,
        tools,
        default_model,
        default_reasoning_effort,
    } = payload;
    let tools = tools.map(|tools| tools.into_iter().map(store::ProjectTool::from).collect());
    let default_model = default_model.map(project_override);
    let default_reasoning_effort = default_reasoning_effort.map(project_override);
    let previous = state.projects.get(id).await;
    let root = match root {
        Some(root) => {
            let path = crate::project_clone::expand_home(&root);
            if previous
                .as_ref()
                .is_some_and(|project| project.root != path)
                && !path.is_dir()
            {
                return Err((StatusCode::BAD_REQUEST, "Folder not found".into()));
            }
            Some(path)
        }
        None => None,
    };
    let updated = state
        .projects
        .update(
            id,
            name,
            root,
            tools,
            default_model,
            default_reasoning_effort,
        )
        .await
        .map_err(|error| match error {
            store::projects::ProjectStoreError::Invalid(message) => {
                (StatusCode::BAD_REQUEST, message)
            }
            other => (StatusCode::NOT_FOUND, other.to_string()),
        })?;
    if let Some(previous) = previous.filter(|project| project.root != updated.root) {
        state.designs.remove(&previous.root).await;
    }
    Ok(Json(ProjectDto::from(updated)))
}

pub async fn delete(state: &AppState, id: &str) -> Result<Json<ProjectDto>, (StatusCode, String)> {
    if state
        .projects
        .get(id)
        .await
        .is_some_and(|project| project.kind == ProjectKind::App)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "An App is removed by removing its plugin".into(),
        ));
    }
    if crate::plugins::project_turn_active(&state.sessions, &state.steers, id).await {
        return Err((
            StatusCode::CONFLICT,
            "Stop its running Sessions first".into(),
        ));
    }
    let deleted = state
        .projects
        .delete(id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    state.designs.remove(&deleted.root).await;
    Ok(Json(ProjectDto::from(deleted)))
}

#[cfg(test)]
mod tests {
    use super::{delete, list, update};
    use crate::routes::UpdateProjectRequest;
    use crate::state::AppState;
    use axum::http::StatusCode;
    use std::path::Path;
    use std::sync::Arc;
    use store::{
        DataRoot, Project, ProjectTool, ProjectToolKind, ProjectsStore, SessionMeta, SessionsStore,
    };
    use tempfile::tempdir;
    use wick_core::events::EventBus;

    async fn state(dir: &Path) -> AppState {
        let root = DataRoot::new(dir);
        let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
        let sessions = SessionsStore::load(root.clone()).await.unwrap();
        AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
    }

    fn request(root: Option<&Path>) -> UpdateProjectRequest {
        UpdateProjectRequest {
            name: None,
            root: root.map(|root| root.display().to_string()),
            tools: None,
            default_model: None,
            default_reasoning_effort: None,
        }
    }

    #[tokio::test]
    async fn update_evicts_the_design_cache_of_the_previous_root() {
        let dir = tempdir().unwrap();
        let state = state(dir.path()).await;
        let previous = tempdir().unwrap();
        let next = tempdir().unwrap();
        state
            .projects
            .insert(Project {
                id: "p1".into(),
                name: "P".into(),
                root: previous.path().to_path_buf(),
                ..Project::default()
            })
            .await
            .unwrap();
        state.designs.cache_for_test(previous.path()).await;
        assert!(state.designs.is_cached_for_test(previous.path()).await);

        let updated = update(&state, "p1", request(Some(next.path())))
            .await
            .unwrap();
        assert_eq!(updated.0.root, next.path().display().to_string());
        assert!(!state.designs.is_cached_for_test(previous.path()).await);

        match update(&state, "missing", request(None)).await {
            Err(error) => assert_eq!(error.0, StatusCode::NOT_FOUND),
            Ok(_) => panic!("expected not found"),
        }
    }

    #[tokio::test]
    async fn delete_refuses_an_active_turn_then_evicts_the_design_cache() {
        let dir = tempdir().unwrap();
        let state = state(dir.path()).await;
        let root = tempdir().unwrap();
        state
            .projects
            .insert(Project {
                id: "p1".into(),
                name: "P".into(),
                root: root.path().to_path_buf(),
                ..Project::default()
            })
            .await
            .unwrap();
        state
            .sessions
            .insert(SessionMeta {
                id: "s1".into(),
                project_id: "p1".into(),
                ..SessionMeta::default()
            })
            .await
            .unwrap();
        state.designs.cache_for_test(root.path()).await;
        state.steers.queue("s1").set_turn_active(true).await;

        let refused = match delete(&state, "p1").await {
            Err(error) => error,
            Ok(_) => panic!("expected conflict"),
        };
        assert_eq!(refused.0, StatusCode::CONFLICT);
        assert!(state.projects.get("p1").await.is_some());
        assert!(state.designs.is_cached_for_test(root.path()).await);

        state.steers.queue("s1").set_turn_active(false).await;
        let deleted = delete(&state, "p1").await.unwrap();
        assert_eq!(deleted.0.id, "p1");
        assert!(state.projects.get("p1").await.is_none());
        assert!(!state.designs.is_cached_for_test(root.path()).await);
    }

    #[tokio::test]
    async fn list_initializes_figcraft_design_files_for_enabled_projects() {
        let dir = tempdir().unwrap();
        let state = state(dir.path()).await;
        let root = tempdir().unwrap();
        state
            .projects
            .insert(Project {
                id: "p1".into(),
                name: "P".into(),
                root: root.path().to_path_buf(),
                tools: vec![ProjectTool {
                    name: tools::figcraft::SERVER.into(),
                    url: String::new(),
                    enabled: true,
                    kind: ProjectToolKind::Mcp,
                }],
                ..Project::default()
            })
            .await
            .unwrap();

        let listed = list(&state).await;
        assert_eq!(listed.0.len(), 1);
        assert!(tools::figcraft::design_path(root.path()).exists());
    }
}
