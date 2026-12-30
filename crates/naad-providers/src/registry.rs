use std::path::Path;
use std::sync::Arc;

use naad_core::NaadConfig;

use crate::llm::{build_llm, LanguageModel};
use crate::notifier::{build_notifier, Notifier};
use crate::stt::{build_stt, SpeechToText};

#[derive(Debug, Clone)]
pub struct ProviderHealth {
    pub stt_ready: bool,
    pub llm_ready: bool,
    pub warnings: Vec<String>,
}

pub struct ProviderRegistry {
    pub stt: Arc<dyn SpeechToText>,
    pub llm: Arc<dyn LanguageModel>,
    pub notifier: Box<dyn Notifier>,
    pub offline_local_mode: bool,
}

impl ProviderRegistry {
    pub fn from_config(cfg: &NaadConfig, data_dir: &Path) -> Self {
        let stt = build_stt(cfg, data_dir);
        let offline_local_mode = !stt.ready()
            || cfg.providers.llm != "ollama"
            || cfg.providers.stt == "local_echo";
        Self {
            stt,
            llm: build_llm(cfg),
            notifier: build_notifier(cfg),
            offline_local_mode,
        }
    }

    pub async fn refresh_offline_flag(&mut self, cfg: &NaadConfig) {
        self.offline_local_mode = !self.stt.ready()
            || cfg.providers.llm != "ollama"
            || cfg.providers.stt == "local_echo";
    }

    pub async fn assess_health(&self, cfg: &NaadConfig) -> ProviderHealth {
        let mut warnings = Vec::new();
        let stt_ready = self.stt.ready();
        if !stt_ready && cfg.providers.stt != "local_echo" {
            let detail = self
                .stt
                .not_ready_message()
                .unwrap_or_else(|| format!("STT provider \"{}\" is not ready", self.stt.id()));
            warnings.push(format!("{detail} — see docs/INSTALLATION.md"));
        }
        if cfg.providers.stt == "local_echo" {
            warnings.push(
                "providers.stt = local_echo is dev-only; use tinyasr for real speech recognition"
                    .into(),
            );
        }

        let llm_ready = self.llm.is_reachable().await;
        if cfg.providers.llm == "ollama" && !llm_ready {
            warnings.push(
                "Ollama is not reachable or the configured model is missing — pull the model listed in config (docs/INSTALLATION.md)".into(),
            );
        } else if cfg.providers.llm == "heuristic" {
            warnings.push(
                "providers.llm = heuristic — task/event extraction uses regex fallback only"
                    .into(),
            );
        }

        ProviderHealth {
            stt_ready,
            llm_ready,
            warnings,
        }
    }
}