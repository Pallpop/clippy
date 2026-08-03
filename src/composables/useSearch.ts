import Fuse from "fuse.js";
import { ref, watch, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardItem } from "../types";

export interface SearchResult {
  item: ClipboardItem;
  /** Fuse.js match indices relative to `item.plainText`, for highlighting. */
  matches: [number, number][] | null;
}

/**
 * Fuzzy search over the loaded history (Fuse.js, frontend) plus an exact-mode
 * SQL substring search that reaches the full database history.
 */
export function useSearch(
  getItems: () => readonly ClipboardItem[],
  query: Ref<string>,
  exact: Ref<boolean>
) {
  const results = ref<SearchResult[]>([]);
  const searching = ref(false);

  let fuse: Fuse<ClipboardItem> | null = null;
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  function rebuild() {
    fuse = new Fuse(getItems(), {
      keys: [{ name: "plainText", weight: 1 }],
      threshold: 0.4,
      ignoreLocation: true,
      includeMatches: true,
      ignoreFieldNorm: true,
    });
  }

  async function run() {
    const q = query.value.trim();
    if (!q) {
      results.value = getItems().map((item) => ({ item, matches: null }));
      return;
    }
    if (exact.value) {
      searching.value = true;
      const mySeq = ++seq;
      try {
        const found = await invoke<ClipboardItem[]>("get_items", {
          search: q,
          exact: true,
          limit: 500,
          offset: 0,
        });
        if (mySeq !== seq) return; // stale response, a newer search superseded it
        results.value = found.map((item) => ({ item, matches: null }));
      } finally {
        if (mySeq === seq) searching.value = false;
      }
      return;
    }
    clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      const mySeq = ++seq;
      const out: SearchResult[] = (fuse?.search(q) ?? []).map((r) => {
        const indices = r.matches?.[0]?.indices as [number, number][] | undefined;
        return { item: r.item, matches: indices && indices.length ? indices : null };
      });
      if (mySeq === seq) results.value = out;
    }, 120);
  }

  // Items changed (new capture, delete, clear): rebuild the index AND recompute
  // the result list; otherwise the panel would keep showing stale rows.
  watch(getItems, () => {
    rebuild();
    run();
  }, { deep: false });
  watch([query, exact], run, { deep: false });

  rebuild();
  run();

  return { results, searching, run };
}
