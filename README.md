# Naad

**Website:** [shubhamtakode.github.io/naad-ai](https://shubhamtakode.github.io/naad-ai/) (GitHub Pages)

<p align="center"><img src="brand/logo-mark.svg" width="96" height="96" alt="Naad logo" /></p>

**Naad** is a cross-platform (Windows and Linux), **local-first** personal AI assistant: an ambient second brain that captures voice and meeting audio, transcribes with on-device models, extracts tasks and calendar hints via a local LLM, generates daily summaries, and answers questions over your transcripts.

## Architecture (short)

| Component | Role |
|-----------|------|
| `naad-daemon` | Background service, localhost API, capture orchestration |
| `naad` CLI | Full parity: listen, ask, summaries, export, daemon control |
| `ui/` | Static dashboard served by the daemon |
| `naad-core` | SQLite + FTS memory, TOML config, human-readable export |
| `naad-providers` | Pluggable STT, LLM, notifications |
| `naad-audio` | Mic capture, VAD segmentation, WAV storage |
| `naad-extract` | LLM structured extraction + daily summaries + Ask Naad |

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for diagrams and roadmap. Contributors: [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) (optional code-graph / MCP setup for token-efficient agent edits).

## Download (end users)

Use **[docs/DOWNLOAD.md](docs/DOWNLOAD.md)** for release bundles and the built-in **setup wizard** (speech models + Ollama). No Rust toolchain required.

## Install from source (developers)

Naad expects **local AI models** for production use:

- **STT:** [tinyasr](docs/TINYASR.md) (`.tzf` + `silero_vad.onnx`)
- **LLM:** [Ollama](https://ollama.com) (default model `llama3.2`)

**Step-by-step guides:**

- [docs/INSTALLATION.md](docs/INSTALLATION.md) — full walkthrough (models, config, health checks, listen)
- [docs/install/linux.md](docs/install/linux.md) — Linux prerequisites (`libasound2-dev`, etc.)
- [docs/install/windows.md](docs/install/windows.md) — Windows toolchain and audio notes

## Quick start (after models are installed)

```bash
cargo build --release
export NAAD_DATA_DIR="${NAAD_DATA_DIR:-$HOME/.local/share/naad}"
# Edit $NAAD_DATA_DIR/config.toml — see config.example.toml

./target/release/naad-daemon
./target/release/naad ui --no-spawn   # http://127.0.0.1:9473/
```

Verify AI stack: `curl -s http://127.0.0.1:9473/api/status` (`stt_ready`, `llm_ready`, `degraded_mode`).

### CLI examples

```bash
naad listen start
naad status
naad ask "Q3 budget"
naad summary --kind evening
naad export
naad config show
```

## Default providers

| Provider | Default | Role |
|----------|---------|------|
| `stt` | `tinyasr` | On-device transcription (build with `--features tinyasr`; see [docs/TINYASR.md](docs/TINYASR.md)) |
| `llm` | `ollama` | JSON extraction + summaries |
| `notifier` | `desktop` | `notify-send` on Linux |

`local_echo` and `heuristic` are **dev-only** fallbacks; see [INSTALLATION.md](docs/INSTALLATION.md).

## Privacy

- API binds to **127.0.0.1:9473** by default.
- On first daemon start, Naad writes a random **API token** to `{data_dir}/api_token`. Mutating API routes require `X-Naad-Token` or `Authorization: Bearer <token>`. The dashboard reads the token from `GET /api/status` (loopback only). Sensitive read routes (timeline, config, tasks, …) also require the token unless `enable_local_agents_api = true` in config.
- **No telemetry** unless explicitly enabled.
- Delete recent audio via dashboard API or `POST /api/privacy/delete-recent`.

## What’s next

- Tauri system-tray shell (same API)
- WASAPI / PipeWire loopback for true meeting dual-stream
- CalDAV / external task sync adapters
- Scheduled morning/evening jobs inside the daemon

## License

Apache-2.0 — see [LICENSE](LICENSE).