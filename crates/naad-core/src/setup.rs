use std::path::{Path, PathBuf};

use crate::NaadConfig;

/// Hugging Face TinyASR pack used for default English-centric setup.
pub const DEFAULT_SPEECH_MODEL_GZ: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/en-ru-uk.tzf.gz";
pub const DEFAULT_VAD_MODEL_GZ: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/silero_vad.onnx.gz";

/// Maximum compressed download size per speech asset (HF `.gz` pack).
pub const SPEECH_DOWNLOAD_MAX_GZ_BYTES: u64 = 50 * 1024 * 1024;
/// Maximum gunzipped model file size.
pub const SPEECH_DOWNLOAD_MAX_DECOMPRESSED_BYTES: u64 = 120 * 1024 * 1024;

/// Models the setup wizard may request via Ollama pull (not arbitrary registry tags).
pub const OLLAMA_WIZARD_MODELS: &[&str] = &["llama3.2", "llama3.2:latest"];

pub const DEFAULT_SPEECH_MODEL_FILE: &str = "en-ru-uk.tzf";
pub const DEFAULT_VAD_FILE: &str = "silero_vad.onnx";
pub const DEFAULT_STT_LANG: &str = "en";
pub const DEFAULT_OLLAMA_MODEL: &str = "llama3.2";

/// Ollama model tags: `llama3.2`, `mistral:7b`, etc. Rejects flag-like or shell metacharacters.
pub fn validate_ollama_model_name(model: &str) -> anyhow::Result<()> {
    if model.is_empty() || model.len() > 128 {
        anyhow::bail!("ollama model name must be 1–128 characters");
    }
    if model.starts_with('-') {
        anyhow::bail!("ollama model name must not start with '-'");
    }
    let valid = model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    if !valid {
        anyhow::bail!("ollama model name contains invalid characters");
    }
    Ok(())
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

pub fn default_speech_model_rel() -> PathBuf {
    PathBuf::from("models").join(DEFAULT_SPEECH_MODEL_FILE)
}

pub fn default_vad_rel() -> PathBuf {
    PathBuf::from("models").join(DEFAULT_VAD_FILE)
}

/// Optional directory shipped next to release binaries (`NAAD_RESOURCE_DIR` or `<exe>/resources`).
pub fn install_resource_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("NAAD_RESOURCE_DIR") {
        return Some(PathBuf::from(dir));
    }
    let exe = std::env::current_exe().ok()?;
    let resources = exe.parent()?.join("resources");
    if resources.is_dir() {
        return Some(resources);
    }
    None
}

pub fn speech_model_path(data_dir: &Path) -> PathBuf {
    models_dir(data_dir).join(DEFAULT_SPEECH_MODEL_FILE)
}

pub fn vad_model_path(data_dir: &Path) -> PathBuf {
    models_dir(data_dir).join(DEFAULT_VAD_FILE)
}

pub fn speech_assets_ready(data_dir: &Path) -> bool {
    speech_model_path(data_dir).is_file() && vad_model_path(data_dir).is_file()
}

/// Fill unset provider paths and Ollama defaults for packaged installs.
pub fn hydrate_setup_defaults(cfg: &mut NaadConfig, data_dir: &Path) {
    if cfg.providers.stt_tinyasr_model.is_none() {
        cfg.providers.stt_tinyasr_model = Some(default_speech_model_rel());
    }
    if cfg.providers.stt_tinyasr_vad.is_none() {
        cfg.providers.stt_tinyasr_vad = Some(default_vad_rel());
    }
    if cfg.providers.stt_tinyasr_lang.is_none() {
        cfg.providers.stt_tinyasr_lang = Some(DEFAULT_STT_LANG.into());
    }
    if cfg.providers.ollama_base_url.is_none() {
        cfg.providers.ollama_base_url = Some("http://127.0.0.1:11434".into());
    }
    if cfg.providers.ollama_model.is_none() {
        cfg.providers.ollama_model = Some(DEFAULT_OLLAMA_MODEL.into());
    }
    cfg.general.data_dir = Some(data_dir.to_path_buf());
}

pub fn validate_ollama_wizard_model(model: &str) -> anyhow::Result<()> {
    validate_ollama_model_name(model)?;
    if OLLAMA_WIZARD_MODELS.contains(&model) {
        Ok(())
    } else {
        anyhow::bail!(
            "ollama model not enabled in setup wizard; allowed: {}",
            OLLAMA_WIZARD_MODELS.join(", ")
        )
    }
}

pub fn speech_download_url_allowed(url: &str) -> bool {
    url.starts_with("https://huggingface.co/")
}

/// UI static files for release bundles (`resources/ui`) or dev `ui/dist` fallback.
pub fn resolve_ui_dir(dev_fallback: &Path) -> PathBuf {
    if let Some(res) = install_resource_dir() {
        let ui = res.join("ui");
        if ui.join("index.html").is_file() {
            return ui;
        }
    }
    dev_fallback.to_path_buf()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SetupStatus {
    pub onboarding_complete: bool,
    pub speech_assets_ready: bool,
    pub data_dir: String,
    pub ollama_base_url: String,
    pub ollama_model: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama_model_validation() {
        assert!(validate_ollama_model_name("llama3.2").is_ok());
        assert!(validate_ollama_model_name("mistral:7b").is_ok());
        assert!(validate_ollama_model_name("--evil").is_err());
        assert!(validate_ollama_model_name("model;rm").is_err());
        assert!(validate_ollama_wizard_model("llama3.2").is_ok());
        assert!(validate_ollama_wizard_model("huge-random-model").is_err());
    }
}

pub fn setup_status(cfg: &NaadConfig, data_dir: &Path) -> SetupStatus {
    SetupStatus {
        onboarding_complete: cfg.general.onboarding_complete,
        speech_assets_ready: speech_assets_ready(data_dir),
        data_dir: data_dir.display().to_string(),
        ollama_base_url: cfg
            .providers
            .ollama_base_url
            .clone()
            .unwrap_or_else(|| "http://127.0.0.1:11434".into()),
        ollama_model: cfg
            .providers
            .ollama_model
            .clone()
            .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.into()),
    }
}
