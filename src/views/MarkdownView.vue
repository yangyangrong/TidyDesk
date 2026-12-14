<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue';
import {onBeforeRouteLeave} from 'vue-router';
import {ask, open as openDialog, save as saveDialog} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {
  Bold,
  ChevronRight,
  Code2,
  Columns2,
  FilePlus2,
  Focus,
  Heading1,
  Heading2,
  Image as ImageIcon,
  Italic,
  Link2,
  List,
  ListChecks,
  ListOrdered,
  Minus,
  Quote,
  Save,
  SquareCode,
  Strikethrough,
  Table2,
  Undo2,
  FolderOpen,
} from 'lucide-vue-next';
import {countStats, type OutlineItem, renderMarkdown} from '../services/markdown';

interface MarkdownDoc {
  path: string;
  name: string;
  content: string;
  bytes: number;
  modified: string | null;
}

interface SavedMarkdown {
  path: string;
  name: string;
  bytes: number;
}

interface SavedImage {
  relPath: string;
  absPath: string;
  bytes: number;
}

/* ============================ 文档状态 ============================ */

const content = ref('');
const savedContent = ref('');
const filePath = ref('');
const fileName = ref('未命名.md');
const fileModified = ref('');
const notice = ref('');
const busy = ref(false);
let noticeTimer: ReturnType<typeof setTimeout> | undefined;

/** 提示几秒后自动淡出，状态栏回到「保存状态 · 行号」。 */
function flash(message: string, ms = 4500) {
  notice.value = message;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { notice.value = ''; }, ms);
}

const dirty = computed(() => content.value !== savedContent.value);
const isTauri = computed(() => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window);

/* ============================ 视图状态 ============================ */

const focus = ref(false);
const showPreview = ref(true);
const editorEl = ref<HTMLTextAreaElement | null>(null);
const previewEl = ref<HTMLElement | null>(null);
const cursorLine = ref(1);

/** 输入 → 渲染之间留一点延迟，长文档连续敲字不至于卡住光标。 */
const renderSource = ref('');
let renderTimer: ReturnType<typeof setTimeout> | undefined;

watch(content, value => {
  clearTimeout(renderTimer);
  renderTimer = setTimeout(() => { renderSource.value = value; }, 90);
}, {immediate: true});

const rendered = computed(() => renderMarkdown(renderSource.value));
const outline = computed<OutlineItem[]>(() => rendered.value.outline);
const stats = computed(() => countStats(content.value));

/* ============================ 预览图片解析 ============================ */

/** 相对图片按「文档所在目录」解析成 data URL；同一张图只读一次。 */
const imageCache = new Map<string, string>();

function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

async function resolveImages() {
  await nextTick();
  const root = previewEl.value;
  if (!root) return;
  const base = filePath.value ? dirOf(filePath.value) : '';
  for (const img of Array.from(root.querySelectorAll<HTMLImageElement>('img[data-rel]'))) {
    const rel = img.dataset.rel || '';
    if (!rel || img.dataset.loaded === '1') continue;
    if (!base) {
      img.classList.add('md-img-missing');
      continue;
    }
    const abs = `${base}/${rel.replace(/^\.\//, '')}`;
    const cached = imageCache.get(abs);
    if (cached) {
      img.src = cached;
      img.dataset.loaded = '1';
      continue;
    }
    try {
      const url = await invoke<string>('read_image_data_url', {path: abs});
      imageCache.set(abs, url);
      img.src = url;
      img.dataset.loaded = '1';
    } catch {
      img.classList.add('md-img-missing');
      img.dataset.loaded = '1';
    }
  }
}

watch(() => rendered.value.html, () => { void resolveImages(); });

/* ============================ 打开 / 保存 ============================ */

async function confirmDiscard(): Promise<boolean> {
  const text = '当前文档有未保存的修改，继续会丢失。';
  if (!isTauri.value) return window.confirm(text);
  try {
    return await ask(text, {title: '有未保存的修改', kind: 'warning', okLabel: '放弃修改', cancelLabel: '返回编辑'});
  } catch {
    return window.confirm(text);
  }
}

async function loadDoc(path: string) {
  try {
    const doc = await invoke<MarkdownDoc>('read_markdown', {path});
    content.value = doc.content;
    renderSource.value = doc.content;
    savedContent.value = doc.content;
    filePath.value = doc.path;
    fileName.value = doc.name;
    fileModified.value = doc.modified || '';
    imageCache.clear();
    flash(doc.modified ? `已打开 ${doc.name}（${doc.modified} 修改）` : `已打开 ${doc.name}`);
  } catch (e) {
    flash('打开失败：' + String(e), 8000);
  }
}

async function openDoc() {
  if (!isTauri.value) { notice.value = '浏览器模式无法读取本地文件，请在桌面端使用'; return; }
  if (dirty.value && !(await confirmDiscard())) return;
  try {
    const picked = await openDialog({
      title: '打开 Markdown 文件',
      multiple: false,
      filters: [{name: 'Markdown', extensions: ['md', 'markdown', 'mdx', 'txt']}],
    });
    if (!picked) return;
    await loadDoc(picked as string);
  } catch (e) {
    notice.value = '选择文件失败：' + String(e);
  }
}

async function saveDoc() {
  if (!filePath.value) return saveAs();
  if (!isTauri.value) { notice.value = '浏览器模式无法写文件，请在桌面端使用'; return; }
  busy.value = true;
  try {
    const saved = await invoke<SavedMarkdown>('save_markdown', {path: filePath.value, content: content.value});
    savedContent.value = content.value;
    filePath.value = saved.path;
    fileName.value = saved.name;
    flash(`已保存 ${saved.name}`);
  } catch (e) {
    flash('保存失败：' + String(e), 8000);
  } finally {
    busy.value = false;
  }
}

async function saveAs() {
  if (!isTauri.value) { notice.value = '浏览器模式无法写文件，请在桌面端使用'; return; }
  try {
    const target = await saveDialog({
      title: '保存 Markdown 文件',
      defaultPath: filePath.value || fileName.value,
      filters: [{name: 'Markdown', extensions: ['md']}],
    });
    if (!target) return;
    const saved = await invoke<SavedMarkdown>('save_markdown', {path: target, content: content.value});
    savedContent.value = content.value;
    filePath.value = saved.path;
    fileName.value = saved.name;
    flash(`已保存到 ${saved.path}`);
  } catch (e) {
    flash('另存为失败：' + String(e), 8000);
  }
}

async function newDoc() {
  if (dirty.value && !(await confirmDiscard())) return;
  content.value = '';
  renderSource.value = '';
  savedContent.value = '';
  filePath.value = '';
  fileName.value = '未命名.md';
  fileModified.value = '';
  imageCache.clear();
  flash('已新建空白文档');
  await nextTick();
  editorEl.value?.focus();
}

onBeforeRouteLeave(async () => {
  if (!dirty.value) return true;
  return await confirmDiscard();
});

/* ============================ 编辑操作 ============================ */

interface EditResult {
  text: string;
  start: number;
  end: number;
}

async function applyEdit(transform: (text: string, start: number, end: number) => EditResult) {
  const ta = editorEl.value;
  if (!ta) return;
  const next = transform(content.value, ta.selectionStart, ta.selectionEnd);
  content.value = next.text;
  await nextTick();
  ta.focus();
  ta.setSelectionRange(next.start, next.end);
  syncCursorLine();
}

function wrapSelection(before: string, after = before) {
  void applyEdit((text, start, end) => {
    const sel = text.slice(start, end);
    if (sel.length >= before.length + after.length && sel.startsWith(before) && sel.endsWith(after)) {
      const inner = sel.slice(before.length, sel.length - after.length);
      return {text: text.slice(0, start) + inner + text.slice(end), start, end: start + inner.length};
    }
    return {
      text: text.slice(0, start) + before + sel + after + text.slice(end),
      start: start + before.length,
      end: start + before.length + sel.length,
    };
  });
}

function insertText(snippet: string) {
  void applyEdit((text, start, end) => ({
    text: text.slice(0, start) + snippet + text.slice(end),
    start: start + snippet.length,
    end: start + snippet.length,
  }));
}

/** 行首前缀：选中多行时逐行加/去，便于列表、引用、标题。 */
function prefixLines(prefix: string | ((index: number) => string), pattern: RegExp) {
  void applyEdit((text, start, end) => {
    const lineStart = text.lastIndexOf('\n', start - 1) + 1;
    const lineEndRaw = text.indexOf('\n', end);
    const lineEnd = lineEndRaw === -1 ? text.length : lineEndRaw;
    const block = text.slice(lineStart, lineEnd);
    const lines = block.split('\n');
    const allPrefixed = lines.every(line => !line.trim() || pattern.test(line));
    const next = lines
      .map((line, index) => {
        if (!line.trim()) return line;
        if (allPrefixed) return line.replace(pattern, '');
        return typeof prefix === 'string' ? prefix + line.replace(pattern, '') : prefix(index) + line.replace(pattern, '');
      })
      .join('\n');
    return {text: text.slice(0, lineStart) + next + text.slice(lineEnd), start: lineStart, end: lineStart + next.length};
  });
}

function toggleHeading(level: number) {
  prefixLines(`${'#'.repeat(level)} `, /^#{1,6}\s+/);
}

function toggleQuote() {
  prefixLines('> ', /^>\s?/);
}

function toggleBullet() {
  prefixLines('- ', /^[-*+]\s+/);
}

function toggleOrdered() {
  prefixLines(index => `${index + 1}. `, /^\d{1,9}[.)]\s+/);
}

function toggleTask() {
  prefixLines('- [ ] ', /^[-*+]\s+\[[ xX]\]\s+/);
}

function insertLink() {
  void applyEdit((text, start, end) => {
    const sel = text.slice(start, end) || '链接文字';
    const snippet = `[${sel}](https://)`;
    return {
      text: text.slice(0, start) + snippet + text.slice(end),
      start: start + sel.length + 3,
      end: start + sel.length + 11,
    };
  });
}

function insertTable() {
  insertText('| 列 1 | 列 2 |\n| --- | --- |\n| 内容 | 内容 |\n');
}

function insertCodeBlock() {
  insertText('```js\n\n```\n');
}

/* ============================ 快捷键与列表续行 ============================ */

function currentLine(): {start: number; end: number; text: string} {
  const ta = editorEl.value;
  const text = content.value;
  const pos = ta ? ta.selectionStart : 0;
  const start = text.lastIndexOf('\n', pos - 1) + 1;
  const endRaw = text.indexOf('\n', pos);
  const end = endRaw === -1 ? text.length : endRaw;
  return {start, end, text: text.slice(start, end)};
}

function syncCursorLine() {
  const ta = editorEl.value;
  if (!ta) return;
  cursorLine.value = content.value.slice(0, ta.selectionStart).split('\n').length;
}

/** 在列表项里回车自动续上标记；空项回车则退出列表。 */
function continueList(event: KeyboardEvent) {
  const line = currentLine();
  const match = line.text.match(/^(\s*)([-*+]|\d{1,9}[.)])\s+(\[[ xX]\]\s+)?(.*)$/);
  if (!match) return;
  event.preventDefault();
  const [, indent, marker, task, rest] = match;
  if (!rest.trim()) {
    // 空列表项：整行只留缩进，等于退出列表
    void applyEdit(text => ({
      text: text.slice(0, line.start) + indent + text.slice(line.end),
      start: line.start + indent.length,
      end: line.start + indent.length,
    }));
    return;
  }
  let nextMarker = marker;
  if (/^\d/.test(marker)) {
    const digits = marker.replace(/[.)]$/, '');
    nextMarker = `${Number(digits) + 1}${marker.endsWith(')') ? ')' : '.'}`;
  }
  const snippet = `\n${indent}${nextMarker} ${task ? '[ ] ' : ''}`;
  insertText(snippet);
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  const mod = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();

  if (mod && key === 's') {
    event.preventDefault();
    if (event.shiftKey) void saveAs(); else void saveDoc();
    return;
  }
  if (mod && key === 'o') { event.preventDefault(); void openDoc(); return; }
  if (mod && key === 'n') { event.preventDefault(); void newDoc(); return; }
  if (mod && key === 'b') { event.preventDefault(); wrapSelection('**'); return; }
  if (mod && key === 'i') { event.preventDefault(); wrapSelection('*'); return; }
  if (mod && key === 'e') { event.preventDefault(); wrapSelection('`'); return; }
  if (mod && key === 'k') { event.preventDefault(); insertLink(); return; }
  if (mod && event.shiftKey && key === 'p') { event.preventDefault(); focus.value = !focus.value; return; }
  if (event.key === 'Escape' && focus.value) { focus.value = false; return; }
  if (event.key === 'Tab') { event.preventDefault(); insertText('  '); return; }
  if (event.key === 'Enter' && !event.shiftKey && !event.altKey) continueList(event);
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

async function onPaste(event: ClipboardEvent) {
  const items = event.clipboardData?.items;
  if (!items) return;
  let file: File | null = null;
  for (const item of Array.from(items)) {
    if (item.kind === 'file' && item.type.startsWith('image/')) {
      file = item.getAsFile();
      break;
    }
  }
  if (!file) return;
  event.preventDefault();
  if (!isTauri.value) { notice.value = '浏览器模式无法保存图片，请在桌面端使用'; return; }

  if (!filePath.value) {
    flash('图片要存进文档同目录的 assets，请先保存文档', 8000);
    await saveAs();
    if (!filePath.value) return;
  }
  flash('正在保存图片…', 8000);
  try {
    const dataUrl = await readAsDataUrl(file);
    const saved = await invoke<SavedImage>('save_markdown_image', {docPath: filePath.value, dataBase64: dataUrl});
    insertText(`![](${saved.relPath})`);
    flash(`图片已保存：${saved.relPath}`);
  } catch (e) {
    flash('保存图片失败：' + String(e), 8000);
  }
}

/* ============================ 滚动同步与大纲跳转 ============================ */

/**
 * 双向滚动同步用「时间锁」而不是 rAF：用代码设置 scrollTop 触发的 scroll 事件是异步派发的，
 * rAF 那一帧早于事件到达，锁已经被清掉，于是两侧互相抢着回滚（表现为大纲跳转被弹回顶部）。
 */
let syncLock = 0;

function onEditorScroll() {
  syncCursorLine();
  if (!showPreview.value || focus.value) return;
  const ta = editorEl.value;
  const pane = previewEl.value;
  if (!ta || !pane) return;
  if (performance.now() < syncLock) return;
  const max = ta.scrollHeight - ta.clientHeight;
  const ratio = max > 0 ? ta.scrollTop / max : 0;
  syncLock = performance.now() + 160;
  pane.scrollTop = (pane.scrollHeight - pane.clientHeight) * ratio;
}

function onPreviewScroll() {
  if (!showPreview.value || focus.value) return;
  const ta = editorEl.value;
  const pane = previewEl.value;
  if (!ta || !pane) return;
  if (performance.now() < syncLock) return;
  const pmax = pane.scrollHeight - pane.clientHeight;
  const ratio = pmax > 0 ? pane.scrollTop / pmax : 0;
  syncLock = performance.now() + 160;
  ta.scrollTop = (ta.scrollHeight - ta.clientHeight) * ratio;
}

function jumpTo(item: OutlineItem) {
  const pane = previewEl.value;
  const target = pane?.querySelector<HTMLElement>(`#${item.id}`);
  if (!pane || !target) return;
  // 用相对滚动容器的位移算，别依赖 offsetTop（正文没有定位祖先时会算到整页）
  const offset = target.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
  pane.scrollTo({top: Math.max(0, offset - 12), behavior: 'smooth'});
}

/* ============================ 杂项 ============================ */

const saveLabel = computed(() => (dirty.value ? '保存*' : '保存'));

function fmtBytes(bytes: number): string {
  if (!bytes) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

const docBytes = computed(() => new TextEncoder().encode(content.value).length);

onBeforeUnmount(() => { clearTimeout(renderTimer); clearTimeout(noticeTimer); });
</script>

<template>
  <div class="md-app" :class="{focus, 'no-preview': !showPreview}">
    <!-- 顶部：文件名与文件操作 -->
    <header class="md-bar">
      <div class="md-file">
        <span class="md-name">
          {{ fileName }}
          <i v-if="dirty" class="md-dot" title="有未保存的修改"></i>
        </span>
        <span class="md-path" :title="filePath || '尚未保存到磁盘'">
          {{ filePath || '尚未保存到磁盘' }}
        </span>
      </div>

      <div class="md-actions">
        <button class="md-btn" title="新建（⌘N）" @click="newDoc">
          <FilePlus2 :size="15"/>新建
        </button>
        <button class="md-btn" title="打开（⌘O）" @click="openDoc">
          <FolderOpen :size="15"/>打开
        </button>
        <button class="md-btn primary" :disabled="busy" :title="dirty ? '有未保存的修改（⌘S）' : '保存（⌘S）'" @click="saveDoc">
          <Save :size="15"/>{{ saveLabel }}
        </button>
        <button class="md-btn" title="另存为（⇧⌘S）" @click="saveAs">
          <ChevronRight :size="15"/>另存为
        </button>
        <span class="md-divider"></span>
        <button class="md-btn" title="切换预览（⇧⌘P 进入专注模式）" @click="showPreview = !showPreview">
          <Columns2 :size="15"/>{{ showPreview ? '隐藏预览' : '显示预览' }}
        </button>
        <button class="md-btn" :class="{active: focus}" title="专注模式：只留正文，Esc 退出" @click="focus = !focus">
          <Focus :size="15"/>{{ focus ? '退出专注' : '专注' }}
        </button>
      </div>
    </header>

    <div class="md-body">
      <!-- 大纲 -->
      <aside v-if="!focus && outline.length" class="md-outline">
        <div class="md-outline-head">大纲<span>{{ outline.length }}</span></div>
        <div class="md-outline-list">
          <button
            v-for="item in outline"
            :key="item.id"
            class="md-outline-item"
            :class="`lv${item.level}`"
            :title="item.text"
            @click="jumpTo(item)">
            {{ item.text || '（无标题）' }}
          </button>
        </div>
      </aside>

      <div class="md-panes" :class="{'is-single': focus || !showPreview}">
        <!-- 源码 -->
        <section class="md-editor">
          <div v-if="!focus" class="md-toolbar">
            <button title="一级标题" @click="toggleHeading(1)"><Heading1 :size="15"/></button>
            <button title="二级标题" @click="toggleHeading(2)"><Heading2 :size="15"/></button>
            <span class="md-tool-sep"></span>
            <button title="加粗（⌘B）" @click="wrapSelection('**')"><Bold :size="15"/></button>
            <button title="斜体（⌘I）" @click="wrapSelection('*')"><Italic :size="15"/></button>
            <button title="删除线" @click="wrapSelection('~~')"><Strikethrough :size="15"/></button>
            <button title="行内代码（⌘E）" @click="wrapSelection('`')"><Code2 :size="15"/></button>
            <span class="md-tool-sep"></span>
            <button title="无序列表" @click="toggleBullet"><List :size="15"/></button>
            <button title="有序列表" @click="toggleOrdered"><ListOrdered :size="15"/></button>
            <button title="任务列表" @click="toggleTask"><ListChecks :size="15"/></button>
            <button title="引用" @click="toggleQuote"><Quote :size="15"/></button>
            <span class="md-tool-sep"></span>
            <button title="链接（⌘K）" @click="insertLink"><Link2 :size="15"/></button>
            <button title="图片：直接粘贴到正文即可" @click="notice = '截图后直接 ⌘V 粘贴，图片会存进文档同目录的 assets/'"><ImageIcon :size="15"/></button>
            <button title="表格" @click="insertTable"><Table2 :size="15"/></button>
            <button title="代码块" @click="insertCodeBlock"><SquareCode :size="15"/></button>
            <button title="分隔线" @click="insertText('\n---\n')"><Minus :size="15"/></button>
          </div>

          <div class="md-area-wrap">
            <textarea
              ref="editorEl"
              v-model="content"
              class="md-area"
              spellcheck="false"
              placeholder="在这里开始写 Markdown……&#10;&#10;可以直接粘贴截图，图片会保存到文档同目录的 assets/ 下。"
              @scroll="onEditorScroll"
              @keydown="onKeydown"
              @keyup="syncCursorLine"
              @click="syncCursorLine"
              @paste="onPaste"></textarea>
          </div>
        </section>

        <!-- 预览 -->
        <section v-if="showPreview && !focus" class="md-preview-wrap">
          <div class="md-preview-head">
            <span>预览</span>
            <span class="md-preview-note">{{ stats.words }} 字</span>
          </div>
          <div ref="previewEl" class="md-preview" @scroll="onPreviewScroll">
            <article v-if="rendered.html" class="md-doc" v-html="rendered.html"></article>
            <div v-else class="md-empty">
              <div class="md-empty-art"><Undo2 :size="18"/></div>
              <b>右侧实时渲染</b>
              <span>标题、列表、表格、代码块、引用都会即时呈现；粘贴的截图会自动落到 assets/。</span>
            </div>
          </div>
        </section>
      </div>
    </div>

    <!-- 状态栏 -->
    <footer class="md-status">
      <span>{{ stats.words }} 字</span>
      <span>{{ docBytes ? fmtBytes(docBytes) : '0 B' }}</span>
      <span>{{ stats.lines }} 行</span>
      <span>约 {{ stats.minutes }} 分钟读完</span>
      <span class="md-status-grow"></span>
      <span v-if="notice" class="md-notice">{{ notice }}</span>
      <span v-if="focus" class="md-hint">专注模式 · Esc 退出</span>
      <span v-else class="md-hint">
        {{ dirty ? '未保存' : (filePath ? '已保存' : '草稿') }} · 第 {{ cursorLine }} 行
      </span>
    </footer>
  </div>
</template>

<style scoped>
.md-app {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--canvas);
}

/* ---------- 顶栏 ---------- */
.md-bar {
  flex: 0 0 54px;
  height: 54px;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 0 18px;
  border-bottom: 1px solid var(--line);
  background: color-mix(in srgb, var(--surface) 62%, transparent);
}

.md-file {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.md-name {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--ink);
  white-space: nowrap;
}

.md-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--brand);
}

.md-path {
  font-size: 10px;
  color: var(--muted);
  max-width: 340px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
}

.md-actions {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 4px;
}

.md-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 500;
  cursor: pointer;
  transition: background .15s, color .15s, border-color .15s;
}

.md-btn:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
  color: var(--ink);
}

.md-btn.primary {
  border-color: color-mix(in srgb, var(--brand) 26%, transparent);
  background: color-mix(in srgb, var(--brand) 10%, transparent);
  color: var(--brand);
}

.md-btn.primary:disabled {
  opacity: .55;
  cursor: default;
}

.md-btn.active {
  background: color-mix(in srgb, var(--brand) 14%, transparent);
  color: var(--brand);
}

.md-divider {
  width: 1px;
  height: 16px;
  margin: 0 4px;
  background: var(--line);
}

/* ---------- 主体 ---------- */
.md-body {
  flex: 1;
  min-height: 0;
  display: flex;
}

.md-outline {
  flex: 0 0 208px;
  width: 208px;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--line);
  background: color-mix(in srgb, var(--surface) 46%, transparent);
}

.md-outline-head {
  flex: 0 0 34px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 14px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .08em;
  text-transform: uppercase;
  color: var(--muted);
  border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
}

.md-outline-head span {
  font-weight: 600;
  letter-spacing: 0;
}

.md-outline-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 8px 20px;
  scrollbar-width: thin;
}

.md-outline-item {
  display: block;
  width: 100%;
  padding: 4px 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  text-align: left;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
}

.md-outline-item:hover {
  background: color-mix(in srgb, var(--brand) 8%, transparent);
  color: var(--ink);
}

.md-outline-item.lv1 { color: var(--ink); font-weight: 600; }
.md-outline-item.lv2 { padding-left: 20px; }
.md-outline-item.lv3 { padding-left: 32px; font-size: 11px; }
.md-outline-item.lv4,
.md-outline-item.lv5,
.md-outline-item.lv6 { padding-left: 44px; font-size: 11px; }

/* ---------- 双栏 ---------- */
.md-panes {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
}

.md-panes.is-single {
  grid-template-columns: minmax(0, 1fr);
}

.md-editor {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  border-right: 1px solid var(--line);
}

.md-panes.is-single .md-editor {
  border-right: 0;
}

.md-toolbar {
  flex: 0 0 38px;
  height: 38px;
  display: flex;
  align-items: center;
  gap: 1px;
  padding: 0 10px;
  overflow-x: auto;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
  scrollbar-width: none;
}

.md-toolbar button {
  flex: 0 0 auto;
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}

.md-toolbar button:hover {
  background: color-mix(in srgb, var(--brand) 10%, transparent);
  color: var(--brand);
}

.md-tool-sep {
  flex: 0 0 auto;
  width: 1px;
  height: 15px;
  margin: 0 5px;
  background: var(--line);
}

.md-area-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  justify-content: center;
  overflow: hidden;
}

.md-area {
  flex: 1;
  width: 100%;
  max-width: 820px;
  min-height: 0;
  resize: none;
  border: 0;
  outline: 0;
  padding: 20px 26px 80px;
  background: transparent;
  color: var(--ink);
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, 'Noto Sans Mono CJK SC', monospace;
  font-size: 13px;
  line-height: 1.9;
  tab-size: 2;
  scrollbar-width: thin;
  scrollbar-color: color-mix(in srgb, var(--muted) 34%, transparent) transparent;
}

.md-area::placeholder {
  color: color-mix(in srgb, var(--muted) 74%, transparent);
  line-height: 2;
}

/* ---------- 预览 ---------- */
.md-preview-wrap {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: color-mix(in srgb, var(--surface) 54%, transparent);
}

.md-preview-head {
  flex: 0 0 38px;
  height: 38px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 18px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .08em;
  text-transform: uppercase;
  color: var(--muted);
}

.md-preview-note {
  font-weight: 500;
  letter-spacing: 0;
  text-transform: none;
}

.md-preview {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 22px 30px 90px;
  scrollbar-width: thin;
}

.md-empty {
  max-width: 330px;
  margin: 12vh auto 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  text-align: center;
  color: var(--muted);
}

.md-empty-art {
  width: 44px;
  height: 44px;
  display: grid;
  place-items: center;
  border-radius: 12px;
  border: 1px dashed color-mix(in srgb, var(--brand) 34%, transparent);
  color: color-mix(in srgb, var(--brand) 74%, var(--muted));
  margin-bottom: 2px;
}

.md-empty b {
  font-size: 12.5px;
  color: var(--ink);
}

.md-empty span {
  font-size: 11px;
  line-height: 1.7;
}

/* ---------- 状态栏 ---------- */
.md-status {
  flex: 0 0 30px;
  height: 30px;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 0 16px;
  border-top: 1px solid var(--line);
  background: color-mix(in srgb, var(--surface) 62%, transparent);
  font-size: 10.5px;
  color: var(--muted);
}

.md-status-grow {
  flex: 1;
}

.md-notice {
  color: color-mix(in srgb, var(--brand) 88%, var(--ink));
  max-width: 60%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-hint {
  color: color-mix(in srgb, var(--muted) 88%, transparent);
}

/* ---------- 专注模式 ---------- */
.md-app.focus .md-bar {
  background: transparent;
  border-bottom-color: transparent;
}

.md-app.focus .md-file {
  opacity: .5;
}

.md-app.focus .md-area {
  max-width: 760px;
  padding: 56px 32px 40vh;
  font-size: 14.5px;
  line-height: 2;
}

/* ---------- 预览排版 ---------- */
.md-doc {
  max-width: 760px;
  margin: 0 auto;
  color: var(--ink);
  font-size: 14px;
  line-height: 1.85;
  word-wrap: break-word;
}

.md-doc :deep(h1),
.md-doc :deep(h2),
.md-doc :deep(h3),
.md-doc :deep(h4),
.md-doc :deep(h5),
.md-doc :deep(h6) {
  margin: 1.5em 0 .6em;
  line-height: 1.35;
  font-weight: 650;
  color: var(--ink);
  scroll-margin-top: 12px;
}

.md-doc :deep(h1) { font-size: 1.9em; margin-top: .4em; }
.md-doc :deep(h2) { font-size: 1.45em; padding-bottom: .28em; border-bottom: 1px solid var(--line); }
.md-doc :deep(h3) { font-size: 1.2em; }
.md-doc :deep(h4) { font-size: 1.05em; }
.md-doc :deep(h5),
.md-doc :deep(h6) { font-size: .95em; color: var(--muted); }

.md-doc :deep(p) {
  margin: .72em 0;
}

.md-doc :deep(a) {
  color: var(--brand);
  text-decoration: none;
  border-bottom: 1px solid color-mix(in srgb, var(--brand) 34%, transparent);
}

.md-doc :deep(a:hover) {
  border-bottom-color: var(--brand);
}

.md-doc :deep(strong) { font-weight: 650; }
.md-doc :deep(del) { color: var(--muted); }

.md-doc :deep(.md-mark) {
  padding: 0 2px;
  border-radius: 3px;
  background: color-mix(in srgb, var(--warm) 46%, transparent);
  color: inherit;
}

.md-doc :deep(.md-code) {
  padding: .16em .4em;
  border-radius: 5px;
  background: color-mix(in srgb, var(--brand) 9%, transparent);
  color: color-mix(in srgb, var(--brand) 78%, var(--ink));
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: .86em;
}

.md-doc :deep(ul),
.md-doc :deep(ol) {
  margin: .6em 0;
  padding-left: 1.5em;
}

.md-doc :deep(li) {
  margin: .22em 0;
}

.md-doc :deep(li > ul),
.md-doc :deep(li > ol) {
  margin: .22em 0;
}

.md-doc :deep(.md-li-task) {
  list-style: none;
  margin-left: -1.15em;
}

.md-doc :deep(.md-task) {
  display: inline-flex;
  align-items: flex-start;
  gap: 7px;
}

.md-doc :deep(.md-task input) {
  margin-top: .42em;
  accent-color: var(--brand);
}

.md-doc :deep(blockquote) {
  margin: .9em 0;
  padding: .3em 0 .3em 14px;
  border-left: 3px solid color-mix(in srgb, var(--brand) 40%, transparent);
  color: var(--muted);
}

.md-doc :deep(blockquote p) { margin: .3em 0; }

.md-doc :deep(.md-hr) {
  margin: 1.5em 0;
  border: 0;
  border-top: 1px solid var(--line);
}

.md-doc :deep(.md-fence) {
  margin: .9em 0;
  border: 1px solid var(--line);
  border-radius: 10px;
  overflow: hidden;
  background: color-mix(in srgb, var(--canvas) 70%, var(--surface));
}

.md-doc :deep(.md-fence-bar) {
  display: flex;
  align-items: center;
  padding: 5px 12px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 74%, transparent);
  font-size: 10px;
  letter-spacing: .06em;
  text-transform: uppercase;
  color: var(--muted);
}

.md-doc :deep(.md-pre) {
  margin: 0;
  padding: 12px 14px;
  overflow-x: auto;
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.7;
  tab-size: 2;
}

.md-doc :deep(.md-pre code) {
  font-family: inherit;
  color: var(--ink);
}

.md-doc :deep(.tok-kw) { color: #7a5af8; }
.md-doc :deep(.tok-str) { color: #199a63; }
.md-doc :deep(.tok-num) { color: #c2691a; }
.md-doc :deep(.tok-com) { color: var(--muted); font-style: italic; }

html[data-theme=dark] .md-doc :deep(.tok-kw) { color: #a58bff; }
html[data-theme=dark] .md-doc :deep(.tok-str) { color: #5fd3a0; }
html[data-theme=dark] .md-doc :deep(.tok-num) { color: #f0a76a; }

.md-doc :deep(.md-table-wrap) {
  margin: .9em 0;
  overflow-x: auto;
  border: 1px solid var(--line);
  border-radius: 9px;
}

.md-doc :deep(.md-table) {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}

.md-doc :deep(.md-table th),
.md-doc :deep(.md-table td) {
  padding: 7px 11px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 76%, transparent);
  text-align: left;
}

.md-doc :deep(.md-table th) {
  background: color-mix(in srgb, var(--brand) 6%, transparent);
  font-weight: 600;
  color: var(--ink);
}

.md-doc :deep(.md-table tr:last-child td) {
  border-bottom: 0;
}

.md-doc :deep(.md-img) {
  max-width: 100%;
  border-radius: 8px;
  border: 1px solid var(--line);
  display: block;
  margin: .6em 0;
}

.md-doc :deep(.md-img-missing) {
  min-height: 34px;
  background: repeating-linear-gradient(45deg, transparent, transparent 6px, color-mix(in srgb, var(--line) 60%, transparent) 6px, color-mix(in srgb, var(--line) 60%, transparent) 7px);
}

/* ---------- 窄屏 ---------- */
@media (max-width: 1100px) {
  .md-outline { display: none; }
}

@media (max-width: 900px) {
  .md-panes { grid-template-columns: minmax(0, 1fr); }
  .md-preview-wrap { display: none; }
  .md-btn {
    padding: 0 8px;
  }
}
</style>
