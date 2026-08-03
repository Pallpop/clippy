use std::io::Cursor;
use std::sync::{Arc, Mutex, RwLock};

use arboard::{Clipboard, ImageData};
use image::ImageFormat;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::config::Config;
use crate::db::{
    self, ClipboardItem, Db, NewItem, CONTENT_HTML, CONTENT_IMAGE, CONTENT_LINK, CONTENT_TEXT,
};

/// Content hash of an item the user just deleted, armed only while that same
/// content is still sitting in the clipboard. The monitor consults it so a
/// deleted record is not immediately re-inserted by the next poll.
#[derive(Default)]
pub struct SuppressedHash(pub Arc<Mutex<Option<String>>>);

/// Background task that polls the system clipboard and stores new content.
///
/// A fresh `arboard::Clipboard` is created inside `spawn_blocking` on every
/// tick: on Linux the crate keeps its X11/Wayland connection in a thread-local,
/// so instances must never outlive the thread that created them.
pub fn spawn_clipboard_monitor(
    app: AppHandle,
    db: Db,
    cfg: Arc<RwLock<Config>>,
    suppressed: Arc<Mutex<Option<String>>>,
) {
    tauri::async_runtime::spawn(async move {
        // Hash of the last non-empty clipboard content we observed. When the
        // content hasn't changed since the previous poll, skip entirely: this
        // keeps a record the user just deleted from being re-inserted (the
        // clipboard still holds that content, and dedupe by `latest_hash`
        // alone would not catch it after the row is gone).
        let mut last_seen: Option<String> = None;
        loop {
            let interval = cfg.read().unwrap().polling_interval_ms.max(100);
            tokio::time::sleep(std::time::Duration::from_millis(interval)).await;

            let db = db.clone();
            let sup = suppressed.clone();
            let mut seen = last_seen.clone();
            let result = tauri::async_runtime::spawn_blocking(
                move || -> Result<(Option<ClipboardItem>, Option<String>), String> {
                    let mut clip = Clipboard::new().map_err(|e| e.to_string())?;
                    let item = capture_once(&db, &mut clip, &mut seen, &sup)?;
                    Ok((item, seen))
                },
            )
            .await;

            match result {
                Ok(Ok((item, seen))) => {
                    last_seen = seen;
                    if let Some(item) = item {
                        let _ = app.emit("clipboard-update", item);
                    }
                }
                Ok(Err(e)) => log::warn!("clipboard poll error: {e}"),
                Err(e) => log::warn!("clipboard poll task failed: {e}"),
            }
        }
    });
}

/// Hash of the current clipboard content, following the same detection order
/// (and hashing) as `capture_once`. `None` for an empty clipboard.
pub fn observed_hash(clip: &mut Clipboard) -> Option<String> {
    if let Ok(img) = clip.get_image() {
        return rgba_to_png(&img).ok().map(|png| sha256_hex(&png));
    }
    if let Ok(html) = clip.get().html() {
        if !html.trim().is_empty() {
            let text = clip.get_text().unwrap_or_default();
            return Some(sha256_hex(format!("html:{html}\u{0}text:{text}")));
        }
    }
    let text = clip.get_text().unwrap_or_default();
    if text.trim().is_empty() {
        return None;
    }
    Some(sha256_hex(&text))
}

/// Returns the newly stored item (if any) and updates `last_seen` with the
/// observed content hash. `last_seen` is set to `None` when the clipboard is
/// empty, so content copied after a clear is treated as fresh again.
fn capture_once(
    db: &Db,
    clip: &mut Clipboard,
    last_seen: &mut Option<String>,
    suppressed: &Mutex<Option<String>>,
) -> Result<Option<ClipboardItem>, String> {
    let now = db::now_ms();

    // Image takes precedence: `get_image` fails with ContentNotAvailable for
    // text-only clipboards, so falling through is safe.
    if let Ok(img) = clip.get_image() {
        let png = rgba_to_png(&img)?;
        let hash = sha256_hex(&png);
        return store_if_new(
            db, CONTENT_IMAGE, None, None, Some(png), now, &hash, last_seen, suppressed,
        );
    }

    // Rich text (HTML flavor). Store both flavors; some apps put only a thin
    // `<meta>` wrapper in the HTML flavor while the real content is plain text.
    if let Ok(html) = clip.get().html() {
        if !html.trim().is_empty() {
            let text = clip.get_text().unwrap_or_default();
            let hash = sha256_hex(format!("html:{html}\u{0}text:{text}"));
            return store_if_new(
                db,
                CONTENT_HTML,
                Some(text),
                Some(html),
                None,
                now,
                &hash,
                last_seen,
                suppressed,
            );
        }
    }

    // Plain text, or a single-line http(s) URL.
    let text = clip.get_text().unwrap_or_default();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        *last_seen = None; // empty clipboard (incl. transient clears) — no change
        return Ok(None);
    }
    let hash = sha256_hex(&text);
    let kind = if is_link(trimmed) { CONTENT_LINK } else { CONTENT_TEXT };
    store_if_new(
        db, kind, Some(text), None, None, now, &hash, last_seen, suppressed,
    )
}

#[allow(clippy::too_many_arguments)]
fn store_if_new(
    db: &Db,
    kind: &str,
    text: Option<String>,
    html: Option<String>,
    image: Option<Vec<u8>>,
    now: i64,
    hash: &str,
    last_seen: &mut Option<String>,
    suppressed: &Mutex<Option<String>>,
) -> Result<Option<ClipboardItem>, String> {
    if *last_seen == Some(hash.to_string()) {
        return Ok(None); // clipboard unchanged since the last poll
    }
    {
        let mut guard = suppressed.lock().unwrap();
        if let Some(s) = guard.as_ref() {
            if s == hash {
                // Clipboard still holds content the user just deleted; keep it
                // gone (and remember it as seen so later polls short-circuit).
                *last_seen = Some(hash.to_string());
                return Ok(None);
            }
            *guard = None; // clipboard moved on — the suppression is stale
        }
    }
    *last_seen = Some(hash.to_string());
    let size = image
        .as_ref()
        .map_or_else(
            || {
                text.as_ref().map_or(0, |t| t.len() as i64)
                    + html.as_ref().map_or(0, |h| h.len() as i64)
            },
            |b| b.len() as i64,
        );
    let item = NewItem {
        id: Uuid::new_v4().to_string(),
        content_type: kind.into(),
        plain_text: text,
        html_content: html,
        image_data: image,
        created_at: now,
        size_bytes: size,
        content_hash: hash.into(),
    };
    let changed = db.insert_or_bump(&item)?;
    if !changed {
        return Ok(None);
    }
    Ok(Some(ClipboardItem {
        id: item.id,
        content_type: item.content_type,
        plain_text: item.plain_text,
        html_content: item.html_content,
        created_at: item.created_at,
        size_bytes: item.size_bytes,
    }))
}

fn rgba_to_png(img: &ImageData) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut out,
        img.bytes.as_ref(),
        img.width as u32,
        img.height as u32,
        image::ColorType::Rgba8,
        ImageFormat::Png,
    )
    .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Decode PNG bytes back to RGBA for `set_image` on copy-back.
pub fn png_to_rgba(png: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let img = image::load_from_memory(png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (w, h) = img.dimensions();
    Ok((w as usize, h as usize, img.into_raw()))
}

fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_link(text: &str) -> bool {
    let t = text.trim();
    t.lines().count() == 1 && (t.starts_with("http://") || t.starts_with("https://"))
}
