use std::sync::Arc;

use async_trait::async_trait;
use naad_core::{AudioSource, NaadConfig};
use tinyasr::{Transcription, Word, SAMPLE_RATE};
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
                "[{label}] voice captured locally ({:.1}s). Configure whisper_cli or tinyasr for full transcription.",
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

pub struct TinyasrStt {
    models: Option<Arc<tinyasr::Models>>,
    lang: String,
    beam: usize,
}

impl TinyasrStt {
    pub fn from_paths(
        model: &std::path::Path,
        vad: &std::path::Path,
        lang: String,
        beam: usize,
        threads: usize,
    ) -> Self {
        let models = if model.exists() && vad.exists() {
            match tinyasr::Models::load_file(model, vad) {
                Ok(mut m) => {
                    m.set_threads(threads);
                    Some(Arc::new(m))
                }
                Err(reason) => {
                    warn!(%reason, path = %model.display(), "tinyasr model load failed");
                    None
                }
            }
        } else {
            warn!(
                model = %model.display(),
                vad = %vad.display(),
                "tinyasr model or VAD file missing, falling back to echo STT at runtime"
            );
            None
        };
        Self {
            models,
            lang,
            beam: beam.max(1),
        }
    }
}

#[async_trait]
impl SpeechToText for TinyasrStt {
    fn id(&self) -> &'static str {
        "tinyasr"
    }

    async fn transcribe(&self, input: TranscribeInput) -> anyhow::Result<TranscribeOutput> {
        let Some(models) = self.models.as_ref() else {
            return EchoStt.transcribe(input).await;
        };
        if input.samples.is_empty() {
            return Ok(TranscribeOutput {
                text: String::new(),
                confidence: Some(0.0),
            });
        }
        let pcm = resample_to_rate(&input.samples, input.sample_rate, SAMPLE_RATE);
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

fn transcribe_pcm(
    models: &tinyasr::Models,
    lang: &str,
    beam: usize,
    pcm: &[f32],
) -> anyhow::Result<String> {
    let mut job = Transcription::new(models, lang, beam).map_err(anyhow::Error::msg)?;
    job.push(pcm);
    job.finish();
    let mut pieces = Vec::new();
    for words in &mut job {
        pieces.extend(words);
    }
    Ok(words_to_text(&pieces))
}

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

pub(crate) fn words_to_text(words: &[Word]) -> String {
    let mut text = String::new();
    for w in words {
        if !w.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&w.text);
    }
    text.trim().to_string()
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
        "tinyasr" => {
            let model = cfg
                .providers
                .stt_tinyasr_model
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("models/en-ru-uk.tzf"));
            let vad = cfg
                .providers
                .stt_tinyasr_vad
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("models/silero_vad.onnx"));
            let lang = cfg
                .providers
                .stt_tinyasr_lang
                .clone()
                .unwrap_or_else(|| "en".into());
            let beam = cfg.providers.stt_tinyasr_beam.unwrap_or(4) as usize;
            let threads = cfg.providers.stt_tinyasr_threads.unwrap_or(1) as usize;
            Box::new(TinyasrStt::from_paths(&model, &vad, lang, beam, threads))
        }
        _ => Box::new(EchoStt),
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
    fn words_to_text_inserts_spaces() {
        let words = vec![
            Word {
                text: "Hello,".into(),
                start: 0.0,
                end: 0.2,
                join: false,
            },
            Word {
                text: "world".into(),
                start: 0.2,
                end: 0.5,
                join: false,
            },
        ];
        assert_eq!(words_to_text(&words), "Hello, world");
    }

    #[tokio::test]
    async fn tinyasr_without_models_echoes() {
        let stt = TinyasrStt::from_paths(
            std::path::Path::new("/nonexistent/model.tzf"),
            std::path::Path::new("/nonexistent/vad.onnx"),
            "en".into(),
            4,
            1,
        );
        assert_eq!(stt.id(), "tinyasr");
        let out = stt
            .transcribe(TranscribeInput {
                samples: vec![0.0; 8_000],
                sample_rate: 16_000,
                source: AudioSource::Me,
                wav_path: None,
            })
            .await
            .unwrap();
        assert!(out.text.contains("voice captured locally"));
    }
}