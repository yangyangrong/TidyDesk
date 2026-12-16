<script setup lang="ts">
/**
 * 文档顶栏：只保留「文件名 + 保存 + 文件菜单 + 模式切换 + 侧栏/专注/偏好」。
 * 新建、打开、另存为、最近打开收进文件菜单，避免一排文字按钮抢走正文焦点。
 */
import {onBeforeUnmount, onMounted, ref} from 'vue';
import {
  ChevronDown,
  ChevronRight,
  Download,
  Eye,
  FileCode2,
  FilePlus2,
  Focus,
  FolderOpen,
  PanelLeft,
  PenLine,
  Printer,
  Save,
  SlidersHorizontal,
} from 'lucide-vue-next';
import type {EditorMode, RecentDoc} from '../../markdown/types';

const props = defineProps<{
  fileName: string;
  filePath: string;
  dirty: boolean;
  busy: boolean;
  mode: EditorMode;
  outlineOpen: boolean;
  prefsOpen: boolean;
  recentDocs: RecentDoc[];
}>();

const emit = defineEmits<{
  new: [];
  open: [];
  save: [];
  'save-as': [];
  'export-html': [];
  'export-pdf': [];
  'open-recent': [path: string];
  mode: [mode: EditorMode];
  'toggle-outline': [];
  'toggle-focus': [];
  'toggle-prefs': [];
}>();

const moreEl = ref<HTMLElement | null>(null);
const fileMenuOpen = ref(false);
const exportMenuOpen = ref(false);

function run(kind: 'new' | 'open' | 'save' | 'save-as') {
  fileMenuOpen.value = false;
  if (kind === 'new') emit('new');
  else if (kind === 'open') emit('open');
  else if (kind === 'save') emit('save');
  else emit('save-as');
}

function openRecent(path: string) {
  fileMenuOpen.value = false;
  emit('open-recent', path);
}

function runExport(kind: 'html' | 'pdf') {
  exportMenuOpen.value = false;
  if (kind === 'html') emit('export-html');
  else emit('export-pdf');
}

function onDocClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (!target?.closest('.md-file-more')) fileMenuOpen.value = false;
  if (!target?.closest('.md-export-more')) exportMenuOpen.value = false;
}

function onDocKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return;
  if (fileMenuOpen.value) fileMenuOpen.value = false;
  if (exportMenuOpen.value) exportMenuOpen.value = false;
}

onMounted(() => {
  document.addEventListener('click', onDocClick);
  document.addEventListener('keydown', onDocKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener('click', onDocClick);
  document.removeEventListener('keydown', onDocKeydown);
});
</script>

<template>
  <header class="md-bar">
    <div class="md-file">
      <span class="md-name" :title="filePath || fileName">
        {{ fileName }}
        <i v-if="dirty" class="md-dot" title="有未保存的修改"></i>
      </span>
      <span v-if="filePath" class="md-path" :title="filePath">{{ filePath }}</span>
      <span v-else class="md-path">尚未保存到磁盘</span>
    </div>

    <div class="md-actions">
      <button
        type="button"
        class="md-icon-btn md-save-btn"
        :class="{dirty}"
        :disabled="busy"
        title="保存（⌘S）"
        :aria-label="dirty ? '保存，有未保存的修改' : '保存'"
        @click="$emit('save')">
        <Save :size="15"/>
      </button>

      <div ref="moreEl" class="md-more md-file-more">
        <button
          type="button"
          class="md-icon-btn md-more-btn"
          :class="{active: fileMenuOpen}"
          title="文件：新建、打开、另存为、最近打开"
          aria-label="文件菜单"
          @click.stop="fileMenuOpen = !fileMenuOpen">
          <FolderOpen :size="15"/>
          <ChevronDown :size="11"/>
        </button>
        <div v-if="fileMenuOpen" class="md-drop md-file-menu" @click.stop>
          <button type="button" class="md-menu-row" @click="run('new')">
            <FilePlus2 :size="14"/><span>新建</span><kbd>⌘N</kbd>
          </button>
          <button type="button" class="md-menu-row" @click="run('open')">
            <FolderOpen :size="14"/><span>打开…</span><kbd>⌘O</kbd>
          </button>
          <button type="button" class="md-menu-row" :disabled="busy" @click="run('save')">
            <Save :size="14"/><span>保存</span><kbd>⌘S</kbd>
          </button>
          <button type="button" class="md-menu-row" @click="run('save-as')">
            <ChevronRight :size="14"/><span>另存为…</span><kbd>⇧⌘S</kbd>
          </button>
          <div class="md-ctx-sep"></div>
          <div class="md-drop-head">最近打开</div>
          <div v-if="!recentDocs.length" class="md-drop-empty">还没有打开过的文档</div>
          <button
            v-for="doc in recentDocs"
            :key="doc.path"
            type="button"
            class="md-menu-row recent"
            :title="doc.path"
            @click="openRecent(doc.path)">
            <span class="md-recent-name">{{ doc.name }}</span>
            <small>{{ doc.path }}</small>
          </button>
        </div>
      </div>

      <div class="md-more md-export-more">
        <button
          type="button"
          class="md-icon-btn md-more-btn"
          :class="{active: exportMenuOpen}"
          title="导出：独立 HTML、打印 / PDF"
          aria-label="导出菜单"
          @click.stop="exportMenuOpen = !exportMenuOpen">
          <Download :size="15"/>
          <ChevronDown :size="11"/>
        </button>
        <div v-if="exportMenuOpen" class="md-drop md-export-menu" @click.stop>
          <div class="md-drop-head">导出</div>
          <button type="button" class="md-menu-row" @click="runExport('html')">
            <FileCode2 :size="14"/><span>独立 HTML…</span>
          </button>
          <button type="button" class="md-menu-row" @click="runExport('pdf')">
            <Printer :size="14"/><span>打印 / 导出 PDF…</span><kbd>⌘P</kbd>
          </button>
        </div>
      </div>

      <span class="md-divider"></span>

      <div class="md-seg" role="group" aria-label="编辑模式">
        <button
          type="button"
          :class="{on: mode === 'wysiwyg'}"
          title="所见即所得：不显示语法符号"
          @click="emit('mode', 'wysiwyg')">
          <PenLine :size="13"/>可视化
        </button>
        <button
          type="button"
          :class="{on: mode === 'source'}"
          title="源码模式：查看并编辑 Markdown 原文"
          @click="emit('mode', 'source')">
          <Eye :size="13"/>源码
        </button>
      </div>

      <button
        type="button"
        class="md-icon-btn"
        :class="{active: outlineOpen}"
        :title="outlineOpen ? '收起大纲' : '展开大纲'"
        :aria-pressed="outlineOpen"
        @click="$emit('toggle-outline')">
        <PanelLeft :size="15"/>
      </button>
      <button
        type="button"
        class="md-icon-btn"
        title="专注模式：只留正文（⇧⌘P）"
        @click="$emit('toggle-focus')">
        <Focus :size="15"/>
      </button>
      <button
        type="button"
        class="md-icon-btn"
        :class="{active: prefsOpen}"
        data-prefs-toggle
        title="编辑器偏好：主题、字体、排版、自动保存、扩展开关"
        @click="$emit('toggle-prefs')">
        <SlidersHorizontal :size="15"/>
      </button>
    </div>
  </header>
</template>
