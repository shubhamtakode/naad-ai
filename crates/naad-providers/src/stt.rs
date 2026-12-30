use async_trait::async_trait;
use naad_core::{AudioSource, NaadConfig};
use tokio::process::Command;
use tracing::{debug, warn};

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
    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput>;
}

pub struct EchoStt;

#[async_trait]
impl SpeechToText for EchoStt {
    fn id(&self) -> &'static str {
        "local_echo"
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        let label = match input.source {
            AudioSource::Me => "Me",
            AudioSource::Meeting => "Meeting",
        };
        let secs = input.samples.len() as f32 / input.sample_rate as f32;
        let text = if secs < 0.4 {
            String::new()
        } else {
            format!(
                "[{label}] voice captured locally ({:.1}s). Install whisper.cpp provider for full transcription.",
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

#[async_trait]
impl SpeechToText for WhisperCliStt {
    fn id(&self) -> &'static str {
        "whisper_cli"
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        let wav = match &input.wav_path {
            Some(p) => p.clone(),
            None => return EchoStt.transcribe(input).await,
        };
        if !self.binary.exists() {
            warn!("whisper binary not found, falling back to echo STT");
            return EchoStt.transcribe(input).await;
        }
        let out = Command::new(&self.binary)
            .args([
                "-m",
                self.model.to_str().unwrap_or("models/ggml-base.en.bin"),
                "-f",
                &wav,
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

pub fn build_stt(cfg: &NaadConfig) -> Box<dyn SpeechToText> {
    match cfg.providers.stt.as_str() {
        "whisper_cli" => {
            let binary = cfg
                .providers
                .stt_whisper_cli
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("whisper"));
            let model = cfg
                .providers
                .stt_whisper_model
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("models/ggml-base.en.bin"));
            Box::new(WhisperCliStt { binary, model })
        }
        _ => Box::new(EchoStt),
    }
}