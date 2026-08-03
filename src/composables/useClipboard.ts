import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { reactive, readonly } from "vue";
import type { ClipboardItem, Settings } from "../types";

const state = reactive({
  items: [] as ClipboardItem[],
  loading: true,
  loaded: false,
  error: "" as string,
  settings: null as Settings | null,
});

/** Base64 image thumbnails, keyed by item id (lazy-loaded, cached). */
const imageCache = new Map<string, string>();

async function refresh() {
  // Only the first load may flash the loading state; background updates
  // (poller events) refresh the list silently to avoid flicker.
  if (!state.loaded) state.loading = true;
  state.error = "";
  try {
    state.items = await invoke<ClipboardItem[]>("get_items", {
      search: null,
      exact: false,
      limit: 1000,
      offset: 0,
    });
    state.loaded = true;
  } catch (e) {
    state.error = String(e);
  } finally {
    state.loading = false;
  }
}

async function loadSettings() {
  state.settings = await invoke<Settings>("get_settings");
}

function updateSetting(key: string, value: unknown) {
  const v = typeof value === "string" ? value : String(value);
  return invoke<Settings>("update_settings", { key, value: v });
}

async function copy(id: string) {
  await invoke("copy_to_clipboard", { id });
  await getCurrentWindow().hide();
}

async function remove(id: string) {
  // Optimistic: drop the row immediately so the UI feels instant; the DB
  // delete runs in the background. The backend also arms suppression so the
  // monitor won't re-insert this content while it's still in the clipboard.
  // Reassign (not splice) so the reference changes and search results refresh.
  state.items = state.items.filter((i) => i.id !== id);
  imageCache.delete(id);
  try {
    await invoke("delete_item", { id });
  } catch (e) {
    console.error("delete_item failed", e);
  }
}

async function clearAll() {
  state.items = [];
  imageCache.clear();
  try {
    await invoke("delete_all");
  } catch (e) {
    console.error("delete_all failed", e);
  }
}

function getImage(id: string): Promise<string | null> {
  const cached = imageCache.get(id);
  if (cached !== undefined) return Promise.resolve(cached);
  return invoke<string | null>("get_item_image", { id }).then((b64) => {
    if (b64) {
      imageCache.set(id, b64);
      return b64;
    }
    return null;
  });
}

export function useClipboard() {
  return {
    state: readonly(state),
    refresh,
    loadSettings,
    updateSetting,
    copy,
    remove,
    clearAll,
    getImage,
  };
}

// Keep the panel's history in sync with background clipboard changes.
export async function bindClipboardEvents() {
  await listen("clipboard-update", () => refresh());
  await listen("panel-shown", () => refresh());
}
