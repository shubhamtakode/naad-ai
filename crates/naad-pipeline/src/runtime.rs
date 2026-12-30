use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use naad_audio::{CaptureController, CaptureEvent, DualCaptureOptions};
use naad_core::{
    load_config, save_config, ListeningState, NaadConfig, SegmentKind, Store,
};
use naad_extract::summarize::{gather_and_insert_summary, gather_draft};
use naad_providers::ProviderRegistry;
use tokio::sync::RwLock;
use tracing::{error, info};
use uuid::Uuid;

use crate::segment_processor::{commit_prepared_segment, prepare_and_extract, process_segment_parts, SegmentJob};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureStartAction {
    ResumedFromPause,
    AlreadyListening,
}

pub struct NaadRuntime {
    pub data_dir: PathBuf,
    pub config: Arc<RwLock<NaadConfig>>,
    pub store: Arc<Mutex<Store>>,
    pub providers: Arc<RwLock<ProviderRegistry>>,
    pub listening: Arc<RwLock<ListeningState>>,
    /// True when task/event extraction fell back to regex/heuristic (Ollama offline or bad JSON).
    pub degraded_mode: Arc<RwLock<bool>>,
    session_id: Arc<Mutex<Option<Uuid>>>,
    capture: Arc<std::sync::Mutex<Option<CaptureController>>>,
}

impl NaadRuntime {
    pub fn bootstrap(data_dir: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let mut cfg = load_config(&data_dir)?;
        cfg.general.data_dir = Some(data_dir.clone());
        save_config(&data_dir, &cfg)?;
        let store = Store::open(&data_dir)?;
        let session = store.active_session()?.map(|s| s.id);
        Ok(Self {
            providers: Arc::new(RwLock::new(ProviderRegistry::from_config(&cfg))),
            config: Arc::new(RwLock::new(cfg)),
            store: Arc::new(Mutex::new(store)),
            listening: Arc::new(RwLock::new(ListeningState::Paused)),
            degraded_mode: Arc::new(RwLock::new(false)),
            session_id: Arc::new(Mutex::new(session)),
            capture: Arc::new(Mutex::new(None)),
            data_dir,
        })
    }

    pub async fn log_provider_health(&self) {
        let cfg = self.config.read().await.clone();
        let providers = self.providers.read().await;
        let health = providers.assess_health(&cfg).await;
        for msg in &health.warnings {
            tracing::warn!("{msg}");
        }
        if health.stt_ready && health.llm_ready {
            tracing::info!(
                stt = providers.stt.id(),
                llm = providers.llm.id(),
                "local AI providers ready"
            );
        }
        if !health.llm_ready {
            let mut deg = self.degraded_mode.write().await;
            *deg = true;
        }
    }

    pub async fn start_listening(&self) -> anyhow::Result<()> {
        let listening_state = *self.listening.read().await;
        let capture_action = {
            let mut guard = self.capture.lock().unwrap();
            match guard.as_ref() {
                Some(c) if c.is_paused() => {
                    c.resume();
                    Some(CaptureStartAction::ResumedFromPause)
                }
                Some(_) if listening_state == ListeningState::Listening => {
                    Some(CaptureStartAction::AlreadyListening)
                }
                Some(_) => {
                    let old = guard.take().expect("capture present");
                    drop(guard);
                    old.stop();
                    None
                }
                None => None,
            }
        };
        if matches!(
            capture_action,
            Some(CaptureStartAction::ResumedFromPause | CaptureStartAction::AlreadyListening)
        ) {
            if capture_action == Some(CaptureStartAction::ResumedFromPause) {
                let mut listen = self.listening.write().await;
                *listen = ListeningState::Listening;
            }
            return Ok(());
        }

        {
            let providers = self.providers.read().await;
            let cfg = self.config.read().await;
            if cfg.providers.stt != "local_echo" && !providers.stt.ready() {
                anyhow::bail!(
                    "Speech-to-text is not ready (provider: {}). Install tinyasr model + VAD — see docs/INSTALLATION.md",
                    providers.stt.id()
                );
            }
        }
        {
            let mut listen = self.listening.write().await;
            *listen = ListeningState::Listening;
        }

        let cfg = self.config.read().await.clone();
        let mut session_id = self.session_id.lock().unwrap();
        if session_id.is_none() {
            let store = self.store.lock().unwrap();
            let s = store.open_session(None)?;
            *session_id = Some(s.id);
        }

        let (tx, rx) = std::sync::mpsc::channel();
        let opts = DualCaptureOptions {
            sample_rate: cfg.capture.sample_rate,
            vad: naad_audio::vad::VadConfig {
                energy_threshold: cfg.capture.vad_energy_threshold,
                silence_end: Duration::from_millis(cfg.capture.silence_end_ms),
                max_segment: Duration::from_secs(cfg.capture.max_segment_secs),
            },
            listen_mic: cfg.capture.listen_mic,
            listen_system: cfg.capture.listen_system,
            audio_dir: self.data_dir.join("audio"),
        };
        let controller = CaptureController::start(opts, tx)?;
        *self.capture.lock().unwrap() = Some(controller);

        let store = self.store.clone();
        let providers = self.providers.clone();
        let listening = self.listening.clone();
        let capture = self.capture.clone();
        let degraded_mode = self.degraded_mode.clone();
        let sid = *session_id;
        tokio::spawn(async move {
            while let Ok(event) = rx.recv() {
                match event {
                    CaptureEvent::SegmentReady {
                        source,
                        samples,
                        sample_rate,
                        wav_path,
                    } => {
                        let mut l = listening.write().await;
                        *l = ListeningState::Processing;
                        drop(l);
                        if let Some(session_id) = sid {
                            let job = SegmentJob {
                                session_id,
                                source,
                                samples,
                                sample_rate,
                                wav_path,
                                kind: if source == naad_core::AudioSource::Me {
                                    SegmentKind::VoiceNote
                                } else {
                                    SegmentKind::Meeting
                                },
                            };
                            let transcribed = {
                                let providers = providers.read().await;
                                process_segment_parts(&providers, job).await
                            };
                            match transcribed {
                                Ok((job, stt_out)) => {
                                    if stt_out.text.trim().is_empty() {
                                        continue;
                                    }
                                    let providers_guard = providers.read().await;
                                    let prepared = prepare_and_extract(
                                        &providers_guard,
                                        job,
                                        stt_out,
                                    )
                                    .await;
                                    drop(providers_guard);
                                    match prepared {
                                        Ok((prepared, degraded)) => {
                                            let persist_ok = {
                                                let store = store.lock().unwrap();
                                                commit_prepared_segment(&store, prepared)
                                            };
                                            if let Err(err) = persist_ok {
                                                error!(%err, "segment persistence failed");
                                            } else if degraded {
                                                let mut d = degraded_mode.write().await;
                                                *d = true;
                                            }
                                        }
                                        Err(err) => error!(%err, "segment extraction failed"),
                                    }
                                }
                                Err(err) => error!(%err, "segment processing failed"),
                            }
                        }
                        let mut l = listening.write().await;
                        let paused = capture
                            .lock()
                            .unwrap()
                            .as_ref()
                            .map(|c| c.is_paused())
                            .unwrap_or(true);
                        *l = if paused {
                            ListeningState::Paused
                        } else {
                            ListeningState::Listening
                        };
                    }
                    CaptureEvent::Status(msg) => info!(msg, "capture status"),
                }
            }
        });
        Ok(())
    }

    pub fn pause_listening(&self) -> anyhow::Result<()> {
        if let Some(c) = self.capture.lock().unwrap().as_ref() {
            c.pause();
        }
        Ok(())
    }

    pub fn resume_listening(&self) -> anyhow::Result<()> {
        if let Some(c) = self.capture.lock().unwrap().as_ref() {
            c.resume();
        }
        Ok(())
    }

    pub async fn stop_listening(&self) -> anyhow::Result<()> {
        if let Some(c) = self.capture.lock().unwrap().take() {
            c.stop();
        }
        if let Some(sid) = self.session_id.lock().unwrap().take() {
            let store = self.store.lock().unwrap();
            store.close_session(sid)?;
        }
        let mut listen = self.listening.write().await;
        *listen = ListeningState::Paused;
        Ok(())
    }

    pub async fn run_summary(&self, kind: naad_core::SummaryKind) -> anyhow::Result<()> {
        let (start, end, kind) = match kind {
            naad_core::SummaryKind::MorningBriefing => {
                let start = chrono::Utc::now() - chrono::Duration::hours(12);
                let end = chrono::Utc::now() + chrono::Duration::hours(24);
                (start, end, naad_core::SummaryKind::MorningBriefing)
            }
            _ => {
                let end = chrono::Utc::now();
                let start = end - chrono::Duration::hours(24);
                (
                    start,
                    end,
                    if matches!(kind, naad_core::SummaryKind::OnDemand) {
                        naad_core::SummaryKind::OnDemand
                    } else {
                        naad_core::SummaryKind::EveningDigest
                    },
                )
            }
        };

        let draft = {
            let store = self.store.lock().unwrap();
            gather_draft(&store, kind, start, end)?
        };
        let enriched = {
            let providers = self.providers.read().await;
            let system = "You are Naad, a local-first personal assistant. Produce concise markdown with sections: Highlights, Decisions, Action items, Tomorrow priorities.";
            providers
                .llm
                .complete(system, &draft.markdown)
                .await
                .unwrap_or(draft.markdown)
        };
        let summary = {
            let store = self.store.lock().unwrap();
            gather_and_insert_summary(&store, draft.kind, enriched)?
        };
        let title = match kind {
            naad_core::SummaryKind::MorningBriefing => "Morning briefing ready",
            naad_core::SummaryKind::EveningDigest => "Evening digest ready",
            naad_core::SummaryKind::OnDemand => "Summary ready",
        };
        let preview = summary.content_md.chars().take(160).collect::<String>();
        let providers = self.providers.read().await;
        providers.notifier.notify(title, &preview).await?;
        let path = self
            .data_dir
            .join("summaries")
            .join(format!(
                "{}-{}.md",
                summary.day,
                title.replace(' ', "_").to_lowercase()
            ));
        std::fs::write(path, &summary.content_md)?;
        Ok(())
    }
}