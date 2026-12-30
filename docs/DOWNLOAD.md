# Download Naad (installers)

Product overview: **[naad-ai on GitHub Pages](https://shubhamtakode.github.io/naad-ai/)**

Naad is **local-first**: after install, a short **setup wizard** downloads speech models and helps you connect **Ollama**. No cloud account is required.

## Official releases

1. Open [GitHub Releases](https://github.com/shubhamtakode/naad-ai/releases) for your platform.
2. Download the latest **`naad-*-linux-x86_64.tar.gz`** or **`naad-*-windows-x64.zip`**.
3. Extract and run the installer script (Linux) or follow the `README` inside the bundle (Windows).

### Linux (quick)

```bash
tar -xzf naad-*-linux-x86_64.tar.gz
cd naad-*/
./install.sh
```

Then start the background service and open the app:

```bash
export NAAD_RESOURCE_DIR="$HOME/.local/share/naad-app/resources"
"$HOME/.local/share/naad-app/bin/naad-daemon" &
"$HOME/.local/share/naad-app/bin/naad" ui
```

Your browser opens **http://127.0.0.1:9473/setup.html** on first launch.

### Windows (quick)

1. Extract the zip (e.g. to `C:\Program Files\Naad`).
2. Open the `naad-*/` folder inside the zip.
3. Run `bin\naad-daemon.exe` once (installer shortcuts are coming in the desktop app).
4. Run `bin\naad.exe ui` to open the setup wizard.

Set **NAAD_RESOURCE_DIR** to the `resources` folder next to `bin` if you move the install.

## First-run wizard

| Step | What happens |
|------|----------------|
| Speech pack | Downloads tinyasr models into your data folder (~40 MB) |
| Ollama | Optional `ollama pull llama3.2` if Ollama is installed |
| Finish | Opens the main dashboard |

Install Ollama from [ollama.com/download](https://ollama.com/download) if you want automatic task and event extraction.

## Desktop app (tray)

The **Naad Desktop** shell (Tauri) bundles the daemon and adds a system tray icon. Build from source: see [RELEASE.md](RELEASE.md#naad-desktop-tauri).

## Developers

To build from source instead of using a release bundle, see [INSTALLATION.md](INSTALLATION.md).