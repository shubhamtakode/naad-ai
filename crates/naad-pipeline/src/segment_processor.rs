use std::path::PathBuf;

use chrono::Utc;
use naad_core::{
    AudioSegment, AudioSource, SegmentKind, Store, TranscriptSegment,
};
use naad_extract::extract_from_transcript;
use naad_providers::{ProviderRegistry, TranscribeInput, TranscribeOutput};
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

pub async fn process_segment(
    store: &Store,
    providers: &ProviderRegistry,
    job: SegmentJob,
) -> anyhow::Result<()> {
    let stt_out = providers
        .stt
        .transcribe(TranscribeInput {
            samples: job.samples.clone(),
            sample_rate: job.sample_rate,
            source: job.source,
            wav_path: Some(job.wav_path.to_string_lossy().into_owned()),
        })
        .await?;

    persist_segment(store, job, stt_out)
}

pub fn persist_segment(
    store: &Store,
    job: SegmentJob,
    stt_out: TranscribeOutput,
) -> anyhow::Result<()> {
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
    store.insert_audio_segment(&audio)?;

    if stt_out.text.trim().is_empty() {
        return Ok(());
    }

    let transcript = TranscriptSegment {
        id: Uuid::new_v4(),
        audio_segment_id: audio.id,
        source: job.source,
        text: stt_out.text,
        started_at: started,
        confidence: stt_out.confidence,
    };
    store.insert_transcript(&transcript)?;

    let extracted = extract_from_transcript(&transcript);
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
        "extraction complete"
    );
    Ok(())
}

pub async fn process_segment_parts(
    providers: &ProviderRegistry,
    job: SegmentJob,
) -> anyhow::Result<(SegmentJob, TranscribeOutput)> {
    let stt_out = providers
        .stt
        .transcribe(TranscribeInput {
            samples: job.samples.clone(),
            sample_rate: job.sample_rate,
            source: job.source,
            wav_path: Some(job.wav_path.to_string_lossy().into_owned()),
        })
        .await?;
    Ok((job, stt_out))
}