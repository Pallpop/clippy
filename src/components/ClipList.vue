<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import ClipItem from "./ClipItem.vue";
import type { SearchResult } from "../composables/useSearch";

const props = defineProps<{
  results: SearchResult[];
  selectedId: string | null;
}>();
const emit = defineEmits<{
  pick: [itemId: string];
  hover: [id: string];
}>();

const ROW_TEXT = 38; // text / link / html rows (single line)
const ROW_IMAGE = 162; // image rows

const container = ref<HTMLElement | null>(null);
const scrollTop = ref(0);
const viewportH = ref(600);

function rowHeight(r: SearchResult): number {
  return r.item.contentType === "image" ? ROW_IMAGE : ROW_TEXT;
}

const offsets = computed<number[]>(() => {
  const out: number[] = [];
  let acc = 0;
  for (const r of props.results) {
    out.push(acc);
    acc += rowHeight(r);
  }
  return out;
});

const totalHeight = computed(() =>
  props.results.length ? offsets.value[offsets.value.length - 1] + rowHeight(props.results[props.results.length - 1]) : 0
);

const BUFFER = 200;
const visible = computed(() => {
  const n = props.results.length;
  if (!n) return { first: 0, last: -1 };
  const top = scrollTop.value - BUFFER;
  const bottom = scrollTop.value + viewportH.value + BUFFER;
  let first = 0;
  for (let i = 0; i < n; i++) {
    if (offsets.value[i] + rowHeight(props.results[i]) > top) {
      first = i;
      break;
    }
  }
  let last = first;
  for (let i = first; i < n; i++) {
    if (offsets.value[i] > bottom) break;
    last = i;
  }
  return { first, last };
});

function onScroll(e: Event) {
  scrollTop.value = (e.target as HTMLElement).scrollTop;
}

onMounted(measure);

function measure() {
  if (container.value) {
    viewportH.value = container.value.clientHeight;
  }
}

// Keep the selected item visible when it changes via keyboard.
watch(
  () => props.selectedId,
  (id) => {
    if (!id || !container.value) return;
    const idx = props.results.findIndex((r) => r.item.id === id);
    if (idx < 0) return;
    const top = offsets.value[idx] ?? 0;
    const bottom = top + rowHeight(props.results[idx]);
    const c = container.value;
    if (top < c.scrollTop) c.scrollTop = top;
    else if (bottom > c.scrollTop + c.clientHeight) c.scrollTop = bottom - c.clientHeight;
  }
);
</script>

<template>
  <div ref="container" class="clip-list" @scroll="onScroll">
    <div v-if="visible.last >= visible.first" class="spacer" :style="{ height: totalHeight + 'px' }">
      <div
        v-for="i in visible.last - visible.first + 1"
        :key="results[visible.first + i - 1].item.id"
        class="row"
        :style="{ transform: `translateY(${offsets[visible.first + i - 1]}px)` }"
      >
        <ClipItem
          :item="results[visible.first + i - 1].item"
          :selected="results[visible.first + i - 1].item.id === selectedId"
          :matches="results[visible.first + i - 1].matches"
          @pick="emit('pick', $event.id)"
          @hover="emit('hover', $event)"
        />
      </div>
    </div>
    <div v-if="!results.length" class="empty">没有匹配的历史记录</div>
  </div>
</template>

<style scoped>
.clip-list {
  flex: 1;
  overflow-y: auto;
  padding: 4px 10px 10px;
  position: relative;
}
.spacer {
  position: relative;
}
.row {
  position: absolute;
  left: 0;
  right: 0;
}
.empty {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-dim);
  font-size: 13px;
}
</style>
