use std::sync::{Arc, RwLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::clipboard::{observed_hash, png_to_rgba, SuppressedHash};
use crate::config::Config;
use crate::db::{ClipboardItem, Db, CONTENT_HTML, CONTENT_IMAGE, CONTENT_LINK, CONTENT_TEXT};

/// Managed state holding the in-memory configuration cache.
pub struct AppConfig(pub Arc<RwLock<Config>>);

#[tauri::command]
pub fn get_items(
    state: State<Db>,
    search: Option<String>,
    exact: bool,
    limit: u64,
    offset: u64,
) -> Result<Vec<ClipboardItem>, String> {
    match (search, exact) {
        (Some(q), true) if !q.trim().is_empty() => state.search_items(&q, limit, offset),
        _ => state.get_items(limit, offset),
    }
}

#[tauri::command]
pub fn get_item(state: State<Db>, id: String) -> Result<Option<ClipboardItem>, String> {
    state.get_item(&id)
}

/// Image payloads are fetched on demand and base64-encoded for the frontend.
#[tauri::command]
pub fn get_item_image(state: State<Db>, id: String) -> Result<Option<String>, String> {
    Ok(state.get_item_image(&id)?.map(|b| B64.encode(b)))
}

/// Delete one item. If its content is still sitting in the clipboard, arm the
/// suppression so the monitor does not immediately re-insert it.
#[tauri::command]
pub async fn delete_item(
    state: State<'_, Db>,
    suppressed: State<'_, SuppressedHash>,
    id: String,
) -> Result<(), String> {
    let deleted_hash = state.get_hash(&id)?;
    state.delete_item(&id)?;
    let sup = suppressed.0.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        if let Some(h) = deleted_hash {
            if observed_hash(&mut clip).as_deref() == Some(h.as_str()) {
                *sup.lock().unwrap() = Some(h);
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Clear all history. Whatever is currently in the clipboard is suppressed so
/// it is not immediately captured again as a fresh entry.
#[tauri::command]
pub async fn delete_all(
    state: State<'_, Db>,
    suppressed: State<'_, SuppressedHash>,
) -> Result<(), String> {
    state.delete_all()?;
    let sup = suppressed.0.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        *sup.lock().unwrap() = observed_hash(&mut clip);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cleanup_old_items(state: State<Db>, cfg: State<AppConfig>) -> Result<(), String> {
    let cfg = cfg.0.read().unwrap().clone();
    state.cleanup(&cfg)
}

/// Re-copy an entry to the system clipboard, preserving its original format
/// (text/plain, text/html, image, or a URL).
#[tauri::command]
pub fn copy_to_clipboard(state: State<Db>, id: String) -> Result<(), String> {
    let item = state
        .get_item(&id)?
        .ok_or_else(|| "item not found".to_string())?;
    let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    match item.content_type.as_str() {
        CONTENT_TEXT | CONTENT_LINK => {
            clip.set_text(item.plain_text.unwrap_or_default())
                .map_err(|e| e.to_string())
        }
        CONTENT_HTML => {
            // set_html writes both text/html and text/plain flavors in one call;
            // a separate set_text afterwards would clear the html flavor.
            let html = item.html_content.unwrap_or_default();
            let alt = item.plain_text;
            clip.set_html(html, alt).map_err(|e| e.to_string())
        }
        CONTENT_IMAGE => {
            let png = state
                .get_item_image(&id)?
                .ok_or_else(|| "image data missing".to_string())?;
            let (w, h, rgba) = png_to_rgba(&png)?;
            clip.set_image(arboard::ImageData {
                width: w,
                height: h,
                bytes: rgba.into(),
            })
            .map_err(|e| e.to_string())
        }
        _ => Err("unknown content type".into()),
    }
}

#[tauri::command]
pub fn get_settings(cfg: State<AppConfig>) -> Config {
    cfg.0.read().unwrap().clone()
}

/// Persist a single setting, update the in-memory cache, and re-register the
/// global hotkey when it changes. Returns the resulting full config.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<Db>,
    cfg: State<AppConfig>,
    key: String,
    value: String,
) -> Result<Config, String> {
    let persisted = match key.as_str() {
        "hotkey" => {
            value.parse::<Shortcut>().map_err(|e| format!("invalid hotkey: {e}"))?;
            value.clone()
        }
        "max_retention_days" | "max_storage_mb" | "polling_interval_ms" | "max_items" => {
            let n: u64 = value
                .parse()
                .map_err(|_| "value must be a number".to_string())?;
            let n = if key == "polling_interval_ms" { n.max(100) } else { n };
            n.to_string()
        }
        "theme" => value.clone(),
        _ => return Err(format!("unknown setting key: {key}")),
    };
    state.set_setting(&key, &persisted)?;
    {
        let mut c = cfg.0.write().unwrap();
        match key.as_str() {
            "hotkey" => c.hotkey = persisted,
            "max_retention_days" => c.max_retention_days = persisted.parse().unwrap(),
            "max_storage_mb" => c.max_storage_mb = persisted.parse().unwrap(),
            "polling_interval_ms" => c.polling_interval_ms = persisted.parse().unwrap(),
            "max_items" => c.max_items = persisted.parse().unwrap(),
            "theme" => c.theme = persisted,
            _ => unreachable!(),
        }
    }
    if key == "hotkey" {
        let hotkey = cfg.0.read().unwrap().hotkey.clone();
        register_hotkey(&app, &hotkey)?;
    }
    Ok(cfg.0.read().unwrap().clone())
}

#[tauri::command]
pub fn hide_window(window: WebviewWindow) {
    let _ = window.hide();
}

/// Unregister-then-register so re-registering the same shortcut doesn't error.
pub fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut: Shortcut = hotkey.parse::<Shortcut>().map_err(|e| e.to_string())?;
    app.global_shortcut().unregister(shortcut).ok();
    app.global_shortcut()
        .register(shortcut)
        .map_err(|e| e.to_string())
}
