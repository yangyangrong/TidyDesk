<script setup lang="ts">
/**
 * Markdown 工作台页面（文档中心架构的「页面层」）。
 *
 * 这里只做编排：把文档会话（useMarkdownSession）、编辑器桥接（useMarkdownEditor）、
 * 大纲（useMarkdownOutline）、查找替换（useMarkdownFind）、图片解析（useMarkdownImages）
 * 与各个界面组件（顶栏 / 大纲 / 工具栏 / 查找栏 / 状态栏 / 偏好抽屉 / 右键菜单 / 源码面板）
 * 组合起来，并统一分派菜单、快捷键与右键动作。
 */
import {computed, nextTick, onBeforeUnmount, onMounted, ref} from 'vue';
import {onBeforeRouteLeave} from 'vue-router';
import {invoke} from '@tauri-apps/api/core';
import {save as saveDialog} from '@tauri-apps/plugin-dialog';
import MarkdownWysiwyg from '../components/MarkdownWysiwyg.vue';
import MdTopBar from '../components/markdown/MdTopBar.vue';
import MdOutline from '../components/markdown/MdOutline.vue';
import MdToolbar from '../components/markdown/MdToolbar.vue';
import MdFindBar from '../components/markdown/MdFindBar.vue';
import MdStatusBar from '../components/markdown/MdStatusBar.vue';
import MdPrefsDrawer from '../components/markdown/MdPrefsDrawer.vue';
import MdContextMenu from '../components/markdown/MdContextMenu.vue';
import MdSourcePane from '../components/markdown/MdSourcePane.vue';
import {currentTheme, editorCssVars, mdAppDark, mdPrefs, mdRenderOptions} from '../services/mdThemes';
import {type OutlineItem, renderMarkdown} from '../services/markdown';
import {useMarkdownSession} from '../markdown/session';
import {useMarkdownEditor} from '../markdown/editor';
import {useMarkdownOutline} from '../markdown/outline';
import {useMarkdownFind} from '../markdown/find';
import {useMarkdownImages} from '../markdown/images';
import type {EditorAction, EditorCommand, SavedImage, SavedMarkdown} from '../markdown/types';

/* ============================ 文档会话 ============================ */

const session = useMarkdownSession({
  flush: () => editor.flushEditor(),
  onDocumentOpened: doc => {
    images.clearImageCache();
    resetOutline();
    setOutlineItems(renderMarkdown(doc.content, mdRenderOptions()).outline);
    cursorLine.value = 1;
  },
  onDocumentReset: () => {
    images.clearImageCache();
    resetOutline();
    cursorLine.value = 1;
    void nextTick(() => {
      if (mode.value === 'wysiwyg') wys.value?.focusEditor();
      else source.value?.focus();
    });
  },
});

const {
  content,
  filePath,
  fileName,
  dirty,
  isTauri,
  stats,
  docBytes,
  notice,
  flash,
  busy,
  saveState,
  saveHint,
  externalChange,
  recentDocs,
  confirmDiscard,
  openDoc,
  openRecent,
  saveDoc,
  saveAs,
  newDoc,
  reloadFromExternal,
  keepLocalOverwrite,
} = session;

/* ============================ 图片解析 / 编辑器 / 大纲 / 查找 ============================ */

const images = useMarkdownImages(session.filePath);
const {resolveImage} = images;

const editor = useMarkdownEditor(session.content);
const {
  mode,
  focus,
  format,
  wys,
  source,
  setMode,
  toggleMode,
  toggleFocus,
  doHeading,
  doInline,
  doList,
  doQuote,
  doLink,
  doTable,
  doCodeBlock,
  doHr,
  undoRedo,
} = editor;

const outline = useMarkdownOutline({mode, wys, source});
const {
  items: outlineItems,
  activeId: outlineActiveId,
  open: outlineOpen,
  setOpen: setOutlineOpen,
  toggle: toggleOutline,
  setItems: setOutlineItems,
  reset: resetOutline,
  syncActive: syncOutlineActive,
  jumpTo: jumpOutlineTo,
} = outline;

const {
  findOpen,
  findQuery,
  replaceWith,
  caseSensitive,
  findInfo,
  findBar,
  openFind,
  closeFind,
  toggleCase,
  doFind,
  replaceOne,
  replaceAll,
} = useMarkdownFind({mode, wys, source, flash});

/* ============================ 视图状态 ============================ */

const prefsOpen = ref(false);
const cursorLine = ref(1);
const themeVars = computed(() => editorCssVars());
const activeTheme = computed(() => currentTheme());
const renderOptions = computed(() => mdRenderOptions());

const blockLabel = computed(() => {
  if (format.value.quote) return '引用';
  if (format.value.heading) return `H${format.value.heading}`;
  if (format.value.list) return '列表';
  return '正文';
});

/* ============================ 大纲事件 ============================ */

function onOutline(items: OutlineItem[]) {
  setOutlineItems(items);
  void nextTick(syncOutlineActive);
}

/* ============================ 缩放（只作用于正文排版） ============================ */

function clampZoom(value: number): number {
  return Math.min(1.5, Math.max(0.8, Math.round(value * 100) / 100));
}

function zoomIn() {
  mdPrefs.zoom = clampZoom((mdPrefs.zoom || 1) + 0.05);
}

function zoomOut() {
  mdPrefs.zoom = clampZoom((mdPrefs.zoom || 1) - 0.05);
}

function zoomReset() {
  mdPrefs.zoom = 1;
}

/* ============================ 粘贴图片 ============================ */

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(new Error('读取剪贴板图片失败'));
    reader.readAsDataURL(file);
  });
}

async function onPasteImage(file: File) {
  if (!isTauri.value) {
    flash('浏览器模式无法保存图片，请在桌面端使用', 8000);
    return;
  }
  if (!filePath.value) {
    flash('图片要存进文档同目录的 assets，请先保存文档', 8000);
    await saveAs();
    if (!filePath.value) return;
  }
  flash('正在保存图片…', 8000);
  try {
    const dataUrl = await readAsDataUrl(file);
    const saved = await invoke<SavedImage>('save_markdown_image', {docPath: filePath.value, dataBase64: dataUrl});
    if (mode.value === 'wysiwyg') wys.value?.insertImage(saved.relPath);
    else source.value?.insertText(`![](${saved.relPath})`);
    flash(`图片已保存：${saved.relPath}`);
  } catch (e) {
    flash('保存图片失败：' + String(e), 8000);
  }
}

/* ============================ 统一动作分派（菜单 / 右键 / 快捷键） ============================ */

function doImageHint() {
  flash('直接截图后粘贴到正文，图片会存进文档同目录的 assets/', 8000);
}

function nativeEdit(kind: 'cut' | 'copy' | 'paste') {
  try {
    const ok = document.execCommand(kind);
    if (!ok) {
      const hint = kind === 'paste'
        ? '脚本粘贴被系统拦截，请直接按 ⌘V / Ctrl+V'
        : kind === 'copy'
          ? '复制失败，请按 ⌘C / Ctrl+C'
          : '剪切失败，请按 ⌘X / Ctrl+X';
      flash(hint, 3200);
    }
  } catch {
    flash('当前环境不允许脚本操作剪贴板，请用快捷键', 3200);
  }
}

function runAction(action: EditorAction) {
  switch (action) {
    case 'new': void newDoc(); return;
    case 'open': void openDoc(); return;
    case 'save': void saveDoc(); return;
    case 'save-as': void saveAs(); return;
    case 'export-html': void exportHtml(); return;
    case 'export-pdf': void exportPdf(); return;
    case 'find': openFind(); return;
    case 'prefs': prefsOpen.value = !prefsOpen.value; return;
    case 'undo': undoRedo(false); return;
    case 'redo': undoRedo(true); return;
    case 'cut': nativeEdit('cut'); return;
    case 'copy': nativeEdit('copy'); return;
    case 'paste': nativeEdit('paste'); return;
    case 'bold': doInline('bold'); return;
    case 'italic': doInline('italic'); return;
    case 'strike': doInline('strike'); return;
    case 'mark': doInline('mark'); return;
    case 'code': doInline('code'); return;
    case 'link': doLink(); return;
    case 'quote': doQuote(); return;
    case 'ul': doList('ul'); return;
    case 'ol': doList('ol'); return;
    case 'task': doList('task'); return;
    case 'table': doTable(); return;
    case 'code-block': doCodeBlock(); return;
    case 'hr': doHr(); return;
    case 'toggle-mode': toggleMode(); return;
    case 'toggle-focus': toggleFocus(); return;
    case 'toggle-outline': toggleOutline(); return;
    case 'h1': doHeading(1); return;
    case 'h2': doHeading(2); return;
    case 'h3': doHeading(3); return;
    case 'h4': doHeading(4); return;
    case 'h5': doHeading(5); return;
    case 'h6': doHeading(6); return;
  }
}

function onEditorCommand(name: EditorCommand) {
  if (name === 'save') void saveDoc();
  else if (name === 'save-as') void saveAs();
  else if (name === 'open') void openDoc();
  else if (name === 'new') void newDoc();
  else if (name === 'find') openFind();
  else if (name === 'focus') toggleFocus();
}

function onOpenRecent(path: string) {
  void openRecent(path);
}

/* ============================ 导出（独立 HTML / 打印 PDF） ============================ */

function exportBaseName(): string {
  return (fileName.value || '未命名.md').replace(/\.(md|markdown|mdx)$/i, '');
}

let exporting = false;
let printHolder: HTMLElement | null = null;
let printCleanupTimer: ReturnType<typeof setTimeout> | undefined;

function cleanupPrintRoot() {
  if (printCleanupTimer) {
    clearTimeout(printCleanupTimer);
    printCleanupTimer = undefined;
  }
  window.removeEventListener('afterprint', cleanupPrintRoot);
  if (printHolder) {
    printHolder.remove();
    printHolder = null;
  }
}

async function exportHtml() {
  if (exporting) return;
  exporting = true;
  editor.flushEditor();
  try {
    const {prepareExportDoc, buildStandaloneHtml} = await import('../services/markdownExport');
    const root = await prepareExportDoc(content.value, resolveImage);
    const html = await buildStandaloneHtml(root, exportBaseName());
    const name = `${exportBaseName()}.html`;
    if (isTauri.value) {
      const target = await saveDialog({
        title: '导出为独立 HTML',
        defaultPath: filePath.value ? filePath.value.replace(/\.[^.]+$/, '.html') : name,
        filters: [{name: 'HTML 文档', extensions: ['html']}],
      });
      if (!target) return;
      // save_markdown 会尊重已有扩展名，写文件走同一套原子写入逻辑
      const saved = await invoke<SavedMarkdown>('save_markdown', {path: target, content: html});
      flash(`已导出 ${saved.name}`);
    } else {
      const url = URL.createObjectURL(new Blob([html], {type: 'text/html;charset=utf-8'}));
      const a = document.createElement('a');
      a.href = url;
      a.download = name;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      flash(`已导出 ${name}`);
    }
  } catch (e) {
    flash('导出 HTML 失败：' + String(e), 8000);
  } finally {
    exporting = false;
  }
}

async function exportPdf() {
  if (exporting || printHolder) return;
  exporting = true;
  editor.flushEditor();
  try {
    const {prepareExportDoc, mountPrintRoot} = await import('../services/markdownExport');
    // 打印样式强制浅色纸面，图表也统一按亮色出图
    const root = await prepareExportDoc(content.value, resolveImage, {lightMermaid: true});
    cleanupPrintRoot();
    printHolder = mountPrintRoot(root);
    window.addEventListener('afterprint', cleanupPrintRoot);
    // 部分 WebView 不派发 afterprint，兜底清理（打印对话框停留期间不会误删）
    printCleanupTimer = setTimeout(cleanupPrintRoot, 60000);
    await nextTick();
    window.print();
  } catch (e) {
    cleanupPrintRoot();
    flash('打印准备失败：' + String(e), 8000);
  } finally {
    exporting = false;
  }
}

/* ============================ 原生菜单 ============================ */

const MENU_ACTION_MAP: Record<string, EditorAction> = {
  'md:new': 'new',
  'md:open': 'open',
  'md:save': 'save',
  'md:save-as': 'save-as',
  'md:export-html': 'export-html',
  'md:export-pdf': 'export-pdf',
  'md:find': 'find',
  'md:prefs': 'prefs',
  'md:undo': 'undo',
  'edit:undo': 'undo',
  'md:redo': 'redo',
  'edit:redo': 'redo',
  'md:toggle-mode': 'toggle-mode',
  'md:focus': 'toggle-focus',
  'md:toggle-outline': 'toggle-outline',
  'md:bold': 'bold',
  'md:italic': 'italic',
  'md:strike': 'strike',
  'md:mark': 'mark',
  'md:inline-code': 'code',
  'md:link': 'link',
  'md:quote': 'quote',
  'md:ul': 'ul',
  'md:ol': 'ol',
  'md:task': 'task',
  'md:table': 'table',
  'md:code-block': 'code-block',
  'md:hr': 'hr',
  'md:h1': 'h1',
  'md:h2': 'h2',
  'md:h3': 'h3',
  'md:h4': 'h4',
  'md:h5': 'h5',
  'md:h6': 'h6',
};

function onMenuAction(action: string) {
  const mapped = MENU_ACTION_MAP[action.toLowerCase()];
  if (mapped) runAction(mapped);
}

let menuUnlisten: (() => void) | null = null;

/* ============================ 右键菜单 ============================ */

const ctxMenu = ref({open: false, x: 0, y: 0});

function onContextMenu(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  // 输入框（查找栏、偏好面板、下拉菜单）保留系统右键菜单
  if (target?.closest('input, textarea, .md-prefs, .md-find, .md-drop')) return;
  event.preventDefault();
  ctxMenu.value = {open: true, x: event.clientX, y: event.clientY};
}

function onCtxAction(action: EditorAction) {
  ctxMenu.value.open = false;
  runAction(action);
}

/* ============================ 全局交互 ============================ */

function closeMenus(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (ctxMenu.value.open && !target?.closest('.md-ctx')) ctxMenu.value.open = false;
  if (prefsOpen.value && !target?.closest('.md-prefs') && !target?.closest('[data-prefs-toggle]')) prefsOpen.value = false;
}

function onWindowBlur() {
  ctxMenu.value.open = false;
}

function onWindowKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Escape') {
    if (ctxMenu.value.open) {
      event.preventDefault();
      ctxMenu.value.open = false;
      return;
    }
    if (prefsOpen.value) {
      event.preventDefault();
      prefsOpen.value = false;
      return;
    }
    if (findOpen.value) {
      event.preventDefault();
      closeFind();
      return;
    }
    if (focus.value) {
      event.preventDefault();
      toggleFocus();
    }
    return;
  }
  const mod = event.metaKey || event.ctrlKey;
  if (!mod || event.defaultPrevented || event.altKey) return;
  const key = event.key.toLowerCase();
  if (key === 'f' && !event.shiftKey) {
    event.preventDefault();
    openFind();
    return;
  }
  if (key === 'p' && !event.shiftKey) {
    event.preventDefault();
    void exportPdf();
    return;
  }
  if (key === 's') {
    event.preventDefault();
    if (event.shiftKey) void saveAs();
    else void saveDoc();
    return;
  }
  if (key === 'o') { event.preventDefault(); void openDoc(); return; }
  if (key === 'n') { event.preventDefault(); void newDoc(); return; }
  if (event.shiftKey && key === 'p') {
    event.preventDefault();
    toggleFocus();
  }
}

onBeforeRouteLeave(async () => {
  if (!dirty.value) return true;
  return await confirmDiscard();
});

/* ============================ 生命周期 ============================ */

let themeObserver: MutationObserver | null = null;

onMounted(() => {
  try {
    mdAppDark.value = document.documentElement.dataset.theme === 'dark';
  } catch { /* 忽略 */ }
  document.addEventListener('click', closeMenus);
  window.addEventListener('keydown', onWindowKeydown);
  window.addEventListener('blur', onWindowBlur);
  themeObserver = new MutationObserver(() => {
    mdAppDark.value = document.documentElement.dataset.theme === 'dark';
  });
  themeObserver.observe(document.documentElement, {attributes: true, attributeFilter: ['data-theme']});
  if (isTauri.value) {
    void (async () => {
      try {
        const {listen} = await import('@tauri-apps/api/event');
        menuUnlisten = await listen<string>('menu-action', event => onMenuAction(event.payload));
      } catch { /* 浏览器模式无原生菜单 */ }
    })();
  }
});

onBeforeUnmount(() => {
  document.removeEventListener('click', closeMenus);
  window.removeEventListener('keydown', onWindowKeydown);
  window.removeEventListener('blur', onWindowBlur);
  menuUnlisten?.();
  menuUnlisten = null;
  cleanupPrintRoot();
  themeObserver?.disconnect();
  themeObserver = null;
});
</script>

<template>
  <div
    class="md-app"
    :class="{focus, source: mode === 'source'}"
    :data-md-theme="activeTheme.id"
    :data-code-style="mdPrefs.codeStyle"
    :style="themeVars"
    @contextmenu="onContextMenu">
    <!-- 文档操作区：紧凑顶栏，低频文件操作收进菜单 -->
    <MdTopBar
      v-if="!focus"
      :file-name="fileName"
      :file-path="filePath"
      :dirty="dirty"
      :busy="busy"
      :mode="mode"
      :outline-open="outlineOpen"
      :prefs-open="prefsOpen"
      :recent-docs="recentDocs"
      @new="newDoc()"
      @open="openDoc()"
      @save="saveDoc()"
      @save-as="saveAs()"
      @export-html="exportHtml()"
      @export-pdf="exportPdf()"
      @open-recent="onOpenRecent"
      @mode="setMode"
      @toggle-outline="toggleOutline"
      @toggle-focus="toggleFocus"
      @toggle-prefs="prefsOpen = !prefsOpen"/>

    <!-- 专注模式：只留正文与轻量退出入口 -->
    <div v-if="focus" class="md-focus-chip">
      <span>{{ saveHint }}</span>
      <button type="button" title="退出专注（Esc）" @click="toggleFocus()">退出专注</button>
    </div>

    <div class="md-body">
      <!-- 辅助区：目录（可收起；窄窗口以浮层呈现） -->
      <MdOutline
        v-if="!focus && outlineOpen"
        :items="outlineItems"
        :active-id="outlineActiveId"
        @jump="jumpOutlineTo"
        @collapse="setOutlineOpen(false)"/>

      <div class="md-main">
        <!-- 轻量格式工具栏 -->
        <MdToolbar
          v-if="!focus"
          :mode="mode"
          :format="format"
          @heading="doHeading"
          @inline="doInline"
          @list="doList"
          @quote="doQuote()"
          @link="doLink()"
          @image-hint="doImageHint()"
          @table="doTable()"
          @code-block="doCodeBlock()"
          @hr="doHr()"
          @find="openFind()"/>

        <!-- 外部修改提示 -->
        <div v-if="externalChange" class="md-banner" role="alert">
          <span class="md-banner-text">
            文件已在外部被修改（{{ externalChange.modified }}），自动保存已暂停。
            {{ dirty ? '当前有未保存的本地修改，请选择保留哪一份。' : '可以直接重新加载磁盘上的最新内容。' }}
          </span>
          <div class="md-banner-actions">
            <button type="button" class="md-banner-btn" @click="reloadFromExternal()">重新加载</button>
            <button type="button" class="md-banner-btn primary" @click="keepLocalOverwrite()">保留并覆盖</button>
          </div>
        </div>

        <!-- 查找 / 替换 -->
        <MdFindBar
          v-if="findOpen"
          ref="findBar"
          :query="findQuery"
          :replace="replaceWith"
          :info="findInfo"
          :case-sensitive="caseSensitive"
          @update:query="findQuery = $event"
          @update:replace="replaceWith = $event"
          @find="doFind"
          @replace-one="replaceOne"
          @replace-all="replaceAll"
          @toggle-case="toggleCase"
          @close="closeFind"/>

        <!-- 写作区：所见即所得 / 源码 + 预览 -->
        <MarkdownWysiwyg
          v-if="mode === 'wysiwyg'"
          ref="wys"
          :model-value="content"
          :image-resolver="resolveImage"
          @update:model-value="content = $event"
          @outline="onOutline"
          @format="format = $event"
          @paste-image="onPasteImage"
          @command="onEditorCommand"
          @scroll="syncOutlineActive"/>

        <MdSourcePane
          v-else
          ref="source"
          :model-value="content"
          :spellcheck="!!mdPrefs.spellcheck"
          :options="renderOptions"
          :image-resolver="resolveImage"
          :single="focus"
          @update:model-value="content = $event"
          @outline="onOutline"
          @cursor-line="cursorLine = $event"
          @command="onEditorCommand"
          @scroll="syncOutlineActive"/>
      </div>
    </div>

    <!-- 状态栏：字数、保存状态、缩放、提示 -->
    <MdStatusBar
      :words="stats.words"
      :lines="stats.lines"
      :bytes="docBytes"
      :mode="mode"
      :cursor-line="cursorLine"
      :block-label="blockLabel"
      :notice="notice"
      :save-state="saveState"
      :save-hint="saveHint"
      :zoom="mdPrefs.zoom ?? 1"
      @zoom-in="zoomIn"
      @zoom-out="zoomOut"
      @zoom-reset="zoomReset"/>

    <!-- 编辑器偏好抽屉 -->
    <MdPrefsDrawer v-if="prefsOpen" @close="prefsOpen = false" @notify="flash"/>

    <!-- 右键菜单 -->
    <MdContextMenu :open="ctxMenu.open" :x="ctxMenu.x" :y="ctxMenu.y" @action="onCtxAction"/>
  </div>
</template>
