mod clipboard;
mod commands;
mod config;
mod db;

use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

use commands::AppConfig;
use config::Config;
use db::Db;

/// Remembers the last time the panel was shown. macOS can emit `Focused(false)`
/// right after `show()` when an `LSUIElement` app fails to become key, which
/// would otherwise hide the panel instantly.
#[derive(Default)]
pub struct PanelGuard(pub Arc<Mutex<Option<Instant>>>);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        toggle_panel(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app data dir: {e}"))?;
            std::fs::create_dir_all(&data_dir)
                .map_err(|e| format!("failed to create data dir: {e}"))?;

            let db = Db::open(data_dir.join("clippy.db"))?;
            db.init()?;

            let config = {
                let get = |k: &str| db.get_setting(k).ok().flatten();
                Config::from_settings(get)
            };
            let config = Arc::new(RwLock::new(config));
            app.manage(db.clone());
            app.manage(AppConfig(config.clone()));
            app.manage(PanelGuard::default());
            app.manage(clipboard::SuppressedHash::default());

            // Enforce retention / storage budgets on startup.
            let snapshot = config.read().unwrap().clone();
            if let Err(e) = db.cleanup(&snapshot) {
                log::warn!("startup cleanup failed: {e}");
            }

            let handle = app.handle().clone();
            let hotkey = config.read().unwrap().hotkey.clone();
            if let Err(e) = commands::register_hotkey(&handle, &hotkey) {
                log::warn!("failed to register hotkey {hotkey}: {e}");
            }

            setup_tray(app.handle())?;

            let suppressed = app.state::<clipboard::SuppressedHash>().0.clone();
            clipboard::spawn_clipboard_monitor(handle.clone(), db.clone(), config.clone(), suppressed);

            // Periodic budget enforcement (every 5 minutes).
            let cfg = config.clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(300));
                loop {
                    ticker.tick().await;
                    let snapshot = cfg.read().unwrap().clone();
                    if let Err(e) = db.cleanup(&snapshot) {
                        log::warn!("periodic cleanup failed: {e}");
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_items,
            commands::get_item,
            commands::get_item_image,
            commands::delete_item,
            commands::delete_all,
            commands::cleanup_old_items,
            commands::copy_to_clipboard,
            commands::get_settings,
            commands::update_settings,
            commands::hide_window,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(false) = event {
                // Ignore a focus loss within 400ms of showing the panel: macOS
                // can report it spuriously while an LSUIElement app comes up.
                let guard = window.app_handle().state::<PanelGuard>();
                let suppressed = guard
                    .0
                    .lock()
                    .unwrap()
                    .map(|t| t.elapsed() < Duration::from_millis(400))
                    .unwrap_or(false);
                if !suppressed {
                    let _ = window.hide();
                    #[cfg(target_os = "macos")]
                    restore_accessory(window.app_handle());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running clippy");
}

/// Menu-bar (tray) icon for the LSUIElement app: left-click toggles the
/// panel, right-click shows a menu (toggle / quit).
fn setup_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let toggle = MenuItem::with_id(app, "toggle", "显示/隐藏面板", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Clippy", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &quit])?;

    TrayIconBuilder::new()
        .icon(app.default_window_icon().cloned().ok_or("no default window icon")?)
        .tooltip("Clippy 剪贴板历史")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => toggle_panel(app),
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
                toggle_panel(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn toggle_panel(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            #[cfg(target_os = "macos")]
            restore_accessory(app);
        } else if let Err(e) = show_panel(app, &win) {
            log::warn!("failed to show panel: {e}");
        }
    }
}

/// On macOS an `LSUIElement` app cannot take key focus while its activation
/// policy is `Accessory`. Switch to `Regular` while the panel is shown so the
/// search box gets keyboard focus and click-away fires `Focused(false)`;
/// switch back when it hides so no Dock icon lingers.
#[cfg(target_os = "macos")]
fn restore_accessory(_app: &AppHandle) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let mtm = MainThreadMarker::new().expect("restore_accessory must run on the main thread");
    NSApplication::sharedApplication(mtm)
        .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

/// Switch the LSUIElement app to a regular (Dock-visible, activatable) app and
/// make it the active application so the panel window can take key focus.
///
/// tauri's `set_activation_policy` is delivered as an event-loop message and
/// would only take effect on the next loop iteration — too late. The policy
/// must be set synchronously here (verified: the app's policy does change to
/// Regular), then the app activated. `activateIgnoringOtherApps` is used
/// because `activate` (macOS 14+ cooperative activation) silently no-ops when
/// another app is frontmost and there is no pending activation yield.
#[cfg(target_os = "macos")]
fn activate_app() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    let mtm = MainThreadMarker::new().expect("activate_app must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

/// Position the panel near the cursor, clamped to the cursor's monitor, then
/// show it. On macOS the order matters: `set_position` is ignored while a
/// window is hidden, so the window must be shown before it is moved.
fn show_panel(app: &AppHandle, win: &WebviewWindow) -> Result<(), String> {
    let guard = app.state::<PanelGuard>();
    *guard.0.lock().unwrap() = Some(Instant::now());

    let cursor = app.cursor_position().map_err(|e| e.to_string())?;
    let win_size = win.outer_size().map_err(|e| e.to_string())?;
    let mut x = cursor.x;
    let mut y = cursor.y;

    if let Ok(Some(monitor)) = win.current_monitor() {
        let area = monitor.work_area();
        let mx = area.position.x as f64;
        let my = area.position.y as f64;
        let max_x = mx + area.size.width as f64 - win_size.width as f64;
        let max_y = my + area.size.height as f64 - win_size.height as f64;
        x = x.clamp(mx, max_x.max(mx));
        y = y.clamp(my, max_y.max(my));
    }

    let pos = PhysicalPosition::new(x.round() as i32, y.round() as i32);

    #[cfg(target_os = "macos")]
    {
        activate_app();
        let _ = win.set_visible_on_all_workspaces(true);
        let _ = win.show();
        let _ = win.set_position(pos);
        let _ = win.set_focus();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = win.set_position(pos);
        let _ = win.show();
        let _ = win.set_focus();
    }

    let _ = win.emit("panel-shown", ());
    Ok(())
}
