# tinyasr STT integration

Naad can use [tinyasr](https://github.com/dkaraush/tinyasr) as an on-device speech-to-text provider (`providers.stt = "tinyasr"`).

## What tinyasr is

- **Rust library** (Apache-2.0) with optional C API — not a standalone CLI.
- **Quantized Zipformer** models (~30–38 MiB per language pack) plus **Silero VAD** (`silero_vad.onnx`).
- **CPU inference** with SIMD on x86_64 and ARM; no GPU required.
- **Mono 16 kHz float** audio — matches Naad capture defaults.
- **75+ languages**; each recognition run uses **one** language code (use [tinylid](https://github.com/dkaraush/tinyasr) in-app later for auto-detect).

Naad links tinyasr **only when built with the `tinyasr` Cargo feature** and calls `tinyasr::Transcription` in-process (no subprocess). **Default `providers.stt` is `tinyasr`.** Missing paths, a failed load, or a build without the feature surfaces as `stt_ready: false` on `/api/status` and **errors from transcription** (no silent echo placeholder). Listen start fails until models are installed — see [INSTALLATION.md](INSTALLATION.md).

## Build

```bash
cargo build --release -p naad-daemon -p naad-cli --features tinyasr
```

The workspace `default-members` is only `naad-cli`; build the daemon and CLI packages explicitly with `--features tinyasr` so production STT is available without compiling tinyasr for every workspace crate.

## User setup

1. **Download models** from [HuggingFace TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) or clone [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) and use files under `models/`.
2. **Gunzip** the `.tzf.gz` recognizer pack for your languages to a plain `.tzf` (`load_file` does not read `.gz`).
3. **Gunzip** `models/silero_vad.onnx.gz` from the same tinyasr/HuggingFace tree to `silero_vad.onnx` (use this file — not a random export from elsewhere).
4. Configure **absolute paths** in `config.toml`:

```toml
[providers]
stt = "tinyasr"
stt_tinyasr_model = "/path/to/en-ru-uk.tzf"
stt_tinyasr_vad = "/path/to/silero_vad.onnx"
stt_tinyasr_lang = "en"          # must match a language in the .tzf pack
# stt_tinyasr_beam = 4           # optional, 1 = greedy
# stt_tinyasr_threads = 4        # optional parallelism
```

5. Rebuild with `--features tinyasr` and confirm `GET /api/status` shows `"stt_ready": true`.

Full install walkthrough (Ollama, config, health checks): [INSTALLATION.md](INSTALLATION.md).

## Alternatives considered

| Approach | Verdict |
|----------|---------|
| crates.io | Not published yet (v0.1.0 on GitHub only). |
| Subprocess CLI | No official binary; whisper-style wrapper would duplicate the Rust API. |
| FFI / static C API | Supported upstream but adds link complexity without benefit over the Rust crate. |

## Future work

- Optional **tinylid** wiring when `stt_tinyasr_lang` is unset.
- **Streaming** `tinyasr::Session` for partial transcripts before segment VAD ends.
- Pin models in user data dir with a `naad models fetch tinyasr` helper.