<script setup lang="ts">
import { ref } from "vue";

defineProps<{
  modelValue: string;
  exact: boolean;
}>();
const emit = defineEmits<{
  "update:modelValue": [value: string];
  "toggle:exact": [];
}>();

const inputEl = ref<HTMLInputElement | null>(null);
defineExpose({ inputEl });
</script>

<template>
  <div class="search-row">
    <div class="search-input-wrap">
      <svg class="icon" viewBox="0 0 24 24" width="15" height="15" fill="none"
        stroke="currentColor" stroke-width="2" stroke-linecap="round">
        <circle cx="11" cy="11" r="7" />
        <line x1="21" y1="21" x2="16.5" y2="16.5" />
      </svg>
      <input
        ref="inputEl"
        class="search-input"
        :value="modelValue"
        :placeholder="exact ? '精确搜索（包含）…' : '搜索剪贴板历史…'"
        @input="emit('update:modelValue', ($event.target as HTMLInputElement).value)"
      />
    </div>
    <button
      class="exact-toggle"
      :class="{ active: exact }"
      title="切换搜索模式"
      @click="emit('toggle:exact')"
    >
      精确
    </button>
  </div>
</template>

<style scoped>
.search-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
}
.search-input-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 8px 12px;
}
.search-input-wrap:focus-within {
  border-color: var(--accent);
}
.icon {
  color: var(--text-dim);
  flex-shrink: 0;
}
.search-input {
  flex: 1;
  font-size: 14px;
}
.search-input::placeholder {
  color: var(--text-dim);
}
.exact-toggle {
  padding: 7px 12px;
  border-radius: 8px;
  font-size: 12px;
  color: var(--text-dim);
  border: 1px solid var(--border);
}
.exact-toggle.active {
  color: #fff;
  background: var(--accent);
  border-color: var(--accent);
}
</style>
