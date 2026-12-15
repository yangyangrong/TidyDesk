<script setup lang="ts">
/**
 * 底部状态栏：只展示与写作有关的信息（字数、字节、行、光标/块、保存状态、缩放、提示）。
 */
import {computed} from 'vue';
import type {EditorMode, SaveState} from '../../markdown/types';

const props = defineProps<{
  words: number;
  lines: number;
  bytes: number;
  mode: EditorMode;
  cursorLine: number;
  blockLabel: string;
  notice: string;
  saveState: SaveState;
  saveHint: string;
  zoom: number;
}>();

defineEmits<{
  'zoom-in': [];
  'zoom-out': [];
  'zoom-reset': [];
}>();

const bytesLabel = computed(() => {
  const bytes = props.bytes;
  if (!bytes) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
});
</script>

<template>
  <footer class="md-status">
    <span class="md-status-item">{{ words }} 字</span>
    <span class="md-status-item">{{ bytesLabel }}</span>
    <span class="md-status-item">{{ lines }} 行</span>
    <span class="md-status-item">{{ mode === 'wysiwyg' ? blockLabel : `第 ${cursorLine} 行` }}</span>
    <span class="md-status-grow"></span>
    <span v-if="notice" class="md-notice" role="status">{{ notice }}</span>
    <span class="md-zoom" aria-label="正文缩放">
      <button type="button" title="缩小正文（⌘-）" @click="$emit('zoom-out')">−</button>
      <button type="button" class="md-zoom-val" title="恢复 100%（⌘0）" @click="$emit('zoom-reset')">{{ Math.round(zoom * 100) }}%</button>
      <button type="button" title="放大正文（⌘+）" @click="$emit('zoom-in')">+</button>
    </span>
    <span class="md-save-state" :data-state="saveState" role="status">
      <i class="md-save-dot"></i>{{ saveHint }}
    </span>
  </footer>
</template>
