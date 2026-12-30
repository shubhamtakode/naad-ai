# tinyasr STT integration

Naad can use [tinyasr](https://github.com/dkaraush/tinyasr) as an on-device speech-to-text provider (`providers.stt = "tinyasr"`).

## What tinyasr is

- **Rust library** (Apache-2.0) with optional C API — not a standalone CLI.
- **Quantized Zipformer** models (~30–38 MiB per language pack) plus **Silero VAD** (`silero_vad.onnx`).
- **CPU inference** with SIMD on x86_64 and ARM; no GPU required.
- **Mono 16 kHz float** audio — matches Naad capture defaults.
- **75+ languages**; each recognition run uses **one** language code (use [tinylid](https://github.com/dkaraush/tinyasr) in-app later for auto-detect).

Naad links tinyasr as a **git dependency** and calls `tinyasr::Transcription` in-process (no subprocess). If model files are missing or fail to load, behavior matches `local_echo` with a warning.

## User setup

1. **Download models** from [HuggingFace TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) or clone [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) and use files under `models/`.
2. **Gunzip** the `.tzf.gz` file for your language pack to a plain `.tzf` (the library does not read `.gz` directly via `load_file`).
3. **Silero VAD**: obtain `silero_vad.onnx` (v5 or v6) — for example from the [Silero VAD repo](https://github.com/snakers4/silero-vad) — and point `stt_tinyasr_vad` at it.
4. Configure `config.toml`:

```toml
[providers]
stt = "tinyasr"
stt_tinyasr_model = "/path/to/en-ru-uk.tzf"
stt_tinyasr_vad = "/path/to/silero_vad.onnx"
stt_tinyasr_lang = "en"          # must match a language in the .tzf pack
# stt_tinyasr_beam = 4           # optional, 1 = greedy
# stt_tinyasr_threads = 4        # optional parallelism
```

5. Rebuild Naad (`cargo build --release`). First build compiles tinyasr (~1–2 minutes).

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