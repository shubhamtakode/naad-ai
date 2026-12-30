use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use naad_core::NaadConfig;
use regex::Regex;
use reqwest::Client;
use serde::Deserialize;
use tracing::warn;

const OLLAMA_TIMEOUT_SECS: u64 = 90;

#[async_trait]
pub trait LanguageModel: Send + Sync {
    fn id(&self) -> &'static str;
    async fn complete(&self, system: &str, user: &str) -> anyhow::Result<String>;
    /// JSON-shaped completion (Ollama `format: json` when supported).
    async fn complete_structured(&self, system: &str, user: &str) -> anyhow::Result<String> {
        self.complete(system, user).await
    }
    async fn is_reachable(&self) -> bool;
}

pub struct HeuristicLlm;

#[async_trait]
impl LanguageModel for HeuristicLlm {
    fn id(&self) -> &'static str {
        "heuristic"
    }

    async fn complete(&self, _system: &str, user: &str) -> anyhow::Result<String> {
        Ok(user.to_string())
    }

    async fn is_reachable(&self) -> bool {
        false
    }
}

pub struct OllamaLlm {
    pub base_url: String,
    pub model: String,
    client: Client,
}

impl OllamaLlm {
    pub fn new(base_url: String, model: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(OLLAMA_TIMEOUT_SECS))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            base_url,
            model,
            client,
        }
    }

    async fn post_generate(
        &self,
        system: &str,
        user: &str,
        json_format: bool,
    ) -> anyhow::Result<String> {
        let url = format!("{}/api/generate", self.base_url.trim_end_matches('/'));
        let mut body = serde_json::json!({
            "model": self.model,
            "stream": false,
            "system": system,
            "prompt": user,
        });
        if json_format {
            body["format"] = serde_json::json!("json");
        }
        let resp = self.client.post(url).json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("ollama generate failed ({status}): {body}");
        }
        let parsed: OllamaResponse = resp.json().await?;
        Ok(parsed.response)
    }

    fn model_is_available(&self, tags: &OllamaTagsResponse) -> bool {
        let wanted = &self.model;
        tags.models.iter().any(|m| {
            m.name == *wanted
                || m.name.starts_with(&format!("{wanted}:"))
                || m.name.strip_suffix(":latest") == Some(wanted.as_str())
        })
    }
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaTagModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagModel {
    name: String,
}

#[async_trait]
impl LanguageModel for OllamaLlm {
    fn id(&self) -> &'static str {
        "ollama"
    }

    async fn complete(&self, system: &str, user: &str) -> anyhow::Result<String> {
        self.post_generate(system, user, false).await
    }

    async fn complete_structured(&self, system: &str, user: &str) -> anyhow::Result<String> {
        self.post_generate(system, user, true).await
    }

    async fn is_reachable(&self) -> bool {
        let url = format!("{}/api/tags", self.base_url.trim_end_matches('/'));
        let resp = match self.client.get(url).send().await {
            Ok(r) => r,
            Err(err) => {
                warn!(%err, "ollama unreachable");
                return false;
            }
        };
        if !resp.status().is_success() {
            warn!(status = %resp.status(), "ollama reachable but unhealthy");
            return false;
        }
        let tags: OllamaTagsResponse = match resp.json().await {
            Ok(t) => t,
            Err(err) => {
                warn!(%err, "ollama tags parse failed");
                return false;
            }
        };
        if !self.model_is_available(&tags) {
            warn!(model = %self.model, "configured ollama model not in /api/tags");
            return false;
        }
        true
    }
}

pub fn build_llm(cfg: &NaadConfig) -> Arc<dyn LanguageModel> {
    match cfg.providers.llm.as_str() {
        "ollama" => {
            let base = cfg
                .providers
                .ollama_base_url
                .clone()
                .unwrap_or_else(|| "http://127.0.0.1:11434".into());
            let model = cfg
                .providers
                .ollama_model
                .clone()
                .unwrap_or_else(|| "llama3.2".into());
            Arc::new(OllamaLlm::new(base, model))
        }
        "heuristic" => Arc::new(HeuristicLlm),
        other => {
            warn!(
                provider = other,
                "unknown LLM provider; use \"ollama\" or \"heuristic\" (dev only)"
            );
            Arc::new(HeuristicLlm)
        }
    }
}

/// Lightweight patterns used when running fully offline without a capable local LLM.
pub fn extract_task_phrases(text: &str) -> Vec<String> {
    let re = Regex::new(
        "(?i)(?:i will|i'll|remind me to|need to|todo|action item|follow up(?: on)?)\\s+([^.!?\n]{3,120})",
    )
    .unwrap();
    re.captures_iter(text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
        .collect()
}
