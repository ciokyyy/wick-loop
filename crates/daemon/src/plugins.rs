use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Context as _};
use api::plugins::{
    ExternalProxyTarget, PluginApiError, PluginController, PluginStatusDto, PluginUpdateRequest,
};
use async_trait::async_trait;
use harness::{Harness, HarnessProvider, HarnessRouter};
use serde::{Deserialize, Serialize};
use wick_core::context::{Context, ContextError, Plugin, Scope};
use wick_core::events::{EventBus, EventKind, SessionEvent};

use crate::harnesses::{self, AgyHarnessPlugin, ClaudeHarnessPlugin, PiHarnessPlugin};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginsFile {
    version: u32,
    #[serde(default)]
    disabled: Vec<String>,
    #[serde(default)]
    external: Vec<ExternalEntry>,
}

impl Default for PluginsFile {
    fn default() -> Self {
        Self {
            version: 1,
            disabled: Vec::new(),
            external: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalEntry {
    path: String,
    #[serde(default)]
    dev_mode: bool,
}

pub struct DesignPlugin;

impl Plugin for DesignPlugin {
    fn name(&self) -> &str {
        "plugin.design"
    }

    fn apply(&self, _ctx: &Context) -> Result<(), ContextError> {
        Ok(())
    }
}
#[derive(Clone)]
struct Builtin {
    id: &'static str,
    plugin: Arc<dyn Plugin>,
}

struct Inner {
    file: PluginsFile,
    builtins: Vec<Builtin>,
    active: HashMap<String, Scope>,
    generations: HashMap<String, u64>,
}

pub struct PluginManager {
    ctx: Context,
    config_path: PathBuf,
    events: Arc<EventBus>,
    harness: Arc<HarnessRouter>,
    inner: Mutex<Inner>,
}

impl PluginManager {
    pub fn new(
        config_root: PathBuf,
        events: Arc<EventBus>,
        agy: Arc<dyn Harness>,
        pi: Arc<dyn Harness>,
        claude: Arc<dyn Harness>,
        agy_account_home: PathBuf,
    ) -> anyhow::Result<Self> {
        let config_path = config_root.join("plugins.json");
        let file = load(&config_path)?;
        let ctx = Context::new();
        let builtins = vec![
            Builtin {
                id: "plugin.design",
                plugin: Arc::new(DesignPlugin),
            },
            Builtin {
                id: "harness.agy",
                plugin: Arc::new(AgyHarnessPlugin::new(agy, Some(agy_account_home))),
            },
            Builtin {
                id: "harness.pi",
                plugin: Arc::new(PiHarnessPlugin::new(pi)),
            },
            Builtin {
                id: "harness.claude",
                plugin: Arc::new(ClaudeHarnessPlugin::new(claude)),
            },
        ];
        let mut active = HashMap::new();
        let mut generations = HashMap::new();
        for builtin in &builtins {
            generations.insert(builtin.id.to_string(), 0);
            if !file.disabled.iter().any(|id| id == builtin.id) {
                let scope = ctx.scope();
                apply(builtin, &scope)?;
                active.insert(builtin.id.to_string(), scope);
            }
        }
        let harness = Arc::new(HarnessRouter::new(
            ctx.registry::<Arc<dyn HarnessProvider>>(),
        ));
        Ok(Self {
            ctx,
            config_path,
            events,
            harness,
            inner: Mutex::new(Inner {
                file,
                builtins,
                active,
                generations,
            }),
        })
    }

    pub fn harness_router(&self) -> Arc<HarnessRouter> {
        Arc::clone(&self.harness)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn builtin(&self, id: &str) -> Option<&'static str> {
        let inner = self.lock();
        inner.builtins.iter().find(|b| b.id == id).map(|b| b.id)
    }

    fn status(&self, inner: &Inner, id: &str) -> Option<PluginStatusDto> {
        let builtin = inner.builtins.iter().find(|b| b.id == id)?;
        let enabled = !inner
            .file
            .disabled
            .iter()
            .any(|disabled| disabled == builtin.id);
        let generation = inner.generations.get(builtin.id).copied().unwrap_or(0);
        Some(PluginStatusDto {
            id: builtin.id.to_string(),
            kind: "builtin".to_string(),
            enabled,
            dev_mode: false,
            active: enabled,
            state: if enabled { "running" } else { "disabled" }.to_string(),
            generation,
            error: None,
            manifest: None,
        })
    }

    fn save(&self, file: &PluginsFile) -> anyhow::Result<()> {
        let text = serde_json::to_string_pretty(file)?;
        let parent = self
            .config_path
            .parent()
            .ok_or_else(|| anyhow!("plugins.json has no parent directory"))?;
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
        let tmp = parent.join(".plugins.json.tmp");
        std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.config_path)
            .with_context(|| format!("renaming {}", self.config_path.display()))?;
        Ok(())
    }

    fn emit(&self, plugin_id: &str, generation: u64) {
        self.events.publish(SessionEvent::new(
            "",
            0,
            EventKind::PluginsChanged,
            serde_json::json!({ "pluginId": plugin_id, "generation": generation }),
        ));
    }

    fn set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<(PluginStatusDto, Option<u64>), PluginApiError> {
        let mut inner = self.lock();
        let Some(builtin) = inner.builtins.iter().find(|b| b.id == id).cloned() else {
            return Err(PluginApiError::NotFound(format!("plugin '{id}' not found")));
        };
        let current = !inner
            .file
            .disabled
            .iter()
            .any(|disabled| disabled == builtin.id);
        if current == enabled {
            return Ok((
                self.status(&inner, id)
                    .ok_or_else(|| PluginApiError::Internal("plugin disappeared".into()))?,
                None,
            ));
        }
        let mut next = inner.file.clone();
        if enabled {
            next.disabled.retain(|disabled| disabled != builtin.id);
            let scope = self.ctx.scope();
            apply(&builtin, &scope).map_err(|error| PluginApiError::Internal(error.to_string()))?;
            if let Err(error) = self.save(&next) {
                scope.dispose();
                return Err(PluginApiError::Internal(error.to_string()));
            }
            inner.file = next;
            inner.active.insert(builtin.id.to_string(), scope);
        } else {
            next.disabled.push(builtin.id.to_string());
            if let Err(error) = self.save(&next) {
                return Err(PluginApiError::Internal(error.to_string()));
            }
            inner.file = next;
            if let Some(scope) = inner.active.remove(builtin.id) {
                scope.dispose();
            }
        }
        let generation = inner.generations.entry(builtin.id.to_string()).or_insert(0);
        *generation += 1;
        let generation = *generation;
        let status = self
            .status(&inner, id)
            .ok_or_else(|| PluginApiError::Internal("plugin disappeared".into()))?;
        Ok((status, Some(generation)))
    }
}

fn load(path: &Path) -> anyhow::Result<PluginsFile> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PluginsFile::default());
        }
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    let file: PluginsFile = serde_json::from_str(&text)
        .with_context(|| format!("{}: invalid plugins.json", path.display()))?;
    if file.version != 1 {
        bail!(
            "{}: unsupported plugins.json version {}",
            path.display(),
            file.version
        );
    }
    Ok(file)
}

fn apply(builtin: &Builtin, scope: &Scope) -> Result<(), ContextError> {
    builtin.plugin.apply(scope.context())
}

#[async_trait]
impl PluginController for PluginManager {
    async fn list(&self) -> Vec<PluginStatusDto> {
        let inner = self.lock();
        inner
            .builtins
            .iter()
            .filter_map(|builtin| self.status(&inner, builtin.id))
            .collect()
    }

    async fn update(
        &self,
        id: &str,
        patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        if self.builtin(id).is_none() {
            return Err(PluginApiError::NotFound(format!("plugin '{id}' not found")));
        }
        if patch.dev_mode.is_some() {
            return Err(PluginApiError::BadRequest(
                "devMode is only valid for external plugins with a dev URL".into(),
            ));
        }
        let Some(enabled) = patch.enabled else {
            return Err(PluginApiError::BadRequest(
                "at least one of enabled or devMode is required".into(),
            ));
        };
        let (status, generation) = self.set_enabled(id, enabled)?;
        if let Some(generation) = generation {
            self.emit(id, generation);
        }
        Ok(status)
    }

    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        if self.builtin(id).is_some() {
            return Err(PluginApiError::BadRequest(
                "built-in plugins cannot be reloaded; toggle enabled instead".into(),
            ));
        }
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn add_external(&self, _path: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::Unavailable(
            "external plugins are not available in this build".into(),
        ))
    }

    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        if self.builtin(id).is_some() {
            return Ok(Vec::new());
        }
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn is_enabled(&self, id: &str) -> bool {
        let inner = self.lock();
        inner
            .builtins
            .iter()
            .any(|builtin| builtin.id == id && !inner.file.disabled.iter().any(|d| d == id))
    }

    async fn is_model_available(&self, model: &str) -> Result<(), String> {
        let registry = self.ctx.registry::<Arc<dyn HarnessProvider>>();
        if registry
            .list()
            .iter()
            .any(|provider| provider.matches(Some(model)))
        {
            return Ok(());
        }
        if let Some(id) = harnesses::builtin_harness_id_for(Some(model)) {
            let inner = self.lock();
            if inner.file.disabled.iter().any(|disabled| disabled == id) {
                return Err(format!("model '{model}' requires disabled plugin '{id}'"));
            }
        }
        Err(format!("no enabled harness plugin handles model '{model}'"))
    }

    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }
}
