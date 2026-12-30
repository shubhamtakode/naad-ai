use async_trait::async_trait;
use naad_core::NaadConfig;
use regex::Regex;
use serde::Deserialize;
use tracing::warn;

#[async_trait]
pub trait LanguageModel: Send + Sync {
    fn id(&self) -> &'static str;
    async fn complete(&self, system: &str, user: &str) -> anyhow::Result<String>;
    /// Whether the provider can serve inference (Ollama HTTP reachable, etc.).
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
        true
    }
}

pub struct OllamaLlm {
    pub base_url: String,
    pub model: String,
    client: reqwest::Client,
}

impl OllamaLlm {
    pub fn new(base_url: String, model: String) -> Self {
        Self {
            base_url,
            model,
            client: reqwest::Client::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
  response: String,
}

#[async_trait]
impl LanguageModel for OllamaLlm {
    fn id(&self) -> &'static str {
        "ollama"
    }

    async fn complete(&self, system: &str, user: &str) -> anyhow::Result<String> {
        let url = format!("{}/api/generate", self.base_url.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.model,
            "stream": false,
            "system": system,
            "prompt": user,
        });
        let resp = self.client.post(url).json(&body).send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("ollama generate failed ({status}): {body}");
        }
        let parsed: OllamaResponse = resp.json().await?;
        Ok(parsed.response)
    }

    async fn is_reachable(&self) -> bool {
        let url = format!("{}/api/tags", self.base_url.trim_end_matches('/'));
        match self.client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => true,
            Ok(resp) => {
                warn!(status = %resp.status(), "ollama reachable but unhealthy");
                false
            }
            Err(err) => {
                warn!(%err, "ollama unreachable");
                false
            }
        }
    }
}

pub fn build_llm(cfg: &NaadConfig) -> Box<dyn LanguageModel> {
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
            Box::new(OllamaLlm::new(base, model))
        }
        "heuristic" => Box::new(HeuristicLlm),
        other => {
            warn!(
                provider = other,
                "unknown LLM provider; use \"ollama\" or \"heuristic\" (dev only)"
            );
            Box::new(HeuristicLlm)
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