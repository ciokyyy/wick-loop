use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
pub use wick_core::tool_policy::{
    valid_tool_name, ProjectTool, ProjectToolKind, ToolPolicy, MAX_TOOLS,
};
use wick_core::toolset;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    #[default]
    Project,
    App,
}

impl ProjectKind {
    fn is_project(&self) -> bool {
        *self == Self::Project
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(alias = "path")]
    pub root: PathBuf,
    #[serde(default)]
    pub tools: Vec<ProjectTool>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "ProjectKind::is_project")]
    pub kind: ProjectKind,
    #[serde(
        default,
        rename = "appPluginId",
        skip_serializing_if = "Option::is_none"
    )]
    pub app_plugin_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

impl Project {
    /// The Project's MCP server names whose `enabled` flag is on, in file order.
    pub fn enabled_tools(&self) -> impl Iterator<Item = &str> + '_ {
        self.tools
            .iter()
            .filter(|tool| tool.kind == ProjectToolKind::Mcp && tool.enabled)
            .map(|tool| tool.name.as_str())
    }

    pub fn policy(&self) -> ToolPolicy {
        ToolPolicy::new(&self.tools)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectStoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Project not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone)]
pub struct ProjectsStore {
    path: PathBuf,
    projects: Arc<RwLock<HashMap<String, Project>>>,
}

impl ProjectsStore {
    pub async fn load(path: impl Into<PathBuf>) -> Result<Self, ProjectStoreError> {
        let path = path.into();
        let mut map = HashMap::new();
        if path.exists() {
            let content = tokio::fs::read_to_string(&path).await?;
            if !content.trim().is_empty() {
                let list: Vec<Project> = serde_json::from_str(&content)?;
                for p in list {
                    map.insert(p.id.clone(), p);
                }
            }
        }

        Ok(Self {
            path,
            projects: Arc::new(RwLock::new(map)),
        })
    }

    async fn persist(&self, projects: &HashMap<String, Project>) -> Result<(), ProjectStoreError> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let list: Vec<Project> = projects.values().cloned().collect();
        let json = serde_json::to_string_pretty(&list)?;
        let tmp_path = format!("{}.tmp.{}", self.path.display(), std::process::id());
        tokio::fs::write(&tmp_path, json).await?;
        tokio::fs::rename(&tmp_path, &self.path).await?;
        Ok(())
    }

    pub async fn list_all(&self) -> Vec<Project> {
        let map = self.projects.read().await;
        map.values().cloned().collect()
    }

    pub async fn list_projects(&self) -> Vec<Project> {
        let mut projects = self.list_all().await;
        projects.retain(|p| p.kind == ProjectKind::Project);
        projects
    }

    pub async fn list_apps(&self) -> Vec<Project> {
        let mut projects = self.list_all().await;
        projects.retain(|p| p.kind == ProjectKind::App && !p.removed);
        projects
    }

    pub async fn upsert_app(
        &self,
        plugin_id: &str,
        name: &str,
        root: PathBuf,
        defaults: Vec<ProjectTool>,
    ) -> Result<Project, ProjectStoreError> {
        let id = format!("app_{plugin_id}");
        let mut map = self.projects.write().await;
        let mut project = map.get(&id).cloned().unwrap_or_else(|| Project {
            id: id.clone(),
            ..Project::default()
        });
        project.name = name.to_string();
        project.root = root;
        project.kind = ProjectKind::App;
        project.app_plugin_id = Some(plugin_id.to_string());
        project.removed = false;
        for tool in defaults {
            if !project
                .tools
                .iter()
                .any(|t| t.name == tool.name && t.kind == tool.kind)
            {
                project.tools.push(tool);
            }
        }
        validate_tools(&project.tools)?;
        map.insert(id, project.clone());
        self.persist(&map).await?;
        Ok(project)
    }

    pub async fn mark_removed(&self, id: &str) -> Result<Project, ProjectStoreError> {
        let mut map = self.projects.write().await;
        let p = map
            .get_mut(id)
            .ok_or_else(|| ProjectStoreError::NotFound(id.to_string()))?;
        p.removed = true;
        let removed = p.clone();
        self.persist(&map).await?;
        Ok(removed)
    }

    pub async fn get(&self, id: &str) -> Option<Project> {
        let map = self.projects.read().await;
        map.get(id).cloned()
    }

    pub async fn insert(&self, project: Project) -> Result<Project, ProjectStoreError> {
        validate_tools(&project.tools)?;
        let mut map = self.projects.write().await;
        map.insert(project.id.clone(), project.clone());
        self.persist(&map).await?;
        Ok(project)
    }

    pub async fn update(
        &self,
        id: &str,
        name: Option<String>,
        root: Option<PathBuf>,
        tools: Option<Vec<ProjectTool>>,
        default_model: Option<Option<String>>,
        default_reasoning_effort: Option<Option<String>>,
    ) -> Result<Project, ProjectStoreError> {
        if let Some(tools) = &tools {
            validate_tools(tools)?;
        }
        let mut map = self.projects.write().await;
        let p = map
            .get_mut(id)
            .ok_or_else(|| ProjectStoreError::NotFound(id.to_string()))?;
        if let Some(name) = name {
            p.name = name;
        }
        if let Some(root) = root {
            p.root = root;
        }
        if let Some(tools) = tools {
            p.tools = tools;
        }
        if let Some(default_model) = default_model {
            p.default_model = default_model;
        }
        if let Some(default_reasoning_effort) = default_reasoning_effort {
            p.default_reasoning_effort = default_reasoning_effort;
        }
        let updated = p.clone();
        self.persist(&map).await?;
        Ok(updated)
    }

    pub async fn set_env(
        &self,
        id: &str,
        env: BTreeMap<String, String>,
    ) -> Result<Project, ProjectStoreError> {
        let mut map = self.projects.write().await;
        let p = map
            .get_mut(id)
            .ok_or_else(|| ProjectStoreError::NotFound(id.to_string()))?;
        p.env = env;
        let updated = p.clone();
        self.persist(&map).await?;
        Ok(updated)
    }

    pub async fn delete(&self, id: &str) -> Result<Project, ProjectStoreError> {
        let mut map = self.projects.write().await;
        let removed = map
            .remove(id)
            .ok_or_else(|| ProjectStoreError::NotFound(id.to_string()))?;
        self.persist(&map).await?;
        Ok(removed)
    }
}

fn validate_tools(tools: &[ProjectTool]) -> Result<(), ProjectStoreError> {
    if tools.len() > MAX_TOOLS {
        return Err(ProjectStoreError::Invalid(format!(
            "project tools: at most {MAX_TOOLS} tools"
        )));
    }
    let mut seen = HashSet::new();
    for tool in tools {
        if !valid_tool_name(&tool.name) {
            return Err(ProjectStoreError::Invalid(format!(
                "project tools: name {:?} is invalid",
                tool.name
            )));
        }
        if !seen.insert((tool.name.as_str(), tool.kind)) {
            return Err(ProjectStoreError::Invalid(format!(
                "project tools: duplicate name {:?}",
                tool.name
            )));
        }
        if !tool.url.is_empty()
            && !(tool.url.starts_with("http://") || tool.url.starts_with("https://"))
        {
            return Err(ProjectStoreError::Invalid(
                "project tools: url must be http(s)".into(),
            ));
        }
        if tool.kind == ProjectToolKind::Builtin {
            if !toolset::get(&tool.name).is_some_and(toolset::is_toggleable) {
                return Err(ProjectStoreError::Invalid(format!(
                    "project tools: {:?} is not a built-in tool that can be switched",
                    tool.name
                )));
            }
            if !tool.url.is_empty() {
                return Err(ProjectStoreError::Invalid(
                    "project tools: a built-in tool has no url".into(),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_projects_crud() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("projects.json");
        let store = ProjectsStore::load(&file).await.unwrap();

        let p1 = Project {
            id: "proj_1".into(),
            name: "Test Project".into(),
            root: PathBuf::from("/tmp/test"),
            tools: Vec::new(),
            env: BTreeMap::new(),
            ..Project::default()
        };

        store.insert(p1.clone()).await.unwrap();
        assert_eq!(store.get("proj_1").await, Some(p1.clone()));

        store
            .update(
                "proj_1",
                Some("Updated Name".into()),
                None,
                None,
                None,
                None,
            )
            .await
            .unwrap();
        let updated = store.get("proj_1").await.unwrap();
        assert_eq!(updated.name, "Updated Name");

        let store2 = ProjectsStore::load(&file).await.unwrap();
        assert_eq!(store2.get("proj_1").await.unwrap().name, "Updated Name");

        store2.delete("proj_1").await.unwrap();
        assert!(store2.get("proj_1").await.is_none());
    }

    fn tool(name: &str, url: &str, enabled: bool) -> ProjectTool {
        ProjectTool {
            name: name.into(),
            url: url.into(),
            enabled,
            kind: ProjectToolKind::Mcp,
        }
    }

    async fn reject(store: &ProjectsStore, tools: Vec<ProjectTool>) -> String {
        match store.update("p", None, None, Some(tools), None, None).await {
            Err(ProjectStoreError::Invalid(message)) => message,
            other => panic!("expected invalid tools, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn tools_round_trip_and_an_old_file_loads_with_defaults() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("projects.json");
        std::fs::write(
            &file,
            r#"[{"id":"old","name":"Old","root":"/tmp/old"},{"id":"legacy","name":"Legacy","root":"/tmp/legacy","tools":[{"name":"solo"}]}]"#,
        )
        .unwrap();
        let store = ProjectsStore::load(&file).await.unwrap();
        assert!(store.get("old").await.unwrap().tools.is_empty());
        assert_eq!(
            store.get("legacy").await.unwrap().tools,
            vec![tool("solo", "", true)]
        );

        let flavors = vec![
            tool("photocraft", "https://box.ts.net/mcp", true),
            tool("docs", "", false),
        ];
        store
            .insert(Project {
                id: "p".into(),
                name: "P".into(),
                root: PathBuf::from("/tmp/p"),
                tools: flavors.clone(),
                env: BTreeMap::new(),
                default_model: None,
                default_reasoning_effort: None,
                ..Default::default()
            })
            .await
            .unwrap();
        store
            .update("p", None, None, Some(vec![flavors[1].clone()]), None, None)
            .await
            .unwrap();
        let reloaded = ProjectsStore::load(&file).await.unwrap();
        assert_eq!(
            reloaded.get("p").await.unwrap().tools,
            vec![tool("docs", "", false)]
        );
        assert!(reloaded.get("old").await.unwrap().tools.is_empty());
        assert_eq!(
            reloaded.get("legacy").await.unwrap().tools,
            vec![tool("solo", "", true)]
        );

        store
            .update("p", None, None, Some(vec![]), None, None)
            .await
            .unwrap();
        assert!(store.get("p").await.unwrap().tools.is_empty());
    }

    #[tokio::test]
    async fn tools_are_validated() {
        let dir = tempdir().unwrap();
        let store = ProjectsStore::load(dir.path().join("projects.json"))
            .await
            .unwrap();
        store
            .insert(Project {
                id: "p".into(),
                name: "P".into(),
                root: PathBuf::from("/tmp/p"),
                tools: Vec::new(),
                env: BTreeMap::new(),
                default_model: None,
                default_reasoning_effort: None,
                ..Default::default()
            })
            .await
            .unwrap();

        assert_eq!(
            reject(&store, vec![tool("PhotoCraft", "", true)]).await,
            "project tools: name \"PhotoCraft\" is invalid"
        );
        assert_eq!(
            reject(
                &store,
                vec![tool("photocraft", "", true), tool("photocraft", "", false)]
            )
            .await,
            "project tools: duplicate name \"photocraft\""
        );
        let many = (0..=MAX_TOOLS)
            .map(|n| tool(&format!("tool-{n}"), "", true))
            .collect();
        assert_eq!(
            reject(&store, many).await,
            "project tools: at most 128 tools"
        );
        assert_eq!(
            reject(&store, vec![tool("photos", "ftp://box/mcp", true)]).await,
            "project tools: url must be http(s)"
        );
        let builtin = |name: &str, url: &str| ProjectTool {
            kind: ProjectToolKind::Builtin,
            ..tool(name, url, false)
        };
        assert_eq!(
            reject(&store, vec![builtin("execute", "")]).await,
            "project tools: \"execute\" is not a built-in tool that can be switched"
        );
        assert_eq!(
            reject(&store, vec![builtin("bash", "https://box/mcp")]).await,
            "project tools: a built-in tool has no url"
        );
        store
            .update(
                "p",
                None,
                None,
                Some(vec![tool("bash", "", true), builtin("bash", "")]),
                None,
                None,
            )
            .await
            .unwrap();
    }

    #[test]
    fn enabled_tools_keeps_file_order_and_skips_disabled() {
        let project = Project {
            id: "proj_1".into(),
            name: "Test Project".into(),
            root: PathBuf::from("/tmp/test"),
            tools: vec![
                tool("zeta", "", true),
                tool("alpha", "", false),
                tool("mid", "", true),
            ],
            env: BTreeMap::new(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        };
        assert_eq!(
            project.enabled_tools().collect::<Vec<_>>(),
            vec!["zeta", "mid"]
        );
    }

    #[test]
    fn the_policy_reads_both_kinds_and_enabled_tools_skips_built_ins() {
        let off = |name: &str, kind| ProjectTool {
            kind,
            ..tool(name, "", false)
        };
        let project = Project {
            id: "proj_1".into(),
            name: "Test Project".into(),
            root: PathBuf::from("/tmp/test"),
            tools: vec![
                tool("zeta", "", true),
                off("alpha", ProjectToolKind::Mcp),
                off("bash", ProjectToolKind::Builtin),
            ],
            env: BTreeMap::new(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        };
        let policy = project.policy();
        assert!(!policy.is_mcp_enabled("alpha", false));
        assert!(policy.blocks_builtin("bash"));
        assert_eq!(project.enabled_tools().collect::<Vec<_>>(), vec!["zeta"]);
    }

    #[tokio::test]
    async fn default_overrides_set_inherit_and_clear() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("projects.json");
        let store = ProjectsStore::load(&file).await.unwrap();
        store
            .insert(Project {
                id: "p".into(),
                name: "P".into(),
                root: PathBuf::from("/tmp/p"),
                tools: Vec::new(),
                env: BTreeMap::new(),
                default_model: None,
                default_reasoning_effort: None,
                ..Default::default()
            })
            .await
            .unwrap();

        let set = store
            .update(
                "p",
                None,
                None,
                None,
                Some(Some("provider/model".into())),
                Some(Some("high".into())),
            )
            .await
            .unwrap();
        assert_eq!(set.default_model.as_deref(), Some("provider/model"));
        assert_eq!(set.default_reasoning_effort.as_deref(), Some("high"));

        let kept = store
            .update("p", Some("Renamed".into()), None, None, None, None)
            .await
            .unwrap();
        assert_eq!(kept.default_model.as_deref(), Some("provider/model"));
        assert_eq!(kept.default_reasoning_effort.as_deref(), Some("high"));

        let cleared = store
            .update("p", None, None, None, Some(None), Some(None))
            .await
            .unwrap();
        assert_eq!(cleared.default_model, None);
        assert_eq!(cleared.default_reasoning_effort, None);

        let reloaded = ProjectsStore::load(&file).await.unwrap();
        assert_eq!(reloaded.get("p").await.unwrap().default_model, None);
    }

    #[tokio::test]
    async fn apps_stay_out_of_the_project_list_and_keep_their_state_across_reinstall() {
        let dir = tempdir().unwrap();
        let store = ProjectsStore::load(dir.path().join("projects.json"))
            .await
            .unwrap();
        store
            .insert(Project {
                id: "proj_1".into(),
                name: "Plain".into(),
                ..Project::default()
            })
            .await
            .unwrap();
        let app_root = dir.path().join("apps/notes");
        let first = store
            .upsert_app(
                "notes",
                "Notes",
                app_root.clone(),
                vec![tool("plugin.notes", "", true)],
            )
            .await
            .unwrap();
        assert_eq!(first.id, "app_notes");
        assert_eq!(first.kind, ProjectKind::App);
        assert_eq!(first.app_plugin_id.as_deref(), Some("notes"));

        let ids = |mut list: Vec<Project>| {
            list.sort_by(|a, b| a.id.cmp(&b.id));
            list.into_iter().map(|p| p.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(store.list_projects().await), ["proj_1"]);
        assert_eq!(ids(store.list_apps().await), ["app_notes"]);
        assert_eq!(ids(store.list_all().await), ["app_notes", "proj_1"]);

        store
            .set_env("app_notes", BTreeMap::from([("A".into(), "1".into())]))
            .await
            .unwrap();
        store
            .update(
                "app_notes",
                None,
                None,
                Some(vec![tool("plugin.notes", "", false)]),
                None,
                None,
            )
            .await
            .unwrap();
        assert!(store.mark_removed("app_notes").await.unwrap().removed);
        assert!(store.list_apps().await.is_empty());
        assert_eq!(ids(store.list_all().await), ["app_notes", "proj_1"]);

        let again = store
            .upsert_app(
                "notes",
                "Notes 2",
                app_root,
                vec![tool("plugin.notes", "", true), tool("extra", "", true)],
            )
            .await
            .unwrap();
        assert!(!again.removed);
        assert_eq!(again.name, "Notes 2");
        assert_eq!(again.env["A"], "1");
        let enabled: Vec<_> = again
            .tools
            .iter()
            .map(|t| (t.name.as_str(), t.enabled))
            .collect();
        assert_eq!(enabled, [("plugin.notes", false), ("extra", true)]);

        let file = std::fs::read_to_string(dir.path().join("projects.json")).unwrap();
        assert!(file.contains("\"appPluginId\": \"notes\""));
        assert!(file.contains("\"kind\": \"app\""));
        assert!(!file.contains("\"removed\""));
    }
}
