use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use utoipa::ToSchema;

const REFRESH_INTERVAL: Duration = Duration::from_secs(600);

/// Model price table in USD per million tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCostDto {
    pub input_per_m: f64,
    pub output_per_m: f64,
    pub cache_read_per_m: f64,
    pub cache_write_per_m: f64,
}

impl ModelCostDto {
    /// `(cost_usd, saved_usd)` for one call, or `None` when the model has no usable price.
    pub fn cost_and_savings(
        &self,
        fresh: u64,
        cached: u64,
        cache_creation: u64,
        output: u64,
    ) -> Option<(f64, f64)> {
        if self.input_per_m == 0.0 && self.output_per_m == 0.0 {
            return None;
        }
        let cost = (fresh as f64 * self.input_per_m
            + cached as f64 * self.cache_read_per_m
            + cache_creation as f64 * self.cache_write_per_m
            + output as f64 * self.output_per_m)
            / 1_000_000.0;
        let saved =
            cached as f64 * (self.input_per_m - self.cache_read_per_m).max(0.0) / 1_000_000.0;
        Some((cost, saved))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ModelEntry {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub kind: String,
    pub efforts: Vec<String>,
    pub image_input: bool,
    pub context_window: usize,
    pub source: String,
    pub stale: bool,
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<ModelCostDto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueError {
    message: String,
}

impl CatalogueError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CatalogueError {}

#[async_trait]
pub trait Source: Send + Sync {
    fn name(&self) -> &'static str;
    async fn fetch(&self) -> Result<Vec<ModelEntry>, CatalogueError>;
}

pub struct ModelCatalogue {
    path: PathBuf,
    sources: Vec<Arc<dyn Source>>,
    last_good: RwLock<HashMap<String, Vec<ModelEntry>>>,
    errors: RwLock<HashMap<String, String>>,
    refresh_lock: Mutex<()>,
}

impl ModelCatalogue {
    pub fn new(path: PathBuf, sources: Vec<Arc<dyn Source>>) -> Self {
        let mut last_good = HashMap::new();
        for entry in load_snapshot(&path) {
            last_good
                .entry(entry.source.clone())
                .or_insert_with(Vec::new)
                .push(entry);
        }
        Self {
            path,
            sources,
            last_good: RwLock::new(last_good),
            errors: RwLock::new(HashMap::new()),
            refresh_lock: Mutex::new(()),
        }
    }

    pub async fn entries(&self) -> Vec<ModelEntry> {
        self.merge().await
    }

    /// Whether a known model takes image input; `None` when no source lists it.
    pub async fn image_input(&self, model: &str) -> Option<bool> {
        self.merge()
            .await
            .into_iter()
            .find(|entry| entry.id == model)
            .map(|entry| entry.image_input)
    }

    /// The context window a model id is known to have; `None` when no source
    /// lists it or the window is unknown.
    pub async fn window(&self, model: &str) -> Option<usize> {
        self.merge()
            .await
            .into_iter()
            .find(|entry| entry.id == model)
            .map(|entry| entry.context_window)
            .filter(|window| *window > 0)
    }
    /// The price table for a model id; `None` when unknown or unpriced.
    pub async fn cost(&self, model: &str) -> Option<ModelCostDto> {
        self.merge()
            .await
            .into_iter()
            .find(|entry| entry.id == model)
            .and_then(|entry| entry.cost)
    }

    pub async fn errors(&self) -> HashMap<String, String> {
        self.errors.read().await.clone()
    }

    pub async fn refresh(&self) -> Result<Vec<ModelEntry>, CatalogueError> {
        let _guard = self.refresh_lock.lock().await;
        let now = unix_now();
        for source in &self.sources {
            let name = source.name().to_string();
            match source.fetch().await {
                Ok(mut entries) => {
                    for entry in &mut entries {
                        entry.source = name.clone();
                        entry.stale = false;
                        entry.updated_at = now;
                    }
                    self.last_good.write().await.insert(name.clone(), entries);
                    self.errors.write().await.remove(&name);
                }
                Err(error) => {
                    let mut retained = self
                        .last_good
                        .read()
                        .await
                        .get(&name)
                        .cloned()
                        .unwrap_or_default();
                    for entry in &mut retained {
                        entry.stale = true;
                        entry.updated_at = now;
                    }
                    if !retained.is_empty() {
                        self.last_good.write().await.insert(name.clone(), retained);
                    }
                    self.errors.write().await.insert(name, error.to_string());
                }
            }
        }
        let merged = self.merge().await;
        persist(&self.path, &merged).await?;
        Ok(merged)
    }

    pub fn spawn_refresher(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let catalogue = Arc::clone(self);
        tokio::spawn(async move {
            let _ = catalogue.refresh().await;
            let mut interval = tokio::time::interval(REFRESH_INTERVAL);
            interval.tick().await;
            loop {
                interval.tick().await;
                let _ = catalogue.refresh().await;
            }
        })
    }

    async fn merge(&self) -> Vec<ModelEntry> {
        let last_good = self.last_good.read().await;
        let mut merged: Vec<ModelEntry> = Vec::new();
        for source in &self.sources {
            let Some(entries) = last_good.get(source.name()) else {
                continue;
            };
            for entry in entries {
                match merged.iter().position(|model| model.id == entry.id) {
                    Some(index) => merged[index] = entry.clone(),
                    None => merged.push(entry.clone()),
                }
            }
        }
        merged
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn load_snapshot(path: &Path) -> Vec<ModelEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

async fn persist(path: &Path, entries: &[ModelEntry]) -> Result<(), CatalogueError> {
    let dir = path
        .parent()
        .ok_or_else(|| CatalogueError::new("catalogue path has no parent"))?;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|error| CatalogueError::new(error.to_string()))?;
    let json = serde_json::to_vec_pretty(entries)
        .map_err(|error| CatalogueError::new(error.to_string()))?;
    let browser = path.with_extension("json.tmp");
    tokio::fs::write(&browser, json)
        .await
        .map_err(|error| CatalogueError::new(error.to_string()))?;
    tokio::fs::rename(&browser, path)
        .await
        .map_err(|error| CatalogueError::new(error.to_string()))
}

#[cfg(test)]
mod cost_tests {
    use super::*;

    fn priced() -> ModelCostDto {
        ModelCostDto {
            input_per_m: 2.0,
            output_per_m: 10.0,
            cache_read_per_m: 0.5,
            cache_write_per_m: 2.5,
        }
    }

    #[test]
    fn priced_usage_computes_cost_and_cache_savings() {
        let (cost, saved) = priced()
            .cost_and_savings(300_000, 600_000, 100_000, 50_000)
            .expect("priced model");
        assert!((cost - 1.65).abs() < 1e-12, "{cost}");
        assert!((saved - 0.9).abs() < 1e-12, "{saved}");
    }

    #[test]
    fn zero_pricing_is_unpriced() {
        let free = ModelCostDto {
            input_per_m: 0.0,
            output_per_m: 0.0,
            cache_read_per_m: 0.0,
            cache_write_per_m: 0.0,
        };
        assert_eq!(free.cost_and_savings(10_000, 5_000, 1_000, 2_000), None);
    }

    #[test]
    fn cache_read_above_input_never_makes_negative_savings() {
        let odd = ModelCostDto {
            input_per_m: 1.0,
            output_per_m: 1.0,
            cache_read_per_m: 2.0,
            cache_write_per_m: 1.0,
        };
        let (_, saved) = odd.cost_and_savings(0, 1_000_000, 0, 0).unwrap();
        assert_eq!(saved, 0.0);
    }
}
