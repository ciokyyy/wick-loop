#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
use async_trait::async_trait;
use futures::Stream;
use serde::{Deserialize, Serialize};
use std::pin::Pin;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use wick_core::context::Registry;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessWiring {
    pub proxy_url: String,
    pub mcp_command: Option<Vec<String>>,
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub resume_token: Option<String>,
    #[serde(default)]
    pub workdir: Option<std::path::PathBuf>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thought_level: Option<String>,
    #[serde(skip)]
    pub startup_cancel: Option<CancellationToken>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptImage {
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum HarnessEvent {
    AssistantChunk(String),
    ThoughtChunk(String),
    ToolStarted {
        id: String,
        name: String,
        input: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    ToolFinished {
        id: String,
        output: serde_json::Value,
        #[serde(default)]
        status: Option<String>,
    },
    TurnFinished {
        stop_reason: Option<String>,
        usage: Option<serde_json::Value>,
    },
    Error(String),
}

pub type EventStream = Pin<Box<dyn Stream<Item = HarnessEvent> + Send>>;

#[async_trait]
pub trait HarnessSession: Send + Sync {
    async fn send(&self, prompt: &str, images: Vec<PromptImage>) -> Result<(), HarnessError>;
    fn events(&self) -> EventStream;
    async fn cancel(&self) -> Result<(), HarnessError>;
    async fn wake(&self, text: &str, images: Vec<PromptImage>) -> Result<(), HarnessError>;
    fn resume_token(&self) -> Option<String> {
        None
    }
    fn resumed(&self) -> bool {
        false
    }
    async fn close(&self) -> Result<(), HarnessError> {
        Ok(())
    }
    async fn configure_model(
        &self,
        _model: &str,
        _effort: Option<&str>,
    ) -> Result<(), HarnessError> {
        Err(HarnessError::Protocol(
            "live model changes are not supported".into(),
        ))
    }
    async fn set_thought_level(&self, _level: &str) -> Result<(), HarnessError> {
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Process error: {0}")]
    Process(String),
    #[error("Protocol error: {0}")]
    Protocol(String),
    #[error("no enabled harness plugin handles model '{model}'")]
    Unavailable {
        model: String,
        plugin_id: Option<String>,
    },
    #[error("startup cancelled")]
    Cancelled,
}

#[async_trait]
pub trait Harness: Send + Sync {
    async fn spawn(
        &self,
        session_id: &str,
        wiring: HarnessWiring,
    ) -> Result<Box<dyn HarnessSession>, HarnessError>;
}

#[async_trait]
pub trait HarnessProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn matches(&self, model: Option<&str>) -> bool;
    fn priority(&self) -> i32 {
        0
    }
    async fn preflight(&self) -> Result<(), String> {
        Ok(())
    }
    async fn spawn(
        &self,
        session_id: &str,
        wiring: HarnessWiring,
    ) -> Result<Box<dyn HarnessSession>, HarnessError>;
}

pub struct HarnessRouter {
    registry: Arc<Registry<Arc<dyn HarnessProvider>>>,
}

impl HarnessRouter {
    pub fn new(registry: Arc<Registry<Arc<dyn HarnessProvider>>>) -> Self {
        Self { registry }
    }

    pub fn resolve(&self, model: Option<&str>) -> Option<Arc<dyn HarnessProvider>> {
        self.registry
            .list()
            .into_iter()
            .filter(|provider| provider.matches(model))
            .max_by_key(|provider| (provider.priority(), std::cmp::Reverse(provider.id())))
    }

    pub fn provider_id_for(&self, model: Option<&str>) -> Option<&'static str> {
        self.resolve(model).map(|provider| provider.id())
    }

    pub async fn preflight_for(&self, model: Option<&str>) -> Result<(), String> {
        let Some(provider) = self.resolve(model) else {
            return Err(format!(
                "no enabled harness plugin handles model '{}'",
                model.unwrap_or_default()
            ));
        };
        provider.preflight().await
    }
}

#[async_trait]
impl Harness for HarnessRouter {
    async fn spawn(
        &self,
        session_id: &str,
        wiring: HarnessWiring,
    ) -> Result<Box<dyn HarnessSession>, HarnessError> {
        let model = wiring.model.clone();
        let Some(provider) = self.resolve(model.as_deref()) else {
            return Err(HarnessError::Unavailable {
                model: model.unwrap_or_default(),
                plugin_id: None,
            });
        };
        provider.spawn(session_id, wiring).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wick_core::context::Registry;

    struct TestProvider {
        id: &'static str,
        priority: i32,
        spawn_calls: Arc<AtomicUsize>,
        spawn_error: Option<&'static str>,
    }

    #[async_trait]
    impl HarnessProvider for TestProvider {
        fn id(&self) -> &'static str {
            self.id
        }

        fn matches(&self, model: Option<&str>) -> bool {
            model.is_some_and(|model| model.starts_with("match"))
        }

        fn priority(&self) -> i32 {
            self.priority
        }

        async fn spawn(
            &self,
            _session_id: &str,
            _wiring: HarnessWiring,
        ) -> Result<Box<dyn HarnessSession>, HarnessError> {
            self.spawn_calls.fetch_add(1, Ordering::SeqCst);
            Err(HarnessError::Process(
                self.spawn_error.unwrap_or("stub").to_string(),
            ))
        }
    }

    fn test_router(providers: Vec<Arc<dyn HarnessProvider>>) -> HarnessRouter {
        let registry = Arc::new(Registry::<Arc<dyn HarnessProvider>>::default());
        for provider in providers {
            registry.register(provider);
        }
        HarnessRouter::new(registry)
    }

    fn provider(
        id: &'static str,
        priority: i32,
        spawn_calls: &Arc<AtomicUsize>,
        spawn_error: Option<&'static str>,
    ) -> Arc<dyn HarnessProvider> {
        Arc::new(TestProvider {
            id,
            priority,
            spawn_calls: Arc::clone(spawn_calls),
            spawn_error,
        })
    }

    fn wiring(model: Option<&str>) -> HarnessWiring {
        HarnessWiring {
            proxy_url: "http://127.0.0.1:1".into(),
            mcp_command: None,
            env: Vec::new(),
            resume_token: None,
            workdir: None,
            model: model.map(str::to_owned),
            thought_level: None,
            startup_cancel: None,
        }
    }

    #[test]
    fn router_picks_highest_priority_and_breaks_ties_by_id() {
        let calls = Arc::new(AtomicUsize::new(0));
        let tied = test_router(vec![
            provider("zeta", 5, &calls, None),
            provider("alpha", 5, &calls, None),
        ]);
        assert_eq!(tied.resolve(Some("match-model")).unwrap().id(), "alpha");

        let prioritized = test_router(vec![
            provider("low", 0, &calls, None),
            provider("high", 10, &calls, None),
        ]);
        assert_eq!(
            prioritized.resolve(Some("match-model")).unwrap().id(),
            "high"
        );
    }

    #[test]
    fn router_returns_unavailable_when_no_provider_matches() {
        let calls = Arc::new(AtomicUsize::new(0));
        let router = test_router(vec![provider("only", 10, &calls, None)]);
        assert!(router.resolve(Some("other-model")).is_none());
        assert_eq!(router.provider_id_for(Some("other-model")), None);
        assert_eq!(
            futures::executor::block_on(router.preflight_for(Some("other-model"))),
            Err("no enabled harness plugin handles model 'other-model'".into())
        );
        let result =
            futures::executor::block_on(router.spawn("ses_1", wiring(Some("other-model"))));
        let Err(HarnessError::Unavailable { model, plugin_id }) = result else {
            panic!("expected unavailable error");
        };
        assert_eq!(model, "other-model");
        assert!(plugin_id.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn router_does_not_fall_back_when_the_chosen_provider_fails() {
        let high_calls = Arc::new(AtomicUsize::new(0));
        let low_calls = Arc::new(AtomicUsize::new(0));
        let router = test_router(vec![
            provider("high", 10, &high_calls, Some("high failed")),
            provider("low", 0, &low_calls, None),
        ]);
        let result =
            futures::executor::block_on(router.spawn("ses_1", wiring(Some("match-model"))));
        let Err(error) = result else {
            panic!("expected the chosen provider to fail");
        };
        assert!(matches!(error, HarnessError::Process(message) if message == "high failed"));
        assert_eq!(high_calls.load(Ordering::SeqCst), 1);
        assert_eq!(low_calls.load(Ordering::SeqCst), 0);
    }
}
