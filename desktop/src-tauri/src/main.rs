#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewUrl,
};
use tauri_plugin_shell::ShellExt;

const DASHBOARD: &str = "http://127.0.0.1:9473/";
const SETUP: &str = "http://127.0.0.1:9473/setup.html";

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let sidecar = app
                .shell()
                .sidecar("naad-daemon")
                .expect("naad-daemon sidecar not bundled");
            let (_rx, child) = sidecar.spawn().expect("start naad-daemon");
            app.manage(DaemonChild(child));

            let open_dashboard = MenuItem::with_id(app, "open_dashboard", "Open dashboard", true, None::<&str>)?;
            let open_setup = MenuItem::with_id(app, "open_setup", "Setup wizard", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_dashboard, &open_setup, &quit])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Naad")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open_dashboard" => open_window(app, DASHBOARD, "Naad"),
                    "open_setup" => open_window(app, SETUP, "Naad setup"),
                    "quit" => app.exit(0),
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
        .invoke_handler(tauri::generate_handler![])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

struct DaemonChild(tauri_plugin_shell::process::CommandChild);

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