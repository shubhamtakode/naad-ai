use async_trait::async_trait;
use naad_core::{provider_path_has_traversal, resolve_provider_asset_path, AudioSource, NaadConfig};
use tokio::process::Command;
use tracing::{debug, warn};

#[cfg(feature = "tinyasr")]
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct TranscribeInput {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub source: AudioSource,
    pub wav_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TranscribeOutput {
    pub text: String,
    pub confidence: Option<f32>,
}

#[async_trait]
pub trait SpeechToText: Send + Sync {
    fn id(&self) -> &'static str;
    /// Whether the provider can transcribe (models/binary present, feature enabled, etc.).
    fn ready(&self) -> bool {
        true
    }
    fn not_ready_message(&self) -> Option<String> {
        if self.ready() {
            None
        } else {
            Some(format!("STT provider \"{}\" is not ready", self.id()))
        }
    }
    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput>;
}

/// Configured provider that cannot run (missing build feature, paths, or failed model load).
pub struct UnavailableStt {
    provider_id: &'static str,
    reason: String,
}

impl UnavailableStt {
    pub fn new(provider_id: &'static str, reason: impl Into<String>) -> Self {
        Self {
            provider_id,
            reason: reason.into(),
        }
    }
}

#[async_trait]
impl SpeechToText for UnavailableStt {
    fn id(&self) -> &'static str {
        self.provider_id
    }

    fn ready(&self) -> bool {
        false
    }

    fn not_ready_message(&self) -> Option<String> {
        Some(self.reason.clone())
    }

    async fn transcribe(&self, _input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        anyhow::bail!("{}", self.reason)
    }
}

pub struct EchoStt;

#[async_trait]
impl SpeechToText for EchoStt {
    fn id(&self) -> &'static str {
        "local_echo"
    }

    fn ready(&self) -> bool {
        true
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        warn!(
            "local_echo STT is dev-only and does not transcribe speech; set providers.stt = \"tinyasr\" and install model files (see docs/INSTALLATION.md)"
        );
        let label = match input.source {
            AudioSource::Me => "Me",
            AudioSource::Meeting => "Meeting",
        };
        let secs = input.samples.len() as f32 / input.sample_rate as f32;
        let text = if secs < 0.4 {
            String::new()
        } else {
            format!(
                "[{label}] voice captured locally ({:.1}s). Configure tinyasr for real transcription.",
                secs
            )
        };
        Ok(TranscribeOutput {
            text,
            confidence: Some(0.1),
        })
    }
}

pub struct WhisperCliStt {
    pub binary: std::path::PathBuf,
    pub model: std::path::PathBuf,
}

impl WhisperCliStt {
    fn missing_reason(&self) -> Option<String> {
        if !self.binary.exists() {
            return Some(format!(
                "whisper binary not found at {}",
                self.binary.display()
            ));
        }
        if !self.model.exists() {
            return Some(format!(
                "whisper model not found at {}",
                self.model.display()
            ));
        }
        None
    }
}

#[async_trait]
impl SpeechToText for WhisperCliStt {
    fn id(&self) -> &'static str {
        "whisper_cli"
    }

    fn ready(&self) -> bool {
        self.missing_reason().is_none()
    }

    fn not_ready_message(&self) -> Option<String> {
        self.missing_reason()
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        if let Some(reason) = self.missing_reason() {
            anyhow::bail!("whisper_cli STT not ready: {reason}");
        }
        let wav = input
            .wav_path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("whisper_cli requires a WAV path"))?;
        let out = Command::new(&self.binary)
            .args([
                "-m",
                self.model.to_str().unwrap_or("models/ggml-base.en.bin"),
                "-f",
                wav,
                "--no-timestamps",
            ])
            .output()
            .await?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            anyhow::bail!("whisper failed: {stderr}");
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        debug!(len = text.len(), "whisper transcription complete");
        Ok(TranscribeOutput {
            text,
            confidence: Some(0.85),
        })
    }
}

#[cfg(feature = "tinyasr")]
pub struct TinyasrStt {
    models: Option<Arc<tinyasr::Models>>,
    lang: String,
    beam: usize,
    error: String,
}

#[cfg(feature = "tinyasr")]
impl TinyasrStt {
    pub fn from_paths(
        model: &std::path::Path,
        vad: &std::path::Path,
        lang: String,
        beam: usize,
        threads: usize,
    ) -> Self {
        if provider_path_has_traversal(model) || provider_path_has_traversal(vad) {
            return Self::failed(
                "tinyasr model/VAD paths must not contain '..' (use absolute paths or paths under the data directory)".into(),
            );
        }
        if !model.is_file() {
            return Self::failed(format!(
                "tinyasr ASR model not found at {}",
                model.display()
            ));
        }
        if !vad.is_file() {
            return Self::failed(format!(
                "tinyasr VAD model not found at {}",
                vad.display()
            ));
        }
        match tinyasr::Models::load_file(model, vad) {
            Ok(mut m) => {
                m.set_threads(threads);
                Self {
                    models: Some(Arc::new(m)),
                    lang,
                    beam: beam.max(1),
                    error: String::new(),
                }
            }
            Err(reason) => Self::failed(format!("tinyasr model load failed: {reason}")),
        }
    }

    fn failed(error: String) -> Self {
        warn!(%error, "tinyasr unavailable");
        Self {
            models: None,
            lang: String::new(),
            beam: 1,
            error,
        }
    }
}

#[cfg(feature = "tinyasr")]
#[async_trait]
impl SpeechToText for TinyasrStt {
    fn id(&self) -> &'static str {
        "tinyasr"
    }

    fn ready(&self) -> bool {
        self.models.is_some()
    }

    fn not_ready_message(&self) -> Option<String> {
        if self.ready() {
            None
        } else {
            Some(self.error.clone())
        }
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        let models = self
            .models
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("{}", self.error))?;
        if input.samples.is_empty() {
            return Ok(TranscribeOutput {
                text: String::new(),
                confidence: Some(0.0),
            });
        }
        let pcm = resample_to_rate(
            &input.samples,
            input.sample_rate,
            tinyasr::SAMPLE_RATE,
        );
        let lang = self.lang.clone();
        let beam = self.beam;
        let models = Arc::clone(models);
        let text = tokio::task::spawn_blocking(move || transcribe_pcm(&models, &lang, beam, &pcm))
            .await??;
        debug!(len = text.len(), "tinyasr transcription complete");
        Ok(TranscribeOutput {
            text,
            confidence: Some(0.88),
        })
    }
}

#[cfg(feature = "tinyasr")]
fn transcribe_pcm(
    models: &tinyasr::Models,
    lang: &str,
    beam: usize,
    pcm: &[f32],
) -> anyhow::Result<String> {
    use tinyasr::Transcription;

    let mut job = Transcription::new(models, lang, beam).map_err(anyhow::Error::msg)?;
    job.push(pcm);
    job.finish();
    let mut pieces = Vec::new();
    for words in &mut job {
        pieces.extend(words);
    }
    Ok(words_to_text(&pieces))
}

#[cfg_attr(not(feature = "tinyasr"), allow(dead_code))]
pub(crate) fn resample_to_rate(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == 0 || from_rate == to_rate {
        return samples.to_vec();
    }
    let out_len = (samples.len() as u64 * to_rate as u64 / from_rate as u64) as usize;
    let mut out = Vec::with_capacity(out_len.max(1));
    for i in 0..out_len {
        let src = i as f64 * from_rate as f64 / to_rate as f64;
        let i0 = src.floor() as usize;
        let i1 = (i0 + 1).min(samples.len().saturating_sub(1));
        let frac = (src - i0 as f64) as f32;
        let a = samples.get(i0).copied().unwrap_or(0.0);
        let b = samples.get(i1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(feature = "tinyasr")]
pub(crate) fn words_to_text(words: &[tinyasr::Word]) -> String {
    let mut text = String::new();
    for w in words {
        if !w.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
    text.trim().to_string()
}

/// Relative model paths resolve under `data_dir` (no `..`); see [`resolve_provider_asset_path`].
pub fn resolve_provider_path(data_dir: &std::path::Path, p: &std::path::Path) -> std::path::PathBuf {
    let resolved = resolve_provider_asset_path(data_dir, p);
    if resolved.exists() {
        return resolved;
    }
    if p.is_absolute() || provider_path_has_traversal(p) {
        return resolved;
    }
    p.to_path_buf()
}

pub fn build_stt(cfg: &NaadConfig, data_dir: &std::path::Path) -> Arc<dyn SpeechToText> {
    match cfg.providers.stt.as_str() {
        "whisper_cli" => {
            let binary = cfg
                .providers
                .stt_whisper_cli
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("whisper"));
            let model = resolve_provider_path(
                data_dir,
                &cfg
                    .providers
                    .stt_whisper_model
                    .clone()
                    .unwrap_or_else(|| std::path::PathBuf::from("models/ggml-base.en.bin")),
            );
            Arc::new(WhisperCliStt { binary, model })
        }
        "tinyasr" => build_tinyasr(cfg, data_dir),
        "local_echo" => {
            warn!("providers.stt = local_echo — dev/test only; not suitable for production use");
            Arc::new(EchoStt)
        }
        other => {
            warn!(
                provider = other,
                "unknown STT provider; defaulting to tinyasr (set providers.stt explicitly)"
            );
            build_stt(
                &NaadConfig {
                    providers: naad_core::ProviderConfig {
                        stt: "tinyasr".into(),
                        ..cfg.providers.clone()
                    },
                    ..Default::default()
                },
                data_dir,
            )
        }
    }
}

#[cfg(not(feature = "tinyasr"))]
fn build_tinyasr(_cfg: &NaadConfig, _data_dir: &std::path::Path) -> Arc<dyn SpeechToText> {
    Arc::new(UnavailableStt::new(
        "tinyasr",
        "Naad was built without the `tinyasr` Cargo feature; rebuild with `cargo build --features tinyasr`",
    ))
}

#[cfg(feature = "tinyasr")]
fn build_tinyasr(cfg: &NaadConfig, data_dir: &std::path::Path) -> Arc<dyn SpeechToText> {
    let (Some(model), Some(vad)) = (
        cfg.providers.stt_tinyasr_model.as_ref(),
        cfg.providers.stt_tinyasr_vad.as_ref(),
    ) else {
        return Arc::new(UnavailableStt::new(
            "tinyasr",
            "Set providers.stt_tinyasr_model and providers.stt_tinyasr_vad to absolute paths (see docs/TINYASR.md)",
        ));
    };
    let model = resolve_provider_path(data_dir, model);
    let vad = resolve_provider_path(data_dir, vad);
    let lang = cfg
        .providers
        .stt_tinyasr_lang
        .clone()
        .unwrap_or_else(|| "en".into());
    let beam = cfg.providers.stt_tinyasr_beam.unwrap_or(4) as usize;
    let threads = cfg.providers.stt_tinyasr_threads.unwrap_or(1) as usize;
    let stt = TinyasrStt::from_paths(&model, &vad, lang, beam, threads);
    if stt.ready() {
        Arc::new(stt)
    } else {
        Arc::new(UnavailableStt::new("tinyasr", stt.error.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naad_core::AudioSource;

    #[test]
    fn resample_same_rate_is_copy() {
        let s = vec![1.0, 0.5, -0.5];
        assert_eq!(resample_to_rate(&s, 16_000, 16_000), s);
    }

    #[test]
    fn unavailable_stt_is_not_ready_and_errors() {
        let stt = UnavailableStt::new("tinyasr", "missing models");
        assert!(!stt.ready());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(stt.transcribe(TranscribeInput {
            samples: vec![0.0; 100],
            sample_rate: 16_000,
            source: AudioSource::Me,
            wav_path: None,
        }));
        assert!(err.is_err());
    }

    #[cfg(feature = "tinyasr")]
    mod with_tinyasr {
        use super::*;

        #[test]
        fn words_to_text_inserts_spaces() {
            let words = vec![
                tinyasr::Word {
                    text: "Hello,".into(),
                    start: 0.0,
                    end: 0.2,
                    join: false,
                },
                tinyasr::Word {
                    text: "world".into(),
                    start: 0.2,
                    end: 0.5,
                    join: false,
                },
            ];
            assert_eq!(words_to_text(&words), "Hello, world");
        }

        #[tokio::test]
        async fn tinyasr_missing_models_not_ready() {
            let stt = TinyasrStt::from_paths(
                std::path::Path::new("/nonexistent/model.tzf"),
                std::path::Path::new("/nonexistent/vad.onnx"),
                "en".into(),
                4,
                1,
            );
            assert!(!stt.ready());
            assert!(stt
                .transcribe(TranscribeInput {
                    samples: vec![0.0; 8_000],
                    sample_rate: 16_000,
                    source: AudioSource::Me,
                    wav_path: None,
                })
                .await
                .is_err());
        }
    }
}