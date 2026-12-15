<script setup lang="ts">
/**
 * 文档大纲侧栏：可折叠、滚动高亮当前标题、无标题时展示空状态。
 */
import {PanelLeftClose} from 'lucide-vue-next';
import type {OutlineItem} from '../../services/markdown';

defineProps<{
  items: OutlineItem[];
  activeId: string;
}>();

defineEmits<{
  jump: [item: OutlineItem, index: number];
  collapse: [];
}>();
</script>

<template>
  <aside class="md-outline" aria-label="文档大纲">
    <header class="md-outline-head">
      <span>大纲 <em v-if="items.length">{{ items.length }}</em></span>
      <button type="button" class="md-outline-btn" title="收起大纲" @click="$emit('collapse')">
        <PanelLeftClose :size="14"/>
      </button>
    </header>
    <div v-if="!items.length" class="md-outline-empty">
      <b>暂无标题</b>
      <span>用 ⌘1–⌘6 或格式工具栏添加标题，目录会出现在这里。</span>
    </div>
    <div v-else class="md-outline-list">
      <button
        v-for="(item, index) in items"
        :key="item.id"
        type="button"
        class="md-outline-item"
        :class="[`lv${item.level}`, {on: item.id === activeId}]"
        :title="item.text"
        @click="$emit('jump', item, index)">
        {{ item.text || '（无标题）' }}
      </button>
    </div>
  </aside>
</template>
