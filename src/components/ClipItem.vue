<script setup lang="ts">
import { computed, ref } from "vue";
import type { ClipboardItem } from "../types";
import { useClipboard } from "../composables/useClipboard";
import TrashIcon from "./icons/TrashIcon.vue";

const props = defineProps<{
  item: ClipboardItem;
  selected: boolean;
  /** Fuzzy match indices in `item.plainText`; null when no highlighting. */
  matches: [number, number][] | null;
}>();
const emit = defineEmits<{
  pick: [item: ClipboardItem];
  hover: [id: string];
}>();

const imageUrl = ref("");
const { getImage, remove } = useClipboard();

async function onDelete() {
  await remove(props.item.id);
}

if (props.item.contentType === "image" && !imageUrl.value) {
  getImage(props.item.id).then((b64) => {
    if (b64) imageUrl.value = `data:image/png;base64,${b64}`;
  });
}

const previewText = computed(() => {
  const t = props.item.plainText;
  if (t && t.trim()) return t;
  if (props.item.htmlContent) return stripHtml(props.item.htmlContent);
  return "";
});

function stripHtml(html: string): string {
  return html
    .replace(/<[^>]*>/g, " ")
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/\s+/g, " ")
    .trim();
}

/** Split `text` into plain / highlighted segments from match indices. */
function segments() {
  const text = previewText.value;
  const indices = props.matches;
  if (!indices || !indices.length) return [{ text, hit: false }];
  const segs: { text: string; hit: boolean }[] = [];
  let pos = 0;
  for (const [start, end] of indices) {
    if (start > pos) segs.push({ text: text.slice(pos, start), hit: false });
    segs.push({ text: text.slice(start, end + 1), hit: true });
    pos = end + 1;
  }
  if (pos < text.length) segs.push({ text: text.slice(pos), hit: false });
  return segs;
}

const timeLabel = computed(() => formatTime(props.item.createdAt));

function formatTime(ms: number): string {
  const diff = Date.now() - ms;
  if (diff < 60_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`;
  const d = new Date(ms);
  const now = new Date();
  const sameYear = d.getFullYear() === now.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return sameYear ? `${mm}-${dd}` : `${d.getFullYear()}-${mm}-${dd}`;
}

const typeLabel = computed(() => {
  switch (props.item.contentType) {
    case "image":
      return "图片";
    case "link":
      return "链接";
    case "html":
      return "富文本";
    default:
      return "文本";
  }
});
</script>

<template>
  <div
    class="clip-item"
    :class="{ selected }"
    @click="emit('pick', item)"
    @mouseenter="emit('hover', item.id)"
  >
    <button class="item-del" title="删除" @click.stop="onDelete">
      <TrashIcon :size="13" />
    </button>
    <div v-if="item.contentType === 'image'" class="thumb-wrap">
      <img v-if="imageUrl" class="thumb" :src="imageUrl" alt="" />
      <div v-else class="thumb thumb-empty">…</div>
    </div>
    <div v-else class="text-body">
      <p class="preview">
        <template v-for="(seg, i) in segments()" :key="i">
          <mark v-if="seg.hit" class="hl">{{ seg.text }}</mark>
          <template v-else>{{ seg.text }}</template>
        </template>
      </p>
      <div class="meta">
        <span v-if="item.contentType !== 'text'" class="badge">{{ typeLabel }}</span>
        <span class="time">{{ timeLabel }}</span>
        <span class="size">{{ (item.sizeBytes / 1024).toFixed(1) }} KB</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.clip-item {
  position: relative;
  border-radius: 10px;
  padding: 8px 12px;
  cursor: pointer;
  overflow: hidden;
}
.clip-item.selected {
  background: var(--accent-soft);
  outline: 1px solid var(--accent);
}
.thumb-wrap {
  height: 140px;
  display: flex;
  align-items: center;
  justify-content: center;
}
.thumb {
  max-width: 100%;
  max-height: 140px;
  object-fit: contain;
  border-radius: 6px;
}
.thumb-empty {
  color: var(--text-dim);
  font-size: 20px;
}
.text-body {
  display: flex;
  flex-direction: row;
  align-items: center;
  gap: 10px;
  min-width: 0;
  /* Leave room for the hover delete button so it doesn't cover the meta. */
  padding-right: 24px;
}
.preview {
  flex: 1;
  min-width: 0;
  font-size: 13.5px;
  line-height: 1.45;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.hl {
  background: var(--accent);
  color: #fff;
  border-radius: 2px;
  padding: 0 1px;
}
.meta {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 11px;
  color: var(--text-dim);
  flex-shrink: 0;
  white-space: nowrap;
}
.badge {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  padding: 1px 6px;
  border-radius: 6px;
}
.item-del {
  position: absolute;
  top: 6px;
  right: 6px;
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: 6px;
  color: var(--text-dim);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  opacity: 0;
  transition: opacity 0.12s ease;
}
.clip-item:hover .item-del,
.clip-item.selected .item-del {
  opacity: 1;
}
.item-del:hover {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
}
</style>
