#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;
use std::time::Duration;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, RunEvent, WebviewUrl,
};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

const DASHBOARD: &str = "http://127.0.0.1:9473/";
const SETUP: &str = "http://127.0.0.1:9473/setup.html";

struct DaemonChild(Mutex<Option<CommandChild>>);

impl Drop for DaemonChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.lock().ok().and_then(|mut g| g.take()) {
            let _ = child.kill();
        }
    }
}

fn resource_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
  app.path().resource_dir().ok()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let mut sidecar = app
                .shell()
                .sidecar("naad-daemon")
                .expect("naad-daemon sidecar not bundled; run desktop/scripts/prepare-sidecar.sh");
            if let Some(res) = resource_dir(app.handle()) {
                sidecar = sidecar.env("NAAD_RESOURCE_DIR", res);
            }
            let (mut rx, child) = sidecar.spawn().expect("start naad-daemon");
            app.manage(DaemonChild(Mutex::new(Some(child))));
            tauri::async_runtime::spawn(async move {
                while let Some(event) = rx.recv().await {
                    if let CommandEvent::Error(e) = event {
                        eprintln!("naad-daemon sidecar error: {e}");
                        break;
                    }
                }
            });
            wait_for_health();

            let open_dashboard =
                MenuItem::with_id(app, "open_dashboard", "Open dashboard", true, None::<&str>)?;
            let open_setup = MenuItem::with_id(app, "open_setup", "Setup wizard", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_dashboard, &open_setup, &quit])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Naad")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open_dashboard" => open_window(app, DASHBOARD, "Naad"),
                    "open_setup" => open_window(app, SETUP, "Naad setup"),
                    "quit" => {
                        if let Some(state) = app.try_state::<DaemonChild>() {
                            if let Ok(mut guard) = state.0.lock() {
                                if let Some(child) = guard.take() {
                                    let _ = child.kill();
                                }
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        open_window(&app, DASHBOARD, "Naad");
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_event(|app, event| {
            if matches!(event, RunEvent::Exit) {
                if let Some(state) = app.try_state::<DaemonChild>() {
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some(child) = guard.take() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn wait_for_health() {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .build();
    if let Ok(client) = client {
        for _ in 0..40 {
            if client
                .get("http://127.0.0.1:9473/api/health")
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false)
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

fn open_window(app: &tauri::AppHandle, url: &str, title: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(title);
        let _ = w.navigate(WebviewUrl::External(url.parse().expect("url")));
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _window = tauri::WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse().unwrap()))
        .title(title)
        .inner_size(960.0, 720.0)
        .build();
}