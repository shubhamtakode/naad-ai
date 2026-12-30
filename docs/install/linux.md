# Naad on Linux

## Prerequisites

| Requirement | Notes |
|-------------|--------|
| Rust stable (≥ 1.85) | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| Build tools | `build-essential` (gcc, make) on Debian/Ubuntu |
| ALSA dev headers | **Required** for microphone capture via `cpal` |

### Debian / Ubuntu

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev zstd
```

`zstd` is required by the [Ollama Linux install script](https://ollama.com/download) on recent bundles.

### Fedora / RHEL-like

```bash
sudo dnf install -y gcc make alsa-lib-devel zstd
```

### Arch

```bash
sudo pacman -S base-devel alsa-lib zstd
```

## Audio

- Naad captures the **default input device** (mono, resampled to 16 kHz).  
- List devices: `arecord -l`.  
- Test capture: `arecord -d 3 -f S16_LE -r 16000 /tmp/test.wav && aplay /tmp/test.wav`  
- **Meeting/system audio:** dual-stream tagging is in the pipeline; PipeWire/PulseAudio monitor source selection is still being wired. For v0.1, microphone capture is the primary path.

## Default data directory

`~/.local/share/naad` (unless `NAAD_DATA_DIR` is set).

## Build and run

From the repo root after [shared steps](../INSTALLATION.md):

```bash
cargo build --release -p naad-daemon -p naad-cli --features tinyasr
export NAAD_DATA_DIR="${NAAD_DATA_DIR:-$HOME/.local/share/naad}"
./target/release/naad-daemon
```

If Ollama was installed via the curl script but **systemd is not running** (containers, some CI VMs), start the API manually: `ollama serve` in a separate terminal or tmux session before `ollama pull`.

### Desktop notifications

Default notifier uses `notify-send` (package `libnotify-bin` on Debian/Ubuntu).

## Common Linux issues

| Symptom | Fix |
|---------|-----|
| `linking with cc failed` / `alsa` | Install `libasound2-dev` |
| No mic in Naad but browser works | Wrong default device; check PipeWire/Pulse default source |
| Permission denied on `/dev/snd` | Add user to `audio` group; re-login |

Return to [Installation guide](../INSTALLATION.md) for AI models and Ollama.