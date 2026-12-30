use std::time::{Duration, Instant};

use naad_core::AudioSource;

#[derive(Debug, Clone)]
pub struct VadConfig {
    pub energy_threshold: f32,
    pub silence_end: Duration,
    pub max_segment: Duration,
}

pub struct VoiceActivityDetector {
    cfg: VadConfig,
}

impl VoiceActivityDetector {
    pub fn new(cfg: VadConfig) -> Self {
        Self { cfg }
    }

    pub fn frame_energy(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len() as f32).sqrt()
    }

    pub fn is_speech(&self, samples: &[f32]) -> bool {
        Self::frame_energy(samples) >= self.cfg.energy_threshold
    }
}

pub struct SegmentBuilder {
    vad: VoiceActivityDetector,
    source: AudioSource,
    buffer: Vec<f32>,
    speech_active: bool,
    last_speech: Option<Instant>,
    segment_started: Option<Instant>,
}

#[derive(Debug, Clone)]
pub struct CompletedSegment {
    pub source: AudioSource,
    pub samples: Vec<f32>,
    pub started: Instant,
    pub ended: Instant,
}

impl SegmentBuilder {
    pub fn new(vad: VoiceActivityDetector, source: AudioSource) -> Self {
        Self {
            vad,
            source,
            buffer: Vec::new(),
            speech_active: false,
            last_speech: None,
            segment_started: None,
        }
    }

    pub fn push_frame(&mut self, frame: &[f32]) -> Option<CompletedSegment> {
        let now = Instant::now();
        let speech = self.vad.is_speech(frame);
        if speech {
            if !self.speech_active {
                self.speech_active = true;
                self.segment_started = Some(now);
                self.buffer.clear();
            }
            self.last_speech = Some(now);
            self.buffer.extend_from_slice(frame);
        } else if self.speech_active {
            self.buffer.extend_from_slice(frame);
        }

        if !self.speech_active {
            return None;
        }

        let silence_elapsed = self
            .last_speech
            .map(|t| now.duration_since(t))
            .unwrap_or(Duration::ZERO);
        let segment_elapsed = self
            .segment_started
            .map(|t| now.duration_since(t))
            .unwrap_or(Duration::ZERO);

        if silence_elapsed >= self.vad.cfg.silence_end
            || segment_elapsed >= self.vad.cfg.max_segment
        {
            self.speech_active = false;
            let started = self.segment_started.unwrap_or(now);
            let samples = std::mem::take(&mut self.buffer);
            if samples.len() < 1600 {
                return None;
            }
            return Some(CompletedSegment {
                source: self.source,
                samples,
                started,
                ended: now,
            });
        }
        None
    }
}
