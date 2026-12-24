use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use api::plugins::{
    ExternalProxyTarget, PluginApiError, PluginController, PluginIdentity, PluginStatusDto,
    PluginUpdateRequest,
};
use async_trait::async_trait;
use harness::{Harness, HarnessProvider, HarnessRouter};
use tools::mcp_host::McpHost;
use wick_core::context::{Context, ContextError, Plugin, Scope};
use wick_core::events::{EventBus, EventKind, SessionEvent};

use crate::ext_plugins::{self, ExternalPluginHost, PluginsFile};
use crate::harnesses::{self, AgyHarnessPlugin, ClaudeHarnessPlugin, PiHarnessPlugin};

fn canonical_plugin_id(name: &str) -> &str {
    if name == "figcraft" {
        "plugin.craft"
    } else {
        name
    }
}

fn disabled_entry_matches(entry: &str, id: &str) -> bool {
    canonical_plugin_id(entry) == canonical_plugin_id(id)
}

fn disabled_matches(disabled: &[String], id: &str) -> bool {
    disabled
        .iter()
        .any(|entry| disabled_entry_matches(entry, id))
}

pub(crate) fn figcraft_disabled(config_root: &Path) -> bool {
    let path = config_root.join("plugins.json");
    match ext_plugins::load_plugins_file(&path) {
        Ok(file) => disabled_matches(&file.disabled, "plugin.craft"),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "plugins.json unreadable; treating craft as enabled");
            false
        }
    }
}

struct ViewPlugin(&'static str);

impl Plugin for ViewPlugin {
    fn name(&self) -> &str {
        self.0
    }

    fn apply(&self, _ctx: &Context) -> Result<(), ContextError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct ServiceFlags {
    pub push: Arc<AtomicBool>,
    pub titles: Arc<AtomicBool>,
    pub supervision: Arc<AtomicBool>,
}

struct ServicePlugin {
    id: &'static str,
    flag: Arc<AtomicBool>,
}

impl Plugin for ServicePlugin {
    fn name(&self) -> &str {
        self.id
    }

    fn apply(&self, ctx: &Context) -> Result<(), ContextError> {
        self.flag.store(true, Ordering::Relaxed);
        let flag = Arc::clone(&self.flag);
        ctx.on_dispose(move || flag.store(false, Ordering::Relaxed));
        Ok(())
    }
}

#[derive(Clone)]
struct Builtin {
    id: &'static str,
    plugin: Arc<dyn Plugin>,
}

struct Inner {
    builtins: Vec<Builtin>,
    active: HashMap<String, Scope>,
    generations: HashMap<String, u64>,
}

pub struct PluginManager {
    ctx: Context,
    config_path: PathBuf,
    events: Arc<EventBus>,
    harness: Arc<HarnessRouter>,
    file: Arc<Mutex<PluginsFile>>,
    external: Arc<ExternalPluginHost>,
    flags: ServiceFlags,
    inner: Mutex<Inner>,
}

impl PluginManager {
    pub fn new(
        config: &crate::Config,
        events: Arc<EventBus>,
        mcp_host: Arc<McpHost>,
        agy: Arc<dyn Harness>,
        pi: Arc<dyn Harness>,
        claude: Arc<dyn Harness>,
        agy_account_home: PathBuf,
    ) -> anyhow::Result<Self> {
        let config_path = config.config_root.join("plugins.json");
        let file = ext_plugins::load_plugins_file(&config_path)?;
        let shared_file = Arc::new(Mutex::new(file.clone()));
        let ctx = Context::new();
        let flags = ServiceFlags::default();
        let builtins = vec![
            Builtin {
                id: "plugin.usage",
                plugin: Arc::new(ViewPlugin("plugin.usage")),
            },
            Builtin {
                id: "plugin.status",
                plugin: Arc::new(ViewPlugin("plugin.status")),
            },
            Builtin {
                id: "plugin.cache",
                plugin: Arc::new(ViewPlugin("plugin.cache")),
            },
            Builtin {
                id: "plugin.spec",
                plugin: Arc::new(ViewPlugin("plugin.spec")),
            },
            Builtin {
                id: "plugin.skills",
                plugin: Arc::new(ViewPlugin("plugin.skills")),
            },
            Builtin {
                id: "plugin.craft",
                plugin: Arc::new(ViewPlugin("plugin.craft")),
            },
            Builtin {
                id: "plugin.prompts",
                plugin: Arc::new(ViewPlugin("plugin.prompts")),
            },
            Builtin {
                id: "plugin.personas",
                plugin: Arc::new(ViewPlugin("plugin.personas")),
            },
            Builtin {
                id: "plugin.transcribe",
                plugin: Arc::new(ViewPlugin("plugin.transcribe")),
            },
            Builtin {
                id: "plugin.push",
                plugin: Arc::new(ServicePlugin {
                    id: "plugin.push",
                    flag: Arc::clone(&flags.push),
                }),
            },
            Builtin {
                id: "plugin.titles",
                plugin: Arc::new(ServicePlugin {
                    id: "plugin.titles",
                    flag: Arc::clone(&flags.titles),
                }),
            },
            Builtin {
                id: "plugin.supervision",
                plugin: Arc::new(ServicePlugin {
                    id: "plugin.supervision",
                    flag: Arc::clone(&flags.supervision),
                }),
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
            if !disabled_matches(&file.disabled, builtin.id) {
                let scope = ctx.scope();
                apply(builtin, &scope)?;
                active.insert(builtin.id.to_string(), scope);
            }
        }
        let harness = Arc::new(HarnessRouter::new(
            ctx.registry::<Arc<dyn HarnessProvider>>(),
        ));
        let external = ExternalPluginHost::new(
            config.config_root.clone(),
            config.data_root.clone(),
            Arc::clone(&events),
            mcp_host,
            Arc::clone(&shared_file),
        )?;
        Ok(Self {
            ctx,
            config_path,
            events,
            harness,
            file: shared_file,
            external,
            flags,
            inner: Mutex::new(Inner {
                builtins,
                active,
                generations,
            }),
        })
    }

    pub fn service_flags(&self) -> ServiceFlags {
        self.flags.clone()
    }

    pub fn harness_router(&self) -> Arc<HarnessRouter> {
        Arc::clone(&self.harness)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn shared_file(&self) -> std::sync::MutexGuard<'_, PluginsFile> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn builtin(&self, id: &str) -> Option<&'static str> {
        let inner = self.lock();
        inner.builtins.iter().find(|b| b.id == id).map(|b| b.id)
    }

    fn status(&self, inner: &Inner, id: &str) -> Option<PluginStatusDto> {
        let builtin = inner.builtins.iter().find(|b| b.id == id)?;
        let file = self.shared_file();
        let enabled = !disabled_matches(&file.disabled, builtin.id);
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
            app_project_id: None,
            restart_pending: false,
            throttled: false,
        })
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
        let mut file = self.shared_file();
        let current = !disabled_matches(&file.disabled, builtin.id);
        if current == enabled {
            drop(file);
            return Ok((
                self.status(&inner, id)
                    .ok_or_else(|| PluginApiError::Internal("plugin disappeared".into()))?,
                None,
            ));
        }
        let mut next = file.clone();
        if enabled {
            next.disabled
                .retain(|disabled| !disabled_entry_matches(disabled, builtin.id));
            let scope = self.ctx.scope();
            apply(&builtin, &scope).map_err(|error| PluginApiError::Internal(error.to_string()))?;
            if let Err(error) = ext_plugins::save_plugins_file(&self.config_path, &next) {
                scope.dispose();
                return Err(PluginApiError::Internal(error.to_string()));
            }
            *file = next;
            inner.active.insert(builtin.id.to_string(), scope);
        } else {
            next.disabled.push(builtin.id.to_string());
            if let Err(error) = ext_plugins::save_plugins_file(&self.config_path, &next) {
                return Err(PluginApiError::Internal(error.to_string()));
            }
            *file = next;
            if let Some(scope) = inner.active.remove(builtin.id) {
                scope.dispose();
            }
        }
        let generation = inner.generations.entry(builtin.id.to_string()).or_insert(0);
        *generation += 1;
        let generation = *generation;
        drop(file);
        let status = self
            .status(&inner, id)
            .ok_or_else(|| PluginApiError::Internal("plugin disappeared".into()))?;
        Ok((status, Some(generation)))
    }

    pub fn set_bound_port(&self, port: u16) -> anyhow::Result<()> {
        self.external.set_bound_port(port)
    }

    pub(crate) fn reconcile_mcp(&self) -> anyhow::Result<()> {
        self.external.reconcile_mcp()
    }

    pub(crate) async fn provision_apps(
        &self,
        stores: crate::ext_plugins::AppStores,
    ) -> anyhow::Result<()> {
        self.external.attach_apps(stores);
        self.external.provision_apps().await
    }

    pub async fn reap_idle_at(&self, now_ms: u64) {
        self.external.reap_idle_at(now_ms).await;
    }
}

fn apply(builtin: &Builtin, scope: &Scope) -> Result<(), ContextError> {
    builtin.plugin.apply(scope.context())
}

#[async_trait]
impl PluginController for PluginManager {
    async fn list(&self) -> Vec<PluginStatusDto> {
        let inner = self.lock();
        let mut listed: Vec<PluginStatusDto> = inner
            .builtins
            .iter()
            .filter_map(|builtin| self.status(&inner, builtin.id))
            .collect();
        drop(inner);
        listed.extend(self.external.list());
        listed
    }

    async fn update(
        &self,
        id: &str,
        patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        if self.builtin(id).is_some() {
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
            return Ok(status);
        }
        self.external.update(id, patch).await
    }

    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        if self.builtin(id).is_some() {
            return Err(PluginApiError::BadRequest(
                "built-in plugins cannot be reloaded; toggle enabled instead".into(),
            ));
        }
        self.external.reload(id).await
    }

    async fn add_external(&self, path: &str) -> Result<PluginStatusDto, PluginApiError> {
        self.external.add_external(path).await
    }

    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        self.external.remove_external(id).await
    }

    async fn secret_names(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        self.external.secret_names(id)
    }

    async fn update_secrets(
        &self,
        id: &str,
        set: std::collections::BTreeMap<String, String>,
        remove: Vec<String>,
    ) -> Result<(), PluginApiError> {
        self.external.update_secrets(id, set, remove).await
    }

    async fn quiesce(&self, id: &str) -> Result<(), PluginApiError> {
        self.external.quiesce(id).await
    }

    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        if self.builtin(id).is_some() {
            return Ok(Vec::new());
        }
        self.external.logs(id)
    }

    async fn is_enabled(&self, id: &str) -> bool {
        let is_builtin = {
            let inner = self.lock();
            inner.builtins.iter().any(|builtin| builtin.id == id)
        };
        if is_builtin || id == "figcraft" || id == api::plugins::LEGACY_DESIGN_ID {
            let file = self.shared_file();
            return !disabled_matches(&file.disabled, id);
        }
        self.external.is_enabled(id)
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
            let file = self.shared_file();
            if disabled_matches(&file.disabled, id) {
                return Err(format!("model '{model}' requires disabled plugin '{id}'"));
            }
        }
        Err(format!("no enabled harness plugin handles model '{model}'"))
    }

    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError> {
        self.external.resolve_external_target(id).await
    }

    fn authenticate_plugin_token(&self, token: &str) -> Option<PluginIdentity> {
        self.external.authenticate_plugin_token(token)
    }

    fn skill_roots(&self) -> Vec<PathBuf> {
        self.external.skill_roots()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figcraft_alias_disables_the_craft_plugin() {
        let disabled = vec!["figcraft".to_string()];
        assert!(disabled_matches(&disabled, "plugin.craft"));
        assert!(disabled_matches(&disabled, "figcraft"));
        assert!(
            !disabled_matches(&disabled, api::plugins::LEGACY_DESIGN_ID),
            "the alias turns the craft plugin off, not the legacy design switch"
        );
        assert!(!disabled_matches(&disabled, "plugin.usage"));
        let stale = vec![api::plugins::LEGACY_DESIGN_ID.to_string()];
        assert!(disabled_matches(&stale, api::plugins::LEGACY_DESIGN_ID));
        assert!(
            !disabled_matches(&stale, "plugin.craft"),
            "a stale design entry leaves the craft plugin on"
        );
    }
}
