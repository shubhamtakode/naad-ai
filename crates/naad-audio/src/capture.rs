use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use naad_core::AudioSource;
use tracing::{error, info, warn};

use crate::vad::{SegmentBuilder, VadConfig, VoiceActivityDetector};

#[derive(Debug, Clone)]
pub struct DualCaptureOptions {
    pub sample_rate: u32,
    pub vad: VadConfig,
    pub listen_mic: bool,
    pub listen_system: bool,
    pub audio_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub enum CaptureEvent {
    SegmentReady {
        source: AudioSource,
        samples: Vec<f32>,
        sample_rate: u32,
        wav_path: PathBuf,
    },
    Status(String),
}

pub struct CaptureController {
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    mic_thread: Option<JoinHandle<()>>,
    system_thread: Option<JoinHandle<()>>,
}

impl CaptureController {
    pub fn start(
        opts: DualCaptureOptions,
        tx: std::sync::mpsc::Sender<CaptureEvent>,
    ) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&opts.audio_dir)?;
        let paused = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let mic_thread = if opts.listen_mic {
            match spawn_mic_thread(&opts, tx.clone(), paused.clone(), stop.clone()) {
                Ok(handle) => Some(handle),
                Err(err) => {
                    warn!(%err, "microphone capture unavailable");
                    let _ = tx.send(CaptureEvent::Status(
                        "Microphone capture failed — check permissions.".into(),
                    ));
                    None
                }
            }
        } else {
            None
        };

        let system_thread = if opts.listen_system {
            Some(spawn_system_placeholder(tx.clone(), stop.clone()))
        } else {
            None
        };

        Ok(Self {
            paused,
            stop,
            mic_thread,
            system_thread,
        })
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.mic_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.system_thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for CaptureController {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.mic_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.system_thread.take() {
            let _ = h.join();
        }
    }
}

fn spawn_mic_thread(
    opts: &DualCaptureOptions,
    tx: std::sync::mpsc::Sender<CaptureEvent>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<JoinHandle<()>> {
    let sample_rate_tgt = opts.sample_rate;
    let vad_cfg = opts.vad.clone();
    let audio_dir = opts.audio_dir.clone();

    let handle = std::thread::Builder::new()
        .name("naad-mic-capture".into())
        .spawn(move || {
            if let Err(err) = run_mic_loop(sample_rate_tgt, vad_cfg, audio_dir, tx, paused, stop) {
                error!(%err, "mic capture thread exited");
            }
        })?;
    Ok(handle)
}

fn run_mic_loop(
    target_rate: u32,
    vad_cfg: VadConfig,
    audio_dir: PathBuf,
    tx: std::sync::mpsc::Sender<CaptureEvent>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<()> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("no input device"))?;
    info!(name = ?device.name(), "using mic device");

    let config = device.default_input_config()?;
    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    let vad = VoiceActivityDetector::new(vad_cfg);
    let builder = Arc::new(Mutex::new(SegmentBuilder::new(vad, AudioSource::Me)));

    let err_fn = |err| error!(%err, "mic stream error");

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let builder_cb = builder.clone();
            let tx_cb = tx.clone();
            let audio_dir_cb = audio_dir.clone();
            let paused_cb = paused.clone();
            let stop_cb = stop.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    if stop_cb.load(Ordering::SeqCst) || paused_cb.load(Ordering::SeqCst) {
                        return;
                    }
                    process_frames(
                        data,
                        channels,
                        sample_rate,
                        target_rate,
                        &builder_cb,
                        &audio_dir_cb,
                        &tx_cb,
                    );
                },
                err_fn,
                None,
            )?
        }
        cpal::SampleFormat::I16 => {
            let builder_cb = builder.clone();
            let tx_cb = tx.clone();
            let audio_dir_cb = audio_dir.clone();
            let paused_cb = paused.clone();
            let stop_cb = stop.clone();
            device.build_input_stream(
                &config.into(),
                move |data: &[i16], _| {
                    if stop_cb.load(Ordering::SeqCst) || paused_cb.load(Ordering::SeqCst) {
                        return;
                    }
                    let floats: Vec<f32> = data
                        .iter()
                        .map(|s| *s as f32 / i16::MAX as f32)
                        .collect();
                    process_frames(
                        &floats,
                        channels,
                        sample_rate,
                        target_rate,
                        &builder_cb,
                        &audio_dir_cb,
                        &tx_cb,
                    );
                },
                err_fn,
                None,
            )?
        }
        other => anyhow::bail!("unsupported sample format {other:?}"),
    };

    stream.play()?;
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(stream);
    Ok(())
}

fn process_frames(
    data: &[f32],
    channels: usize,
    sample_rate: u32,
    target_rate: u32,
    builder: &Arc<Mutex<SegmentBuilder>>,
    audio_dir: &std::path::Path,
    tx: &std::sync::mpsc::Sender<CaptureEvent>,
) {
    let mono = stereo_to_mono(data, channels);
    let resampled = crate::wav::resample_linear(&mono, sample_rate, target_rate);
    let frame_samples = (target_rate as usize) / 10;
    let mut idx = 0;
    while idx + frame_samples <= resampled.len() {
        let frame = &resampled[idx..idx + frame_samples];
        let mut seg_opt = None;
        if let Ok(mut b) = builder.lock() {
            seg_opt = b.push_frame(frame);
        }
        if let Some(seg) = seg_opt {
            emit_segment(seg.source, seg.samples, target_rate, audio_dir, tx);
        }
        idx += frame_samples;
    }
}

fn spawn_system_placeholder(
    tx: std::sync::mpsc::Sender<CaptureEvent>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let _ = tx.send(CaptureEvent::Status(
            "System/meeting audio: select loopback/monitor device (WASAPI / PipeWire) — hook ready.".into(),
        ));
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
        }
    })
}

fn emit_segment(
    source: AudioSource,
    samples: Vec<f32>,
    sample_rate: u32,
    audio_dir: &std::path::Path,
    tx: &std::sync::mpsc::Sender<CaptureEvent>,
) {
    let id = uuid::Uuid::new_v4();
    let wav_path = audio_dir.join(format!("{id}.wav"));
    if let Err(err) = crate::wav::write_pcm16_wav(&wav_path, &samples, sample_rate) {
        error!(%err, "failed writing wav");
        return;
    }
    let _ = tx.send(CaptureEvent::SegmentReady {
        source,
        samples,
        sample_rate,
        wav_path,
    });
}

fn stereo_to_mono(data: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return data.to_vec();
    }
    data.chunks(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vad_detects_energy() {
        let vad = VoiceActivityDetector::new(VadConfig {
            energy_threshold: 0.01,
            silence_end: Duration::from_millis(100),
            max_segment: Duration::from_secs(30),
        });
        let loud = vec![0.2f32; 160];
        assert!(vad.is_speech(&loud));
        let quiet = vec![0.0001f32; 160];
        assert!(!vad.is_speech(&quiet));
    }
}