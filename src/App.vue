<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import SearchBar from "./components/SearchBar.vue";
import ClipList from "./components/ClipList.vue";
import SettingsPanel from "./components/SettingsPanel.vue";
import TrashIcon from "./components/icons/TrashIcon.vue";
import { bindClipboardEvents, useClipboard } from "./composables/useClipboard";
import { useSearch } from "./composables/useSearch";

const { state, refresh, loadSettings, copy, clearAll } = useClipboard();

const query = ref("");
const exact = ref(false);
const selectedId = ref<string | null>(null);
const settingsOpen = ref(false);
const searchBar = ref<InstanceType<typeof SearchBar> | null>(null);

const { results, run } = useSearch(() => state.items, query, exact);

const selectedCount = computed(() => results.value.length);
const hasItems = computed(() => state.items.length > 0);

watch(results, () => {
  // Selection is mouse-driven: when the highlighted item leaves the result
  // set (e.g. it was deleted), clear the highlight instead of jumping to the
  // top row.
  if (selectedId.value && !results.value.some((r) => r.item.id === selectedId.value)) {
    selectedId.value = null;
  }
});

async function copySelected() {
  const id = selectedId.value ?? results.value[0]?.item.id;
  if (!id) return;
  await copy(id);
}

function onKeydown(e: KeyboardEvent) {
  if (settingsOpen.value) {
    if (e.key === "Escape") settingsOpen.value = false;
    return;
  }
  switch (e.key) {
    case "Enter":
      e.preventDefault();
      copySelected();
      break;
    case "Escape":
      if (query.value) {
        query.value = "";
        run();
      } else {
        getCurrentWindow().hide();
      }
      break;
  }
}

function onPick(id: string) {
  selectedId.value = id;
  copySelected();
}

async function onClearAll() {
  await clearAll();
}

onMounted(async () => {
  await bindClipboardEvents();
  await refresh();
  await loadSettings();
  // Focus the search box whenever the panel opens, and start a fresh search.
  await listen("panel-shown", () => {
    query.value = "";
    run();
    searchBar.value?.inputEl?.focus();
    searchBar.value?.inputEl?.select();
  });
  // Catch keys at the window level so navigation keeps working no matter
  // which element inside the webview holds focus (a click on a list row or
  // the panel body would otherwise leave keys without a handler).
  window.addEventListener("keydown", onKeydown, true);
});

function onHover(id: string) {
  selectedId.value = id;
}
</script>

<template>
  <div class="panel">
    <header class="header" data-tauri-drag-region="deep">
      <span class="title">剪贴板历史</span>
      <div class="header-actions">
        <button
          class="icon-btn"
          title="清空全部历史"
          :disabled="!hasItems"
          @click="onClearAll"
        >
          <TrashIcon :size="14" />
        </button>
        <button class="icon-btn" title="设置" @click="settingsOpen = true">⚙</button>
      </div>
    </header>

    <SearchBar
      ref="searchBar"
      v-model="query"
      :exact="exact"
      @toggle:exact="exact = !exact; run()"
    />

    <div v-if="state.loading" class="status">加载中…</div>
    <div v-else-if="state.error" class="status error">{{ state.error }}</div>
    <ClipList
      v-else
      :results="results"
      :selected-id="selectedId"
      @pick="onPick"
      @hover="onHover"
    />

    <footer class="footer">
      <span v-if="selectedCount" class="footer-hint">
        Enter 复制 · Esc 关闭
      </span>
      <span v-else class="footer-hint">{{ query ? "无匹配结果" : "暂无历史" }}</span>
    </footer>

    <SettingsPanel
      :open="settingsOpen"
      :settings="state.settings"
      @close="settingsOpen = false"
    />
  </div>
</template>

<style scoped>
.panel {
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  overflow: hidden;
}
.header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 14px 4px;
  cursor: grab;
}
.title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-dim);
}
.header-actions {
  display: flex;
  gap: 4px;
}
.icon-btn {
  color: var(--text-dim);
  padding: 4px 6px;
  border-radius: 6px;
  font-size: 13px;
  line-height: 1;
}
.icon-btn:hover:not(:disabled) {
  background: var(--bg-elevated);
  color: var(--text);
}
.icon-btn:disabled {
  opacity: 0.35;
  cursor: default;
}
.status {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 13px;
  color: var(--text-dim);
}
.status.error {
  color: var(--danger);
}
.footer {
  padding: 6px 14px 10px;
  display: flex;
  justify-content: center;
}
.footer-hint {
  font-size: 11px;
  color: var(--text-dim);
}
</style>
