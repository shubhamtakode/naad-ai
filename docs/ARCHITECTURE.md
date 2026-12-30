# Naad architecture

Naad is a local-first ambient assistant: a single **daemon** on the user's machine owns capture, storage, extraction, summaries, and a **localhost-only** API. A **web dashboard** and **`naad` CLI** are peers that talk to that API. Optional cloud STT/LLM/calendar providers plug in through the same registry without changing call sites.

## Layers

```
┌──────────────────────────────────────────────────────────────┐
│  CLI (`naad`) · Web UI (`ui/`) · future tray (Tauri)        │
└────────────────────────────┬─────────────────────────────────┘
                             │ HTTP 127.0.0.1:9473
┌────────────────────────────▼─────────────────────────────────┐
│  naad-daemon — Axum API, scheduler hooks, privacy controls    │
└────────────────────────────┬─────────────────────────────────┘
                             │
┌────────────────────────────▼─────────────────────────────────┐
│  naad-pipeline — listening lifecycle, segment orchestration   │
└───────┬───────────────────────────────┬──────────────────────┘
        │                               │
┌───────▼────────┐              ┌───────▼────────┐
│  naad-audio    │              │  naad-extract   │
│  mic + loopback│              │  tasks / memory │
│  VAD · WAV     │              │  daily digests  │
└───────┬────────┘              └───────┬────────┘
        │                               │
        └───────────────┬───────────────┘
                        │
              ┌─────────▼─────────┐
              │  naad-providers    │
              │  STT · LLM · notify│
              └─────────┬─────────┘
                        │
              ┌─────────▼─────────┐
              │  naad-core         │
              │  SQLite · FTS · TOML│
              └────────────────────┘
```

## Local data layout

Default directory: `~/.local/share/naad` (Linux) or `%LOCALAPPDATA%/naad` (Windows).

| Path | Purpose |
|------|---------|
| `config.toml` | Capture, providers, summary schedule, API bind |
| `naad.db` | Sessions, segments, transcripts, tasks, FTS index |
| `audio/*.wav` | Raw segment audio (user-deletable) |
| `summaries/*.md` | Generated briefings |
| `export/*.json` | Human-readable snapshots |

## Provider plugins

Configured in `config.toml` under `[providers]`:

| Key | Default | Alternatives |
|-----|---------|--------------|
| `stt` | `tinyasr` | `whisper_cli`, `local_echo` (dev only) — see [TINYASR.md](TINYASR.md), [INSTALLATION.md](INSTALLATION.md) |
| `llm` | `ollama` | `heuristic` (regex fallback only) |
| `notifier` | `desktop` | `log` |

Production setup requires **tinyasr model files** and a running **Ollama** instance. The daemon logs warnings and `/api/status` exposes `stt_ready`, `llm_ready`, and `degraded_mode` when regex fallback is used.

External calendar sync is reserved (`external_calendar`) for a later CalDAV/Google adapter implementing the same storage write path.

## Audio (Windows & Linux)

- **Microphone**: `cpal` default input device, mono downmix, resample to 16 kHz, energy-based VAD segments.
- **Meeting/system audio**: second capture stream targets OS loopback (WASAPI loopback on Windows; PulseAudio/PipeWire monitor source on Linux). The pipeline and `AudioSource::Meeting` tagging are in place; selecting the monitor device is the remaining platform-specific wiring.

## Security

- API binds to loopback by default (`127.0.0.1:9473`); config updates reject non-loopback bind addresses.
- A random localhost API token is stored in `{data_dir}/api_token`; mutating routes require `X-Naad-Token` or `Authorization: Bearer`.
- Sensitive read routes (timeline, config, tasks, events, summaries) require the token unless `enable_local_agents_api` is enabled.
- No telemetry flag defaults to `false`.
- Same-origin dashboard UI is served without CORS; there is no permissive cross-origin API.

## Packaging

- **Release bundles** (`packaging/build-release.sh`) ship `naad-daemon`, CLI, and UI under `resources/`.
- **First-run wizard** at `/setup.html` downloads speech models and guides Ollama setup (`/api/setup/*`).
- **`desktop/`** Tauri shell starts the daemon sidecar and exposes a system tray.

See [DOWNLOAD.md](DOWNLOAD.md) and [RELEASE.md](RELEASE.md).

## Roadmap (not in v0.1)

- Signed installers (msi/deb) from CI
- Speaker diarization + true dual-stream loopback auto-selection
- CalDAV / Google Calendar two-way sync
- Scheduled morning/evening jobs inside the daemon
- Local embedding index for richer "Ask Naad"