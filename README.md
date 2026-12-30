# Naad

**Naad** is a cross-platform (Windows and Linux), **local-first** personal AI assistant: an ambient second brain that captures voice and meeting audio, extracts tasks and calendar hints, generates daily summaries, and answers questions over your transcripts—**offline by default**, with opt-in cloud STT/LLM later.

## Architecture (short)

| Component | Role |
|-----------|------|
| `naad-daemon` | Background service, localhost API, capture orchestration |
| `naad` CLI | Full parity: listen, ask, summaries, export, daemon control |
| `ui/` | Static dashboard served by the daemon |
| `naad-core` | SQLite + FTS memory, TOML config, human-readable export |
| `naad-providers` | Pluggable STT, LLM, notifications |
| `naad-audio` | Mic capture, VAD segmentation, WAV storage |
| `naad-extract` | Heuristic extraction + daily summaries + Ask Naad |

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for diagrams and roadmap. Contributors: [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) (optional code-graph / MCP setup for token-efficient agent edits).

## Quick start

**Requirements:** Rust stable (≥ 1.85), Linux: `libasound2-dev` for microphone capture.

```bash
cargo build --release
export NAAD_DATA_DIR="${NAAD_DATA_DIR:-/tmp/naad-dev}"

# Terminal 1 — API + UI
./target/release/naad-daemon

# Terminal 2 — open dashboard (or visit http://127.0.0.1:9473/)
./target/release/naad ui --no-spawn
```

### CLI examples

```bash
naad listen start          # start mic capture + pipeline
naad listen pause
naad status
naad ask "Q3 budget"
naad summary --kind evening
naad export
naad config show
```

## Default providers (100% local)

- **STT:** `local_echo` — confirms capture duration; set `providers.stt = "whisper_cli"` and paths for whisper.cpp.
- **LLM:** `heuristic` — template summaries + regex extraction; set `providers.llm = "ollama"` for local Ollama.
- **Notifications:** `desktop` (`notify-send` on Linux).

Edit `config.toml` in your data directory (see `naad config show` for path).

## Privacy

- API binds to **127.0.0.1:9473** by default.
- **No telemetry** unless explicitly enabled.
- Delete recent audio via dashboard API or `POST /api/privacy/delete-recent`.

## What’s next

- Tauri system-tray shell (same API)
- WASAPI / PipeWire loopback for true meeting dual-stream
- CalDAV / external task sync adapters
- Scheduled morning/evening jobs inside the daemon

## License

Apache-2.0 — see [LICENSE](LICENSE).