# Releasing Naad

This document is for maintainers cutting **public binaries**.

## Versioning

- Crate / app version: `workspace.package.version` in the repo root `Cargo.toml`.
- Git tag: `v0.1.0` (triggers `.github/workflows/release.yml`).

## What gets published

| Asset | Contents |
|-------|-----------|
| Linux `tar.gz` | `naad-daemon`, `naad` CLI, `resources/ui/`, `install.sh` |
| Windows `zip` | Same layout with `.exe` binaries |

Release builds use **`--features tinyasr`** so speech recognition is included.

Optional **`resources/models/`** can ship pre-downloaded speech files for fully offline installers (not in CI by default due to size).

## Local release bundle

```bash
chmod +x packaging/build-release.sh
NAAD_VERSION=0.1.0 ./packaging/build-release.sh
# → dist/naad-0.1.0-linux-x86_64.tar.gz (name varies by uname)
```

Requires: Rust stable, `libasound2-dev` on Linux.

## Cut a GitHub Release

```bash
git tag v0.1.0
git push origin v0.1.0
```

The workflow builds Linux + Windows artifacts and attaches them to the GitHub Release.

### Code signing (recommended before wide distribution)

- **Windows**: Authenticode sign `naad-daemon.exe` and the desktop installer to avoid SmartScreen warnings.
- **Linux**: optional GPG-signed checksums file alongside tarballs.

Store secrets in GitHub Actions (`WINDOWS_CERT_*`, etc.) and add signing steps to `release.yml` when ready.

## Naad Desktop (Tauri)

Directory: `desktop/`

The desktop app:

- Starts **`naad-daemon`** as a **sidecar** on launch.
- Provides a **system tray** (Open setup, Open dashboard, Quit).
- Opens **http://127.0.0.1:9473/setup.html** when onboarding is incomplete.

### Build desktop (maintainers)

Prerequisites: Node 20+, Rust, Linux: `libwebkit2gtk-4.1-dev` and Tauri deps (see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)).

```bash
# Build daemon first
cargo build --release --features tinyasr -p naad-daemon -p naad-cli

cd desktop
npm install
npm run tauri build
```

Installers land in `desktop/src-tauri/target/release/bundle/`.

## End-user docs

Point users to [DOWNLOAD.md](DOWNLOAD.md) — not this file.