<script setup lang="ts">
/**
 * 编辑器右键菜单：展示菜单并做视口内定位，所有动作都通过 action 事件交给页面层统一分派。
 */
import {nextTick, ref, watch, type Component} from 'vue';
import {
  Bold,
  ClipboardPaste,
  Code2,
  Copy,
  Heading,
  Highlighter,
  Italic,
  Link2,
  List,
  ListChecks,
  Minus,
  Quote,
  Redo2,
  Scissors,
  Search,
  SlidersHorizontal,
  SquareCode,
  Strikethrough,
  Table2,
  Undo2,
} from 'lucide-vue-next';
import type {EditorAction} from '../../markdown/types';

const props = defineProps<{
  open: boolean;
  x: number;
  y: number;
}>();

const emit = defineEmits<{
  action: [action: EditorAction];
}>();

interface CtxItem {
  action?: EditorAction;
  label?: string;
  kbd?: string;
  icon?: Component;
  sep?: boolean;
}

const items: CtxItem[] = [
  {action: 'cut', label: '剪切', kbd: '⌘X', icon: Scissors},
  {action: 'copy', label: '复制', kbd: '⌘C', icon: Copy},
  {action: 'paste', label: '粘贴', kbd: '⌘V', icon: ClipboardPaste},
  {sep: true},
  {action: 'undo', label: '撤销', kbd: '⌘Z', icon: Undo2},
  {action: 'redo', label: '重做', kbd: '⇧⌘Z', icon: Redo2},
  {sep: true},
  {action: 'bold', label: '加粗', kbd: '⌘B', icon: Bold},
  {action: 'italic', label: '斜体', kbd: '⌘I', icon: Italic},
  {action: 'strike', label: '删除线', kbd: '⇧⌘X', icon: Strikethrough},
  {action: 'mark', label: '高亮', kbd: '⇧⌘H', icon: Highlighter},
  {action: 'code', label: '行内代码', kbd: '⌘E', icon: Code2},
  {action: 'link', label: '链接', kbd: '⌘K', icon: Link2},
  {sep: true},
  {action: 'h1', label: '一级标题', kbd: '⌘1', icon: Heading},
  {action: 'h2', label: '二级标题', kbd: '⌘2', icon: Heading},
  {action: 'quote', label: '引用', kbd: '⇧⌘Q', icon: Quote},
  {action: 'ul', label: '无序列表', kbd: '⇧⌘8', icon: List},
  {action: 'task', label: '任务列表', kbd: '⇧⌘9', icon: ListChecks},
  {action: 'table', label: '插入表格', icon: Table2},
  {action: 'code-block', label: '插入代码块', icon: SquareCode},
  {action: 'hr', label: '插入分隔线', icon: Minus},
  {sep: true},
  {action: 'find', label: '查找与替换…', kbd: '⌘F', icon: Search},
  {action: 'prefs', label: '编辑器偏好设置…', icon: SlidersHorizontal},
];

const rootEl = ref<HTMLElement | null>(null);
const pos = ref({x: props.x, y: props.y});

watch(
  () => [props.open, props.x, props.y] as const,
  ([open, x, y]) => {
    pos.value = {x, y};
    if (!open) return;
    void nextTick(() => {
      const el = rootEl.value;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      pos.value = {
        x: Math.max(8, Math.min(x, window.innerWidth - rect.width - 8)),
        y: Math.max(8, Math.min(y, window.innerHeight - rect.height - 8)),
      };
    });
  },
);

function pick(action: EditorAction) {
  emit('action', action);
}
</script>

<template>
  <div
    v-if="open"
    ref="rootEl"
    class="md-ctx"
    :style="{left: `${pos.x}px`, top: `${pos.y}px`}"
    role="menu"
    @mousedown.prevent
    @click.stop>
    <template v-for="(item, index) in items" :key="item.action ?? `sep-${index}`">
      <i v-if="item.sep" class="md-ctx-sep"></i>
      <button v-else type="button" class="md-ctx-item" role="menuitem" @click="pick(item.action as EditorAction)">
        <component :is="item.icon" v-if="item.icon" :size="13"/>
        <span>{{ item.label }}</span>
        <kbd v-if="item.kbd">{{ item.kbd }}</kbd>
      </button>
    </template>
  </div>
</template>
