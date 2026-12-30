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
    pub stt: Box<dyn SpeechToText>,
    pub llm: Box<dyn LanguageModel>,
    pub notifier: Box<dyn Notifier>,
    /// Legacy UI flag: true when not using the recommended local AI stack end-to-end.
    pub offline_local_mode: bool,
}

impl ProviderRegistry {
    pub fn from_config(cfg: &NaadConfig) -> Self {
        let stt = build_stt(cfg);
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
            warnings.push(format!(
                "STT provider \"{}\" is not ready — install model files (docs/INSTALLATION.md)",
                self.stt.id()
            ));
        }
        if cfg.providers.stt == "local_echo" {
            warnings.push(
                "providers.stt = local_echo is dev-only; use tinyasr for real speech recognition"
                    .into(),
            );
        }

        let mut llm_ready = self.llm.is_reachable().await;
        if cfg.providers.llm == "ollama" && !llm_ready {
            warnings.push(
                "Ollama is not reachable — extraction will use regex fallback (degraded_mode). Install Ollama and pull a model (docs/INSTALLATION.md)".into(),
            );
        } else if cfg.providers.llm == "heuristic" {
            llm_ready = false;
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