use naad_core::NaadConfig;

use crate::llm::{build_llm, LanguageModel};
use crate::notifier::{build_notifier, Notifier};
use crate::stt::{build_stt, SpeechToText};

pub struct ProviderRegistry {
    pub stt: Box<dyn SpeechToText>,
    pub llm: Box<dyn LanguageModel>,
    pub notifier: Box<dyn Notifier>,
    pub offline_local_mode: bool,
}

impl ProviderRegistry {
    pub fn from_config(cfg: &NaadConfig) -> Self {
        let offline_local_mode = cfg.providers.llm != "ollama"
            && cfg.providers.stt != "whisper_cli"
            && cfg.providers.stt != "tinyasr"
            && cfg.providers.external_calendar.is_none();
        Self {
            stt: build_stt(cfg),
            llm: build_llm(cfg),
            notifier: build_notifier(cfg),
            offline_local_mode,
        }
    }

    pub async fn refresh_offline_flag(&mut self, cfg: &NaadConfig) {
        self.offline_local_mode = cfg.providers.llm != "ollama"
            && cfg.providers.stt != "whisper_cli"
            && cfg.providers.stt != "tinyasr"
            && cfg.providers.external_calendar.is_none();
    }
}