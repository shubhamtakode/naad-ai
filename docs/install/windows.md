# Naad on Windows

## Prerequisites

| Requirement | Notes |
|-------------|--------|
| Rust stable (≥ 1.85) | Install from [https://rustup.rs](https://rustup.rs); use **x64 MSVC** toolchain |
| Visual Studio Build Tools | C++ workload (for native deps); rustup installer can prompt to install |
| Git | [https://git-scm.com/download/win](https://git-scm.com/download/win) |

Naad targets **Windows and Linux** parity for the daemon, CLI, and localhost UI.

## Audio

- Microphone uses **WASAPI** via `cpal` (default input device).  
- Allow mic access: **Settings → Privacy & security → Microphone →** enable for desktop apps.  
- **Meeting/system loopback:** pipeline supports `AudioSource::Meeting`; WASAPI loopback device selection is the remaining platform wiring. v0.1 is strongest on **mic** capture.

## Default data directory

`%LOCALAPPDATA%\naad` (unless `NAAD_DATA_DIR` is set).

Example (PowerShell):

```powershell
$env:NAAD_DATA_DIR = "$env:LOCALAPPDATA\naad"
New-Item -ItemType Directory -Force -Path $env:NAAD_DATA_DIR
```

## Build and run

From the repo root in **Developer PowerShell** or cmd, after [shared install steps](../INSTALLATION.md):

```powershell
cargo build --release -p naad-daemon -p naad-cli --features tinyasr
$env:NAAD_DATA_DIR = "$env:LOCALAPPDATA\naad"
.\target\release\naad-daemon.exe
```

Open the dashboard: [http://127.0.0.1:9473/](http://127.0.0.1:9473/)

CLI examples:

```powershell
.\target\release\naad.exe listen start
.\target\release\naad.exe status
```

## Model files on Windows

- Create `models\` and place gunzipped `.tzf` + `silero_vad.onnx`.  
- Use **forward slashes or escaped backslashes** in `config.toml`, or absolute paths like `C:/Users/you/naad-models/en-ru-uk.tzf`.  
- Gunzip: 7-Zip, or WSL: `wsl gunzip -k en-ru-uk.tzf.gz`.

## Ollama on Windows

1. Download installer from [https://ollama.com/download](https://ollama.com/download).  
2. In PowerShell: `ollama pull llama3.2`  
3. Verify: `curl http://127.0.0.1:11434/api/tags`

## Common Windows issues

| Symptom | Fix |
|---------|-----|
| `LINK : fatal error` / MSVC not found | Install “Desktop development with C++” in Visual Studio Build Tools |
| Mic never activates | Windows privacy settings; exclusive mode in Sound control panel |
| Ollama `llm_ready: false` | Start Ollama from system tray; check firewall for localhost |
| Paths in config ignored | Use absolute paths; start daemon from a consistent cwd |

Return to [Installation guide](../INSTALLATION.md) for full AI setup and troubleshooting.