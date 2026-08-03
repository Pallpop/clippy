<script setup lang="ts">
import { reactive, ref, watch } from "vue";
import type { Settings } from "../types";
import { useClipboard } from "../composables/useClipboard";

const props = defineProps<{ open: boolean; settings: Settings | null }>();
const emit = defineEmits<{ close: [] }>();

const { updateSetting } = useClipboard();

const form = reactive({
  hotkey: "",
  maxRetentionDays: 30,
  maxStorageMb: 50,
  maxItems: 1000,
  pollingIntervalMs: 500,
});
const saveError = ref("");

watch(
  () => props.settings,
  (s) => {
    if (!s) return;
    form.hotkey = s.hotkey;
    form.maxRetentionDays = s.maxRetentionDays;
    form.maxStorageMb = s.maxStorageMb;
    form.maxItems = s.maxItems;
    form.pollingIntervalMs = s.pollingIntervalMs;
  },
  { immediate: true }
);

async function save(key: string, value: string | number) {
  saveError.value = "";
  try {
    await updateSetting(key, value);
  } catch (e) {
    saveError.value = String(e);
  }
}
</script>

<template>
  <div v-if="open" class="settings-mask" @click.self="emit('close')">
    <div class="settings-panel">
      <div class="settings-header">
        <span>设置</span>
        <button class="close" @click="emit('close')">✕</button>
      </div>

      <label class="field">
        <span class="label">唤醒快捷键</span>
        <input v-model="form.hotkey" class="input" @change="save('hotkey', form.hotkey)" />
        <span class="hint">输入如 CmdOrCtrl+Shift+Space，修改后立即生效</span>
      </label>

      <label class="field">
        <span class="label">最长保存时间（天，0 = 不限）</span>
        <input
          v-model.number="form.maxRetentionDays"
          class="input"
          type="number"
          min="0"
          @change="save('max_retention_days', form.maxRetentionDays)"
        />
      </label>

      <label class="field">
        <span class="label">存储上限（MB，0 = 不限）</span>
        <input
          v-model.number="form.maxStorageMb"
          class="input"
          type="number"
          min="0"
          @change="save('max_storage_mb', form.maxStorageMb)"
        />
      </label>

      <label class="field">
        <span class="label">历史条目上限（0 = 不限）</span>
        <input
          v-model.number="form.maxItems"
          class="input"
          type="number"
          min="0"
          @change="save('max_items', form.maxItems)"
        />
      </label>

      <label class="field">
        <span class="label">剪贴板轮询间隔（毫秒）</span>
        <input
          v-model.number="form.pollingIntervalMs"
          class="input"
          type="number"
          min="100"
          @change="save('polling_interval_ms', form.pollingIntervalMs)"
        />
      </label>

      <p v-if="saveError" class="error">{{ saveError }}</p>
      <p class="hint">设置修改后立即生效并自动保存</p>
    </div>
  </div>
</template>

<style scoped>
.settings-mask {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.45);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 10;
}
.settings-panel {
  width: 340px;
  max-height: 85%;
  overflow-y: auto;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.settings-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 15px;
  font-weight: 600;
}
.close {
  color: var(--text-dim);
  font-size: 14px;
  padding: 4px 6px;
  border-radius: 6px;
}
.close:hover {
  background: var(--bg);
}
.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.label {
  font-size: 12.5px;
  color: var(--text-dim);
}
.input {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 8px 10px;
  font-size: 13px;
}
.input:focus {
  border-color: var(--accent);
}
.hint {
  font-size: 11px;
  color: var(--text-dim);
}
.error {
  font-size: 12px;
  color: var(--danger);
}
</style>
