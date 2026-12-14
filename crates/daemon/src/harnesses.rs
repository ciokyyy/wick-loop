use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use harness::{Harness, HarnessError, HarnessProvider, HarnessSession, HarnessWiring};
use wick_core::context::{Context, ContextError, Plugin};

struct Provider {
    id: &'static str,
    priority: i32,
    matches_model: fn(Option<&str>) -> bool,
    harness: Arc<dyn Harness>,
    account_home: Option<PathBuf>,
}

#[async_trait]
impl HarnessProvider for Provider {
    fn id(&self) -> &'static str {
        self.id
    }

    fn matches(&self, model: Option<&str>) -> bool {
        (self.matches_model)(model)
    }

    fn priority(&self) -> i32 {
        self.priority
    }

    async fn preflight(&self) -> Result<(), String> {
        if let Some(home) = &self.account_home {
            if !home.join("antigravity-acp/acp_token.json").exists() {
                return Err(
                    "no Antigravity account is signed in; open Providers to sign in".into(),
                );
            }
        }
        Ok(())
    }

    async fn spawn(
        &self,
        session_id: &str,
        wiring: HarnessWiring,
    ) -> Result<Box<dyn HarnessSession>, HarnessError> {
        self.harness.spawn(session_id, wiring).await
    }
}

pub(crate) fn claude_model(model: Option<&str>) -> bool {
    model.is_some_and(|model| model.starts_with("claude/"))
}

pub(crate) fn pi_model(model: Option<&str>) -> bool {
    model
        .and_then(|model| model.split_once('/'))
        .is_some_and(|(provider, _)| {
            matches!(provider, "opencode-go" | "openai-codex")
                || wick_core::providers::key_provider(provider).is_some()
        })
}

pub(crate) fn agy_model(model: Option<&str>) -> bool {
    !claude_model(model) && !pi_model(model)
}

pub(crate) fn builtin_harness_id_for(model: Option<&str>) -> Option<&'static str> {
    if claude_model(model) {
        Some("harness.claude")
    } else if pi_model(model) {
        Some("harness.pi")
    } else if agy_model(model) {
        Some("harness.agy")
    } else {
        None
    }
}

pub struct ClaudeHarnessPlugin {
    harness: Arc<dyn Harness>,
}

impl ClaudeHarnessPlugin {
    pub fn new(harness: Arc<dyn Harness>) -> Self {
        Self { harness }
    }
}

impl Plugin for ClaudeHarnessPlugin {
    fn name(&self) -> &str {
        "harness.claude"
    }

    fn apply(&self, ctx: &Context) -> Result<(), ContextError> {
        ctx.registry::<Arc<dyn HarnessProvider>>().register_scoped(
            ctx,
            Arc::new(Provider {
                id: "harness.claude",
                priority: 10,
                matches_model: claude_model,
                harness: Arc::clone(&self.harness),
                account_home: None,
            }),
        );
        Ok(())
    }
}

pub struct PiHarnessPlugin {
    harness: Arc<dyn Harness>,
}

impl PiHarnessPlugin {
    pub fn new(harness: Arc<dyn Harness>) -> Self {
        Self { harness }
    }
}

impl Plugin for PiHarnessPlugin {
    fn name(&self) -> &str {
        "harness.pi"
    }

    fn apply(&self, ctx: &Context) -> Result<(), ContextError> {
        ctx.registry::<Arc<dyn HarnessProvider>>().register_scoped(
            ctx,
            Arc::new(Provider {
                id: "harness.pi",
                priority: 10,
                matches_model: pi_model,
                harness: Arc::clone(&self.harness),
                account_home: None,
            }),
        );
        Ok(())
    }
}

pub struct AgyHarnessPlugin {
    harness: Arc<dyn Harness>,
    account_home: Option<PathBuf>,
}

impl AgyHarnessPlugin {
    pub fn new(harness: Arc<dyn Harness>, account_home: Option<PathBuf>) -> Self {
        Self {
            harness,
            account_home,
        }
    }
}

impl Plugin for AgyHarnessPlugin {
    fn name(&self) -> &str {
        "harness.agy"
    }

    fn apply(&self, ctx: &Context) -> Result<(), ContextError> {
        ctx.registry::<Arc<dyn HarnessProvider>>().register_scoped(
            ctx,
            Arc::new(Provider {
                id: "harness.agy",
                priority: -100,
                matches_model: agy_model,
                harness: Arc::clone(&self.harness),
                account_home: self.account_home.clone(),
            }),
        );
        Ok(())
    }
}
