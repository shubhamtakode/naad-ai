# Naad (`naad-ai`) — agent / contributor map

Use this map before broad repo scans. Prefer **targeted search**, **code graph MCP tools**, and **small reads** over loading whole crates.

Full architecture: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Contributor setup (code graph, indexing): [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).

## Workspace layout (Rust)

| Crate | Path | Responsibility |
|-------|------|----------------|
| `naad-daemon` | `crates/naad-daemon/` | Loopback HTTP API (`127.0.0.1:9473`), static `ui/dist`, orchestrates pipeline |
| `naad-pipeline` | `crates/naad-pipeline/` | Listen/pause lifecycle, capture → segment → STT → extract → store |
| `naad-audio` | `crates/naad-audio/` | Mic capture (`cpal`), VAD, WAV; meeting loopback hook (stub) |
| `naad-providers` | `crates/naad-providers/` | Provider registry; **STT** (`stt.rs`), **LLM** (`llm.rs`), notifier |
| `naad-extract` | `crates/naad-extract/` | Heuristic extraction, memory, daily summaries |
| `naad-core` | `crates/naad-core/` | SQLite + FTS, `config.toml`, models, export |
| `naad` (CLI) | `crates/naad-cli/` | CLI peer to daemon API |

Root: `Cargo.toml` (workspace), `config.example.toml`, `rust-toolchain.toml`.

## Where to change what

| Task | Start here |
|------|------------|
| API routes / HTTP | `crates/naad-daemon/src/api.rs`, `main.rs` |
| Listen pipeline / segments | `crates/naad-pipeline/src/runtime.rs`, `segment_processor.rs` |
| Microphone / VAD / WAV | `crates/naad-audio/src/` |
| STT providers (`local_echo`, `whisper_cli`, …) | `crates/naad-providers/src/stt.rs`, registry in `registry.rs` |
| LLM / notifier plugins | `crates/naad-providers/src/llm.rs`, `notifier.rs` |
| Tasks / events / reminders / Q&A | `crates/naad-extract/src/extract.rs`, `memory.rs`, `summarize.rs` |
| DB schema / FTS / config | `crates/naad-core/src/store.rs`, `config.rs`, `models.rs` |
| Web dashboard | `ui/dist/` (`index.html`, `app.js`, `styles.css` — hand-written source served by daemon) |

## Data & config (runtime, not in repo)

User data dir: `~/.local/share/naad` (Linux) or `%LOCALAPPDATA%/naad` (Windows) — `config.toml`, `naad.db`, `audio/*.wav`. See ARCHITECTURE.md.

## Token-efficient habits

1. **Code graph first** — If [Code Review Graph](https://github.com/tirth8205/code-review-graph) is enabled, use MCP tools (`query_graph_tool`, `get_impact_radius_tool`, `get_review_context_tool`) before opening many files.
2. **Crate-scoped grep** — Search within one `crates/naad-*` directory; avoid workspace-wide dumps of `target/`.
3. **Skip generated & heavy paths** — Respect `.cursorignore` and `.code-review-graphignore` (`target/`, `*.wav`, models, graph DB).
4. **Edit boundaries** — Pipeline changes rarely need full daemon UI reads; STT work stays in `naad-providers` + pipeline segment hook.

## Build (reference)

```bash
cargo build -p naad-daemon
cargo run -p naad-cli -- --help
```

Linux mic capture may need `libasound2-dev` (see README).