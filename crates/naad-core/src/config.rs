use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NaadConfig {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub capture: CaptureConfig,
    #[serde(default)]
    pub summaries: SummaryConfig,
    #[serde(default)]
    pub providers: ProviderConfig,
    #[serde(default)]
    pub privacy: PrivacyConfig,
    #[serde(default)]
    pub api: ApiConfig,
}

impl Default for NaadConfig {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            capture: CaptureConfig::default(),
            summaries: SummaryConfig::default(),
            providers: ProviderConfig::default(),
            privacy: PrivacyConfig::default(),
            api: ApiConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    #[serde(default = "default_data_dir_name")]
    pub data_dir: Option<PathBuf>,
    #[serde(default)]
    pub onboarding_complete: bool,
}

fn default_data_dir_name() -> Option<PathBuf> {
    None
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            data_dir: None,
            onboarding_complete: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureConfig {
    #[serde(default = "default_true")]
    pub listen_mic: bool,
    #[serde(default = "default_true")]
    pub listen_system: bool,
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_vad_threshold")]
    pub vad_energy_threshold: f32,
    #[serde(default = "default_silence_ms")]
    pub silence_end_ms: u64,
    #[serde(default = "default_max_segment_secs")]
    pub max_segment_secs: u64,
}

fn default_true() -> bool {
    true
}
fn default_sample_rate() -> u32 {
    16_000
}
fn default_vad_threshold() -> f32 {
    0.012
}
fn default_silence_ms() -> u64 {
    800
}
fn default_max_segment_secs() -> u64 {
    120
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            listen_mic: true,
            listen_system: true,
            sample_rate: default_sample_rate(),
            vad_energy_threshold: default_vad_threshold(),
            silence_end_ms: default_silence_ms(),
            max_segment_secs: default_max_segment_secs(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryConfig {
    #[serde(default = "default_morning_time")]
    pub morning_briefing_time: String,
    #[serde(default = "default_evening_time")]
    pub evening_digest_time: String,
    #[serde(default = "default_true")]
    pub notify_on_digest: bool,
}

fn default_morning_time() -> String {
    "08:00".into()
}
fn default_evening_time() -> String {
    "18:00".into()
}

impl Default for SummaryConfig {
    fn default() -> Self {
        Self {
            morning_briefing_time: default_morning_time(),
            evening_digest_time: default_evening_time(),
            notify_on_digest: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default = "default_stt")]
    pub stt: String,
    #[serde(default = "default_llm")]
    pub llm: String,
    #[serde(default = "default_notifier")]
    pub notifier: String,
    #[serde(default)]
    pub stt_whisper_cli: Option<PathBuf>,
    #[serde(default)]
    pub stt_whisper_model: Option<PathBuf>,
    /// Path to uncompressed `.tzf` recognizer model (gunzip from tinyasr or HuggingFace).
    #[serde(default)]
    pub stt_tinyasr_model: Option<PathBuf>,
    /// Path to `silero_vad.onnx` (v5 or v6).
    #[serde(default)]
    pub stt_tinyasr_vad: Option<PathBuf>,
    /// BCP-47 language code supported by the model (e.g. `en`).
    #[serde(default)]
    pub stt_tinyasr_lang: Option<String>,
    /// Full-context beam width (1 = greedy; default 4).
    #[serde(default)]
    pub stt_tinyasr_beam: Option<u32>,
    /// Worker threads for inference (default 1).
    #[serde(default)]
    pub stt_tinyasr_threads: Option<u32>,
    #[serde(default)]
    pub ollama_base_url: Option<String>,
    #[serde(default)]
    pub ollama_model: Option<String>,
    #[serde(default)]
    pub external_calendar: Option<ExternalCalendarConfig>,
}

fn default_stt() -> String {
    "tinyasr".into()
}
fn default_llm() -> String {
    "ollama".into()
}
fn default_notifier() -> String {
    "desktop".into()
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            stt: default_stt(),
            llm: default_llm(),
            notifier: default_notifier(),
            stt_whisper_cli: None,
            stt_whisper_model: None,
            stt_tinyasr_model: None,
            stt_tinyasr_vad: None,
            stt_tinyasr_lang: None,
            stt_tinyasr_beam: None,
            stt_tinyasr_threads: None,
            ollama_base_url: None,
            ollama_model: None,
            external_calendar: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalCalendarConfig {
    pub kind: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyConfig {
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
    #[serde(default)]
    pub telemetry: bool,
}

fn default_retention_days() -> u32 {
    365
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            retention_days: default_retention_days(),
            telemetry: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    #[serde(default = "default_bind")]
    pub bind_addr: String,
    #[serde(default)]
    pub enable_local_agents_api: bool,
}

fn default_bind() -> String {
    "127.0.0.1:9473".into()
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            bind_addr: default_bind(),
            enable_local_agents_api: false,
        }
    }
}

pub fn default_data_dir() -> anyhow::Result<PathBuf> {
    let base =
        dirs::data_local_dir().ok_or_else(|| anyhow::anyhow!("cannot resolve local data dir"))?;
    Ok(base.join("naad"))
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("config.toml")
}

pub fn load_config(data_dir: &Path) -> anyhow::Result<NaadConfig> {
    let path = config_path(data_dir);
    let mut cfg = if !path.exists() {
        let mut cfg = NaadConfig::default();
        crate::setup::hydrate_setup_defaults(&mut cfg, data_dir);
        save_config(data_dir, &cfg)?;
        cfg
    } else {
        let raw = std::fs::read_to_string(&path)?;
        let mut cfg: NaadConfig = toml::from_str(&raw)?;
        crate::setup::hydrate_setup_defaults(&mut cfg, data_dir);
        cfg
    };
    if cfg.general.data_dir.is_none() {
        cfg.general.data_dir = Some(data_dir.to_path_buf());
    }
    maybe_seed_models_from_resources(data_dir)?;
    Ok(cfg)
}

/// Copy bundled speech models from install `resources/models` into the user data dir when missing.
fn maybe_seed_models_from_resources(data_dir: &Path) -> anyhow::Result<()> {
    let Some(resources) = crate::setup::install_resource_dir() else {
        return Ok(());
    };
    let bundled = resources.join("models");
    if !bundled.is_dir() {
        return Ok(());
    }
    let dest = crate::setup::models_dir(data_dir);
    if crate::setup::speech_assets_ready(data_dir) {
        return Ok(());
    }
    std::fs::create_dir_all(&dest)?;
    for name in [
        crate::setup::DEFAULT_SPEECH_MODEL_FILE,
        crate::setup::DEFAULT_VAD_FILE,
    ] {
        let from = bundled.join(name);
        let to = dest.join(name);
        if from.is_file() && !to.exists() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn save_config(data_dir: &Path, cfg: &NaadConfig) -> anyhow::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = config_path(data_dir);
    let raw = toml::to_string_pretty(cfg)?;
    std::fs::write(path, raw)?;
    Ok(())
}

pub fn resolve_data_dir(cfg: &NaadConfig) -> anyhow::Result<PathBuf> {
    if let Some(dir) = &cfg.general.data_dir {
        return Ok(dir.clone());
    }
    default_data_dir()
}

/// Reject unsafe API bind addresses and executable paths before applying config.
pub fn validate_config(cfg: &NaadConfig) -> anyhow::Result<()> {
    let addr: SocketAddr = cfg
        .api
        .bind_addr
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid bind_addr: {e}"))?;
    if !is_loopback(&addr) {
        anyhow::bail!("bind_addr must be loopback (127.0.0.1 or ::1)");
    }
    if let Some(path) = &cfg.providers.stt_whisper_cli {
        validate_whisper_executable(path)?;
    }
    if let Some(path) = &cfg.providers.stt_whisper_model {
        if !path.exists() {
            anyhow::bail!("whisper model path does not exist: {}", path.display());
        }
    }
    Ok(())
}

fn is_loopback(addr: &SocketAddr) -> bool {
    match addr.ip() {
        std::net::IpAddr::V4(v4) => v4.is_loopback(),
        std::net::IpAddr::V6(v6) => v6.is_loopback(),
    }
}

const WHISPER_CLI_BASENAMES: &[&str] = &[
    "whisper",
    "whisper-cli",
    "whisper.cpp",
    "main",
    "whisper.exe",
    "main.exe",
    "whisper-cli.exe",
];

fn validate_whisper_executable(path: &Path) -> anyhow::Result<()> {
    let meta = std::fs::metadata(path)
        .map_err(|e| anyhow::anyhow!("whisper cli path {}: {e}", path.display()))?;
    if !meta.is_file() {
        anyhow::bail!(
            "whisper cli path must be a regular file: {}",
            path.display()
        );
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let allowed = WHISPER_CLI_BASENAMES
        .iter()
        .any(|base| file_name == *base || file_name.contains("whisper"));
    if !allowed {
        anyhow::bail!(
            "whisper cli basename {:?} is not in the allowlist; use whisper.cpp main or whisper-cli",
            path.file_name()
        );
    }
    Ok(())
}
