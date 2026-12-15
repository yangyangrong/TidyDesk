<script setup lang="ts">
/**
 * 轻量格式工具栏：只负责展示与发出格式命令，具体编辑由页面层按当前模式分派。
 * 点击不抢焦点（@mousedown.prevent），当前格式态来自编辑器回传的 format。
 */
import {computed, onBeforeUnmount, onMounted, ref} from 'vue';
import {
  Bold,
  Check,
  ChevronDown,
  Code2,
  Heading,
  Highlighter,
  Image as ImageIcon,
  Italic,
  Link2,
  List,
  ListChecks,
  ListOrdered,
  Minus,
  Quote,
  Search,
  SquareCode,
  Strikethrough,
  Table2,
} from 'lucide-vue-next';
import type {FormatState} from '../MarkdownWysiwyg.vue';
import type {EditorMode, InlineKind, ListKind} from '../../markdown/types';

const props = defineProps<{
  mode: EditorMode;
  format: FormatState;
}>();

const emit = defineEmits<{
  heading: [level: number];
  inline: [kind: InlineKind];
  list: [kind: ListKind];
  quote: [];
  link: [];
  'image-hint': [];
  table: [];
  'code-block': [];
  hr: [];
  find: [];
}>();

const headingOptions = [
  {level: 0, label: '正文', hint: '⌘0'},
  {level: 1, label: '一级标题', hint: '⌘1'},
  {level: 2, label: '二级标题', hint: '⌘2'},
  {level: 3, label: '三级标题', hint: '⌘3'},
  {level: 4, label: '四级标题', hint: '⌘4'},
  {level: 5, label: '五级标题', hint: '⌘5'},
];

const menuOpen = ref(false);
const formatEl = ref<HTMLElement | null>(null);

const headingLabel = computed(() => {
  const level = props.format.heading;
  return headingOptions.find(item => item.level === level)?.label ?? '正文';
});

function pickHeading(level: number) {
  menuOpen.value = false;
  emit('heading', level);
}

function onDocClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (!target?.closest('.md-format')) menuOpen.value = false;
}

onMounted(() => document.addEventListener('click', onDocClick));
onBeforeUnmount(() => document.removeEventListener('click', onDocClick));
</script>

<template>
  <div class="md-toolbar" role="toolbar" aria-label="格式工具栏" @mousedown.prevent>
    <div ref="formatEl" class="md-format">
      <button
        type="button"
        class="md-format-trigger"
        :class="{active: menuOpen || format.heading > 0}"
        title="段落样式"
        @click.stop="menuOpen = !menuOpen">
        <Heading :size="15"/>
        <span class="md-format-label">{{ headingLabel }}</span>
        <ChevronDown :size="12"/>
      </button>
      <div v-if="menuOpen" class="md-menu">
        <button
          v-for="option in headingOptions"
          :key="option.level"
          type="button"
          class="md-menu-item"
          :class="{on: format.heading === option.level}"
          @click.stop="pickHeading(option.level)">
          <span class="md-menu-text" :class="`is-h${option.level}`">{{ option.label }}</span>
          <span class="md-menu-hint">{{ option.hint }}</span>
          <Check v-if="format.heading === option.level" :size="13" class="md-menu-check"/>
        </button>
      </div>
    </div>

    <span class="md-tool-sep"></span>
    <button type="button" title="加粗（⌘B）" :class="{active: mode === 'wysiwyg' && format.bold}" @click="emit('inline', 'bold')"><Bold :size="15"/></button>
    <button type="button" title="斜体（⌘I）" :class="{active: mode === 'wysiwyg' && format.italic}" @click="emit('inline', 'italic')"><Italic :size="15"/></button>
    <button type="button" title="删除线（⇧⌘X）" :class="{active: mode === 'wysiwyg' && format.strike}" @click="emit('inline', 'strike')"><Strikethrough :size="15"/></button>
    <button type="button" title="高亮（⇧⌘H）" :class="{active: mode === 'wysiwyg' && format.mark}" @click="emit('inline', 'mark')"><Highlighter :size="15"/></button>
    <button type="button" title="行内代码（⌘E）" :class="{active: mode === 'wysiwyg' && format.code}" @click="emit('inline', 'code')"><Code2 :size="15"/></button>
    <span class="md-tool-sep"></span>
    <button type="button" title="无序列表（⇧⌘8）" :class="{active: format.list === 'ul'}" @click="emit('list', 'ul')"><List :size="15"/></button>
    <button type="button" title="有序列表（⇧⌘7）" :class="{active: format.list === 'ol'}" @click="emit('list', 'ol')"><ListOrdered :size="15"/></button>
    <button type="button" title="任务列表（⇧⌘9）" :class="{active: format.list === 'task'}" @click="emit('list', 'task')"><ListChecks :size="15"/></button>
    <button type="button" title="引用（⇧⌘Q）" :class="{active: format.quote}" @click="emit('quote')"><Quote :size="15"/></button>
    <span class="md-tool-sep"></span>
    <button type="button" title="链接（⌘K）" :class="{active: mode === 'wysiwyg' && format.link}" @click="emit('link')"><Link2 :size="15"/></button>
    <button type="button" title="图片：直接粘贴到正文" @click="emit('image-hint')"><ImageIcon :size="15"/></button>
    <button type="button" title="表格" @click="emit('table')"><Table2 :size="15"/></button>
    <button type="button" title="代码块" @click="emit('code-block')"><SquareCode :size="15"/></button>
    <button type="button" title="分隔线" @click="emit('hr')"><Minus :size="15"/></button>
    <span class="md-tool-sep"></span>
    <button type="button" title="查找替换（⌘F）" @click="emit('find')"><Search :size="15"/></button>
  </div>
</template>
