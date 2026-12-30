# Installing Naad

> **Installing for daily use?** Prefer [DOWNLOAD.md](DOWNLOAD.md) (release bundle + setup wizard). This guide is for **building from source**.

Naad is a **local-first** ambient assistant. For the intended product experience you need **two local AI components**:

1. **Speech-to-text (tinyasr)** — on-device transcription  
2. **LLM (Ollama)** — structured extraction of tasks, reminders, and events from transcripts  

This guide walks through install end-to-end. Platform-specific prerequisites and audio notes are in:

- [Linux install](install/linux.md)
- [Windows install](install/windows.md)

## What you will install

| Piece | Purpose | Required? |
|-------|---------|-------------|
| Rust toolchain | Build `naad-daemon` and `naad` CLI | Yes |
| tinyasr `.tzf` model + `silero_vad.onnx` | Real speech recognition | Yes (default `stt = "tinyasr"`) |
| [Ollama](https://ollama.com) + a chat model | Task/event/reminder extraction | Yes (default `llm = "ollama"`) |
| System audio dev libs (Linux) | Microphone capture | Linux only |

The dev-only `local_echo` STT and `heuristic` LLM paths exist for testing but **do not** replace AI models for normal use.

---

## Step 1 — Get the source

```bash
git clone https://github.com/shubhamtakode/naad-ai.git
cd naad-ai
```

Install Rust if needed: [https://rustup.rs](https://rustup.rs) (stable, ≥ 1.85).

Follow **[Linux](install/linux.md)** or **[Windows](install/windows.md)** for OS packages, then continue here.

---

## Step 2 — Download speech models (tinyasr)

Naad links the [tinyasr](https://github.com/dkaraush/tinyasr) crate in-process. You supply model files on disk.

### 2a. Create a models directory

Naad resolves **relative** model paths under your data directory (`NAAD_DATA_DIR`), not the repo checkout. Create `models/` there:

```bash
export NAAD_DATA_DIR="${NAAD_DATA_DIR:-$HOME/.local/share/naad}"   # Linux
# Windows (PowerShell): $env:NAAD_DATA_DIR = "$env:LOCALAPPDATA\naad"
mkdir -p "$NAAD_DATA_DIR/models"
```

On Windows use `New-Item -ItemType Directory -Force -Path "$env:NAAD_DATA_DIR\models"` (or absolute paths in `config.toml`).

### 2b. Language model (`.tzf`)

1. Open [HuggingFace TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) or the [tinyasr repo `models/`](https://github.com/dkaraush/tinyasr/tree/master/models).  
2. Download a language pack, e.g. `en-ru-uk.tzf.gz` (on HuggingFace these files live under the repo’s **`models/`** directory, not the repo root).  
3. **Gunzip** to a plain `.tzf` (the library does not read `.gz` via `load_file`):

   ```bash
   curl -fsSL -L -o "$NAAD_DATA_DIR/models/en-ru-uk.tzf.gz" \
     "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-ru-uk.tzf.gz"
   gunzip -f "$NAAD_DATA_DIR/models/en-ru-uk.tzf.gz"
   ```

   Or download manually, gunzip, and place `en-ru-uk.tzf` in `$NAAD_DATA_DIR/models/`.

   On Windows, use 7-Zip or `wsl gunzip` and put the file under `%NAAD_DATA_DIR%\models\`.

### 2c. Silero VAD (`silero_vad.onnx`)

1. Use **`silero_vad.onnx.gz`** from the same [TinyASR HuggingFace `models/`](https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models) tree (matches what tinyasr ships), or obtain Silero VAD ONNX (v5 or v6) from [snakers4/silero-vad](https://github.com/snakers4/silero-vad).  
2. Gunzip if needed and place the file at `$NAAD_DATA_DIR/models/silero_vad.onnx`:

   ```bash
   curl -fsSL -L -o "$NAAD_DATA_DIR/models/silero_vad.onnx.gz" \
     "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz"
   gunzip -f "$NAAD_DATA_DIR/models/silero_vad.onnx.gz"
   ```

Details and alternatives: [TINYASR.md](TINYASR.md).

---

## Step 3 — Install and configure Ollama

1. Install Ollama from [https://ollama.com/download](https://ollama.com/download) (Linux, Windows, macOS).  
2. Start the Ollama service (installer usually does this; on Linux: `systemctl --user enable --now ollama` if applicable).  
3. Pull a recommended model (matches default config):

   ```bash
   ollama pull llama3.2
   ```

4. Verify:

   ```bash
   curl -s http://127.0.0.1:11434/api/tags
   ```

   You should see JSON listing models including `llama3.2`.

Naad calls `http://127.0.0.1:11434/api/generate` with `providers.ollama_model` (default `llama3.2`). Change the model in `config.toml` if you use another tag.

---

## Step 4 — Build Naad

```bash
cargo build --release -p naad-daemon -p naad-cli --features tinyasr
```

The workspace `default-members` list is only `naad-cli`, so a plain `cargo build --release` does not build `naad-daemon` or enable tinyasr (see [TINYASR.md](TINYASR.md)). First build with tinyasr compiles Zipformer/ONNX dependencies; expect a few minutes.

Binaries:

- `target/release/naad-daemon` — API + web UI  
- `target/release/naad` — CLI  

---

## Step 5 — Data directory and configuration

### 5a. Choose a data directory

```bash
export NAAD_DATA_DIR="${NAAD_DATA_DIR:-$HOME/.local/share/naad}"   # Linux — same as Step 2a if you already set it
# Windows (PowerShell): $env:NAAD_DATA_DIR = "$env:LOCALAPPDATA\naad"
mkdir -p "$NAAD_DATA_DIR"
```

On first run, Naad creates `config.toml` here if missing (defaults: `stt = "tinyasr"`, `llm = "ollama"`).

### 5b. Edit `config.toml`

Copy the example and adjust **absolute or correct relative paths** to your models:

```bash
cp config.example.toml "$NAAD_DATA_DIR/config.toml"
# Edit model paths — use absolute paths or paths relative to NAAD_DATA_DIR (e.g. models/en-ru-uk.tzf after mkdir $NAAD_DATA_DIR/models)
```

Minimum `[providers]` section:

```toml
[providers]
stt = "tinyasr"
stt_tinyasr_model = "models/en-ru-uk.tzf"      # relative to NAAD_DATA_DIR (Step 2)
stt_tinyasr_vad = "models/silero_vad.onnx"
stt_tinyasr_lang = "en"

llm = "ollama"
ollama_base_url = "http://127.0.0.1:11434"
ollama_model = "llama3.2"
```

You can use absolute paths instead; relative paths are always resolved under `NAAD_DATA_DIR`, not the daemon’s working directory.

Show config path anytime:

```bash
./target/release/naad config show
```

---

## Step 6 — First run: verify provider health

### 6a. Start the daemon

```bash
export NAAD_DATA_DIR=...   # if not already set
./target/release/naad-daemon
```

Watch logs on startup:

- **Success:** `local AI providers ready` with `stt=tinyasr`, `llm=ollama`  
- **Warnings:** missing model files, Ollama unreachable — fix before relying on extraction quality  

### 6b. Check HTTP status

```bash
curl -s http://127.0.0.1:9473/api/status | jq
```

Important fields:

| Field | Meaning |
|-------|---------|
| `stt_ready` | tinyasr models loaded |
| `llm_ready` | Ollama HTTP reachable |
| `degraded_mode` | Regex fallback used or LLM offline |
| `warnings` | Human-readable hints |

### 6c. Open the dashboard

Visit [http://127.0.0.1:9473/](http://127.0.0.1:9473/) or:

```bash
./target/release/naad ui --no-spawn
```

The banner reflects AI status (ready, limited, or degraded).

---

## Step 7 — Enable listening

**Dashboard:** click **Listen**.

**CLI:**

```bash
./target/release/naad listen start
./target/release/naad status
```

If `stt_ready` is false, listen **fails** with a message pointing to model setup (unless you explicitly set `stt = "local_echo"` for dev).

Speak a short phrase that includes a task, e.g. “Remind me to email Alex tomorrow at 3pm.” After VAD ends the segment, check:

- **Timeline** — transcript text from tinyasr (not a “voice captured locally” stub)  
- **Tasks / Calendar** — items from LLM extraction  

---

## Troubleshooting

### No microphone / no audio segments

- **Linux:** install `libasound2-dev`, check `arecord -l`, grant mic permission. See [install/linux.md](install/linux.md).  
- **Windows:** Settings → Privacy → Microphone → allow desktop apps. See [install/windows.md](install/windows.md).  
- Confirm `listen_mic = true` in `config.toml`.

### `stt_ready: false` / transcription errors

- Confirm both files exist: `.tzf` and `silero_vad.onnx`.  
- Paths in `config.toml` must match where files live.  
- `.tzf` must be **gunzipped** (not `.tzf.gz`).  
- `stt_tinyasr_lang` must match a language in the pack (e.g. `en`).  
- Daemon logs: `tinyasr model or VAD file missing`.

### `llm_ready: false` / `degraded_mode: true`

- Start Ollama; run `ollama pull llama3.2`.  
- Test: `curl http://127.0.0.1:11434/api/tags`.  
- Firewall: allow loopback to port 11434.  
- After fixing Ollama, restart daemon or `POST /api/config` with unchanged config to refresh status.

### Transcripts OK but no tasks/events

- Check `degraded_mode` in `/api/status`.  
- If true, Ollama failed or returned invalid JSON; logs show `LLM extraction failed` or `LLM JSON parse failed`.  
- Try a smaller/simpler utterance; ensure model supports JSON-style instructions (`llama3.2` recommended).

### `local_echo` / heuristic accidentally enabled

- Set `stt = "tinyasr"` and `llm = "ollama"` in `config.toml`.  
- Do not use `local_echo` except for capture pipeline dev tests.

---

## Next steps

- Architecture overview: [ARCHITECTURE.md](ARCHITECTURE.md)  
- tinyasr details: [TINYASR.md](TINYASR.md)  
- CLI: `naad ask`, `naad summary --kind evening`, `naad export`