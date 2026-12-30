use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use naad_core::{
    AudioSegment, AudioSource, SegmentKind, Store, TranscriptSegment,
};
use naad_extract::{extract_transcript, ExtractionResult};
use naad_providers::{LanguageModel, SpeechToText, TranscribeInput, TranscribeOutput};
use tracing::info;
use uuid::Uuid;

pub struct SegmentJob {
    pub session_id: Uuid,
    pub source: AudioSource,
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub wav_path: PathBuf,
    pub kind: SegmentKind,
}

pub struct PreparedSegment {
    pub audio: AudioSegment,
    pub transcript: TranscriptSegment,
    pub extracted: ExtractionResult,
}

/// STT metadata + LLM extraction without holding provider registry locks across await.
pub async fn prepare_and_extract(
    llm: Arc<dyn LanguageModel>,
    job: SegmentJob,
    stt_out: TranscribeOutput,
) -> anyhow::Result<(PreparedSegment, bool)> {
    if stt_out.text.trim().is_empty() {
        anyhow::bail!("empty transcription");
    }
    let started = Utc::now();
    let duration_ms = (job.samples.len() as u64 * 1000) / job.sample_rate as u64;
    let audio = AudioSegment {
        id: Uuid::new_v4(),
        session_id: job.session_id,
        source: job.source,
        kind: job.kind,
        started_at: started,
        ended_at: started + chrono::Duration::milliseconds(duration_ms as i64),
        wav_path: job.wav_path.to_string_lossy().into_owned(),
        duration_ms,
    };
    let transcript = TranscriptSegment {
        id: Uuid::new_v4(),
        audio_segment_id: audio.id,
        source: job.source,
        text: stt_out.text,
        started_at: started,
        confidence: stt_out.confidence,
    };
    let outcome = extract_transcript(llm.as_ref(), &transcript).await;
    Ok((
        PreparedSegment {
            audio,
            transcript,
            extracted: outcome.result,
        },
        outcome.degraded,
    ))
}

pub fn commit_prepared_segment(store: &Store, prepared: PreparedSegment) -> anyhow::Result<()> {
    store.insert_audio_segment(&prepared.audio)?;
    store.insert_transcript(&prepared.transcript)?;
    persist_extraction(store, prepared.extracted)
}

fn persist_extraction(store: &Store, extracted: ExtractionResult) -> anyhow::Result<()> {
    let n_tasks = extracted.tasks.len();
    let n_events = extracted.events.len();
    let n_reminders = extracted.reminders.len();
    for task in extracted.tasks {
        store.insert_task(&task)?;
    }
    for ev in extracted.events {
        store.insert_event(&ev)?;
    }
    for rem in extracted.reminders {
        store.insert_reminder(&rem)?;
    }
    info!(
        tasks = n_tasks,
        events = n_events,
        reminders = n_reminders,
        "persisted extraction items"
    );
    Ok(())
}

pub async fn process_segment_parts(
    stt: Arc<dyn SpeechToText>,
    job: SegmentJob,
) -> anyhow::Result<(SegmentJob, TranscribeOutput)> {
    let stt_out = stt
        .transcribe(TranscribeInput {
            samples: job.samples.clone(),
            sample_rate: job.sample_rate,
            source: job.source,
            wav_path: Some(job.wav_path.to_string_lossy().into_owned()),
        })
        .await?;
    Ok((job, stt_out))
}