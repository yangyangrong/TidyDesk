<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {onBeforeRouteLeave} from 'vue-router';
import {ask, open as openDialog, save as saveDialog} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {
  Bold,
  Check,
  ChevronDown,
  ChevronRight,
  Code2,
  Download,
  Eye,
  FileCode2,
  FilePlus2,
  Focus,
  FolderOpen,
  Heading,
  Highlighter,
  Image as ImageIcon,
  Italic,
  Link2,
  List,
  ListChecks,
  ListOrdered,
  Minus,
  Palette,
  PenLine,
  Printer,
  Quote,
  Save,
  SquareCode,
  Strikethrough,
  Table2,
} from 'lucide-vue-next';
import {countStats, type OutlineItem, renderMarkdown} from '../services/markdown';
import {mermaidThemeKey, renderMermaidDiagram} from '../services/mermaid';
import {renderMath} from '../services/katex';
import {
  applyMdTheme,
  currentMdThemeId,
  type MdThemeId,
  mdThemes,
  saveMdThemeId,
  syncMdThemeAttrs
} from '../services/mdTheme';
import MarkdownWysiwyg, {type FormatState} from '../components/MarkdownWysiwyg.vue';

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

function flash(message: string, ms = 4500) {
  notice.value = message;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { notice.value = ''; }, ms);
}

const dirty = computed(() => content.value !== savedContent.value);
const isTauri = computed(() => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window);

/* ============================ 视图状态 ============================ */

/** 默认进「所见即所得」：不显示 `#`/`-`/`**`，格式靠工具栏与快捷键 */
const mode = ref<'wysiwyg' | 'source'>('wysiwyg');
const focus = ref(false);
const mdTheme = ref<MdThemeId>(currentMdThemeId());
const wys = ref<InstanceType<typeof MarkdownWysiwyg> | null>(null);
const editorEl = ref<HTMLTextAreaElement | null>(null);
const previewEl = ref<HTMLElement | null>(null);
const cursorLine = ref(1);

const outline = ref<OutlineItem[]>([]);
const format = ref<FormatState>({
  heading: 0, list: '', quote: false, bold: false, italic: false, strike: false, mark: false, code: false, link: false,
});

const stats = computed(() => countStats(content.value));
const docBytes = computed(() => new TextEncoder().encode(content.value).length);
const saveLabel = computed(() => (dirty.value ? '保存*' : '保存'));

/* ---------------- 源码模式的预览渲染 ---------------- */

const renderSource = ref('');
let renderTimer: ReturnType<typeof setTimeout> | undefined;

watch(content, value => {
  if (mode.value !== 'source') return;
  clearTimeout(renderTimer);
  renderTimer = setTimeout(() => { renderSource.value = value; }, 90);
}, {immediate: true});

const rendered = computed(() => renderMarkdown(renderSource.value));

watch(rendered, value => {
  if (mode.value === 'source') outline.value = value.outline;
  void nextTick(() => {
    void resolveImages();
    void resolveMermaid();
    void resolveMath();
  });
});

function setMode(next: 'wysiwyg' | 'source') {
  if (mode.value === next) return;
  flushEditor();
  mode.value = next;
  format.value = {heading: 0, list: '', quote: false, bold: false, italic: false, strike: false, mark: false, code: false, link: false};
  if (next === 'source') {
    renderSource.value = content.value;
    outline.value = renderMarkdown(content.value).outline;
  }
  try { localStorage.setItem('md-mode', next); } catch { /* 隐私模式下忽略 */ }
}

/* ============================ 图片路径解析 ============================ */

const imageCache = new Map<string, string>();

function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

async function resolveImage(rel: string): Promise<string | null> {
  const base = filePath.value ? dirOf(filePath.value) : '';
  if (!base || !rel) return null;
  const abs = `${base}/${rel.replace(/^\.\//, '')}`;
  const cached = imageCache.get(abs);
  if (cached) return cached;
  try {
    const url = await invoke<string>('read_image_data_url', {path: abs});
    imageCache.set(abs, url);
    return url;
  } catch {
    return null;
  }
}

/** 源码模式右侧预览的图片分辨率 */
async function resolveImages() {
  await nextTick();
  const root = previewEl.value;
  if (!root) return;
  for (const img of Array.from(root.querySelectorAll<HTMLImageElement>('img[data-rel]'))) {
    const rel = img.dataset.rel || '';
    if (!rel || img.dataset.loaded === '1') continue;
    img.dataset.loaded = '1';
    const url = await resolveImage(rel);
    if (url) img.src = url;
    else img.classList.add('md-img-missing');
  }
}

let mermaidGeneration = 0;
let themeObserver: MutationObserver | null = null;

/** 源码模式预览：把 mermaid 围栏换成真正的图，源码文件本身不动。 */
async function resolveMermaid() {
  const root = previewEl.value;
  if (!root) return;
  const fences = Array.from(root.querySelectorAll<HTMLElement>('.md-fence[data-lang="mermaid"]'));
  if (!fences.length) return;
  const generation = ++mermaidGeneration;

  for (const fence of fences) {
    const codeEl = fence.querySelector<HTMLElement>('pre.md-pre');
    if (!codeEl || codeEl.dataset.mermaidDone === '1') continue;
    codeEl.dataset.mermaidDone = '1';
    const code = codeEl.textContent || '';
    const html = await renderMermaidDiagram(code);
    if (generation !== mermaidGeneration || !codeEl.isConnected) continue;
    const holder = document.createElement('div');
    holder.className = 'md-mermaid';
    holder.dataset.code = code;
    holder.dataset.theme = mermaidThemeKey();
    holder.innerHTML = html;
    codeEl.replaceWith(holder);
  }
}

/** 主题切换后重画已有图表：源码已经不在 DOM 里，从 data-code 取回。 */
async function rerenderMermaid() {
  const root = previewEl.value;
  if (!root) return;
  const holders = Array.from(root.querySelectorAll<HTMLElement>('.md-mermaid[data-code]'));
  if (!holders.length) return;
  const generation = ++mermaidGeneration;
  for (const holder of holders) {
    const html = await renderMermaidDiagram(holder.dataset.code || '');
    if (generation !== mermaidGeneration || !holder.isConnected) continue;
    holder.dataset.theme = mermaidThemeKey();
    holder.innerHTML = html;
  }
}

let mathGeneration = 0;

/** 源码预览里的块公式与行内公式：占位节点换成 KaTeX 输出，源码文件不动。 */
async function resolveMath() {
  const root = previewEl.value;
  if (!root) return;
  const blocks = Array.from(root.querySelectorAll<HTMLElement>('.md-math-block[data-math]'));
  const inlines = Array.from(root.querySelectorAll<HTMLElement>('.md-math-inline[data-math]'));
  if (!blocks.length && !inlines.length) return;
  const generation = ++mathGeneration;

  for (const node of blocks) {
    if (node.dataset.mathDone === '1') continue;
    node.dataset.mathDone = '1';
    const html = await renderMath(node.dataset.math || '', true);
    if (generation !== mathGeneration || !node.isConnected) continue;
    node.innerHTML = html;
  }
  for (const node of inlines) {
    if (node.dataset.mathDone === '1') continue;
    node.dataset.mathDone = '1';
    const html = await renderMath(node.dataset.math || '', false);
    if (generation !== mathGeneration || !node.isConnected) continue;
    node.innerHTML = html;
  }
}

/** 点脚注引用跳到文末定义。 */
function onPreviewClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  const ref = target?.closest<HTMLElement>('.md-fn-ref');
  if (!ref || !previewEl.value) return;
  const id = ref.dataset.fn || '';
  const item = Array.from(previewEl.value.querySelectorAll<HTMLElement>('.md-fn-item')).find(node => node.dataset.fn === id);
  item?.scrollIntoView({behavior: 'smooth', block: 'center'});
}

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

/** 保存前把编辑器里还没回写的那一点内容落下来 */
function flushEditor() {
  if (mode.value !== 'wysiwyg' || !wys.value) return;
  const text = wys.value.flush();
  if (typeof text === 'string' && text !== content.value) content.value = text;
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
    outline.value = renderMarkdown(doc.content).outline;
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
  flushEditor();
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
  flushEditor();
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
  outline.value = [];
  imageCache.clear();
  flash('已新建空白文档');
  await nextTick();
  wys.value?.focusEditor();
  editorEl.value?.focus();
}

onBeforeRouteLeave(async () => {
  if (!dirty.value) return true;
  return await confirmDiscard();
});

/* ============================ 源码模式的编辑操作 ============================ */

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
    const selected = text.slice(start, end);
    if (selected.length >= before.length + after.length && selected.startsWith(before) && selected.endsWith(after)) {
      const inner = selected.slice(before.length, selected.length - after.length);
      return {text: text.slice(0, start) + inner + text.slice(end), start, end: start + inner.length};
    }
    return {
      text: text.slice(0, start) + before + selected + after + text.slice(end),
      start: start + before.length,
      end: start + before.length + selected.length,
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
        return (typeof prefix === 'string' ? prefix : prefix(index)) + line.replace(pattern, '');
      })
      .join('\n');
    return {text: text.slice(0, lineStart) + next + text.slice(lineEnd), start: lineStart, end: lineStart + next.length};
  });
}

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

function continueList(event: KeyboardEvent) {
  const line = currentLine();
  const match = line.text.match(/^(\s*)([-*+]|\d{1,9}[.)])\s+(\[[ xX]\]\s+)?(.*)$/);
  if (!match) return;
  event.preventDefault();
  const [, indent, marker, task, rest] = match;
  if (!rest.trim()) {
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
  insertText(`\n${indent}${nextMarker} ${task ? '[ ] ' : ''}`);
}

function onSourceKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  const mod = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();

  if (mod && key === 's') { event.preventDefault(); if (event.shiftKey) void saveAs(); else void saveDoc(); return; }
  if (mod && key === 'o') { event.preventDefault(); void openDoc(); return; }
  if (mod && key === 'n') { event.preventDefault(); void newDoc(); return; }
  if (mod && key === 'b') { event.preventDefault(); wrapSelection('**'); return; }
  if (mod && key === 'i') { event.preventDefault(); wrapSelection('*'); return; }
  if (mod && key === 'e') { event.preventDefault(); wrapSelection('`'); return; }
  if (mod && key === 'k') { event.preventDefault(); doLink(); return; }
  if (mod && !event.shiftKey && /^[0-6]$/.test(key)) { event.preventDefault(); doHeading(Number(key)); return; }
  if (mod && event.shiftKey && key === 'p') { event.preventDefault(); focus.value = !focus.value; return; }
  if (event.key === 'Escape' && focus.value) { focus.value = false; return; }
  if (event.key === 'Tab') { event.preventDefault(); insertText('  '); return; }
  if (event.key === 'Enter' && !event.shiftKey && !event.altKey) continueList(event);
}

/* ============================ 工具栏命令（两种模式共用入口） ============================ */

function doHeading(level: number) {
  menuOpen.value = false;
  if (mode.value === 'wysiwyg') { wys.value?.setHeading(level); return; }
  if (level === 0) prefixLines('', /^#{1,6}\s+/);
  else prefixLines(`${'#'.repeat(level)} `, /^#{1,6}\s+/);
}

function doInline(kind: 'bold' | 'italic' | 'strike' | 'mark' | 'code') {
  if (mode.value === 'wysiwyg') { wys.value?.toggleInline(kind); return; }
  const marks: Record<string, string> = {bold: '**', italic: '*', strike: '~~', mark: '==', code: '`'};
  wrapSelection(marks[kind]);
}

function doList(kind: 'ul' | 'ol' | 'task') {
  if (mode.value === 'wysiwyg') { wys.value?.toggleList(kind); return; }
  if (kind === 'ul') prefixLines('- ', /^[-*+]\s+/);
  else if (kind === 'ol') prefixLines(index => `${index + 1}. `, /^\d{1,9}[.)]\s+/);
  else prefixLines('- [ ] ', /^[-*+]\s+\[[ xX]\]\s+/);
}

function doQuote() {
  if (mode.value === 'wysiwyg') { wys.value?.toggleQuote(); return; }
  prefixLines('> ', /^>\s?/);
}

function doLink() {
  if (mode.value === 'wysiwyg') { wys.value?.insertLink(); return; }
  void applyEdit((text, start, end) => {
    const selected = text.slice(start, end) || '链接文字';
    const snippet = `[${selected}](https://)`;
    return {
      text: text.slice(0, start) + snippet + text.slice(end),
      start: start + selected.length + 3,
      end: start + selected.length + 11,
    };
  });
}

function doTable() {
  if (mode.value === 'wysiwyg') { wys.value?.insertTable(); return; }
  insertText('| 列 1 | 列 2 |\n| --- | --- |\n| 内容 | 内容 |\n');
}

function doCodeBlock() {
  if (mode.value === 'wysiwyg') { wys.value?.insertCodeBlock(); return; }
  insertText('```js\n\n```\n');
}

function doHr() {
  if (mode.value === 'wysiwyg') { wys.value?.insertHr(); return; }
  insertText('\n---\n');
}

function doImageHint() {
  flash('直接截图后粘贴到正文，图片会存进文档同目录的 assets/', 8000);
}

/* ============================ 段落格式菜单 ============================ */

const menuOpen = ref(false);

function toggleMenu() {
  menuOpen.value = !menuOpen.value;
}

function closeMenu(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.closest('.md-format')) return;
  if (target?.closest('.md-pick')) return;
  menuOpen.value = false;
  themeMenuOpen.value = false;
  exportMenuOpen.value = false;
}

const headingOptions = [
  {level: 0, label: '正文', hint: '⌘0'},
  {level: 1, label: '一级标题', hint: '⌘1'},
  {level: 2, label: '二级标题', hint: '⌘2'},
  {level: 3, label: '三级标题', hint: '⌘3'},
  {level: 4, label: '四级标题', hint: '⌘4'},
  {level: 5, label: '五级标题', hint: '⌘5'},
];

const headingLabel = computed(() => {
  const level = format.value.heading;
  return headingOptions.find(item => item.level === level)?.label ?? '正文';
});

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
  if (!isTauri.value) { flash('浏览器模式无法保存图片，请在桌面端使用', 8000); return; }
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
    else insertText(`![](${saved.relPath})`);
    flash(`图片已保存：${saved.relPath}`);
  } catch (e) {
    flash('保存图片失败：' + String(e), 8000);
  }
}

/* ============================ 大纲跳转 / 滚动同步 ============================ */

let syncLock = 0;

function jumpTo(item: OutlineItem) {
  if (mode.value === 'wysiwyg') { wys.value?.scrollToHeading(item.id); return; }
  const pane = previewEl.value;
  const target = pane?.querySelector<HTMLElement>(`#${item.id}`);
  if (!pane || !target) return;
  const offset = target.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
  pane.scrollTo({top: Math.max(0, offset - 12), behavior: 'smooth'});
}

function onEditorScroll() {
  syncCursorLine();
  if (mode.value !== 'source' || focus.value) return;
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
  if (mode.value !== 'source' || focus.value) return;
  const ta = editorEl.value;
  const pane = previewEl.value;
  if (!ta || !pane) return;
  if (performance.now() < syncLock) return;
  const pmax = pane.scrollHeight - pane.clientHeight;
  const ratio = pmax > 0 ? pane.scrollTop / pmax : 0;
  syncLock = performance.now() + 160;
  ta.scrollTop = (ta.scrollHeight - ta.clientHeight) * ratio;
}

/* ============================ 文档主题 ============================ */

const themeMenuOpen = ref(false);
const exportMenuOpen = ref(false);

function chooseTheme(id: MdThemeId) {
  mdTheme.value = id;
  saveMdThemeId(id);
  themeMenuOpen.value = false;
  const theme = mdThemes.find(t => t.id === id);
  flash(`文档主题：${theme?.label || id}`);
}

const themeLabel = computed(() => mdThemes.find(t => t.id === mdTheme.value)?.label || '主题');

/* ============================ 导出 ============================ */

function baseName(): string {
  return (fileName.value || '未命名').replace(/\.(md|markdown|mdx|txt)$/i, '') || '未命名';
}

function exportDefaultPath(ext: string): string {
  const dir = dirOf(filePath.value);
  const sep = filePath.value.includes('\\') ? '\\' : '/';
  return `${dir ? dir + sep : ''}${baseName()}.${ext}`;
}

function downloadText(text: string, name: string, mime: string) {
  const url = URL.createObjectURL(new Blob([text], {type: mime}));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

/** 导出单文件 HTML：图片转 data URL、Mermaid 转 SVG、公式字体内嵌。 */
async function exportHtml() {
  flushEditor();
  exportMenuOpen.value = false;
  busy.value = true;
  try {
    const mod = await import('../services/markdownExport');
    const root = await mod.prepareExportDoc(content.value, resolveImage);
    const html = await mod.buildStandaloneHtml(root, baseName(), mdTheme.value);
    if (!isTauri.value) {
      downloadText(html, `${baseName()}.html`, 'text/html;charset=utf-8');
      flash('已下载 HTML（浏览器模式）');
      return;
    }
    const target = await saveDialog({
      title: '导出 HTML',
      defaultPath: exportDefaultPath('html'),
      filters: [{name: 'HTML 网页', extensions: ['html', 'htm']}],
    });
    if (!target) return;
    await invoke('save_markdown', {path: target, content: html});
    flash(`已导出 ${target}`);
  } catch (e) {
    flash('导出失败：' + String(e), 8000);
  } finally {
    busy.value = false;
  }
}

/** PDF：走系统打印对话框，在打印目标里选「另存为 PDF」即可。 */
async function exportPdf() {
  flushEditor();
  exportMenuOpen.value = false;
  try {
    const mod = await import('../services/markdownExport');
    // 纸面打印统一用亮色图表，避免暗色主题的线条在白纸上消失
    const root = await mod.prepareExportDoc(content.value, resolveImage, {lightMermaid: true});
    const holder = mod.mountPrintRoot(root);
    const cleanup = () => {
      holder.remove();
      window.removeEventListener('afterprint', cleanup);
    };
    window.addEventListener('afterprint', cleanup);
    setTimeout(cleanup, 120000);
    window.print();
  } catch (e) {
    flash('准备打印失败：' + String(e), 8000);
  }
}

/* ============================ 杂项 ============================ */

function fmtBytes(bytes: number): string {
  if (!bytes) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function onCommand(name: 'save' | 'save-as' | 'open' | 'new' | 'focus') {
  if (name === 'save') void saveDoc();
  else if (name === 'save-as') void saveAs();
  else if (name === 'open') void openDoc();
  else if (name === 'new') void newDoc();
  else focus.value = !focus.value;
}

/** 窗口级快捷键：焦点不在正文里（点过大纲、点过工具栏）也能 ⌘S 保存 */
function onWindowKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Escape') {
    if (focus.value) {
      focus.value = false;
      return;
    }
    if (menuOpen.value || themeMenuOpen.value || exportMenuOpen.value) {
      menuOpen.value = false;
      themeMenuOpen.value = false;
      exportMenuOpen.value = false;
      return;
    }
  }
  const mod = event.metaKey || event.ctrlKey;
  if (!mod || event.defaultPrevented || event.altKey) return;
  const key = event.key.toLowerCase();
  if (key === 's') {
    event.preventDefault();
    if (event.shiftKey) void saveAs();
    else void saveDoc();
    return;
  }
  if (key === 'o') { event.preventDefault(); void openDoc(); return; }
  if (key === 'n') { event.preventDefault(); void newDoc(); return; }
  if (event.shiftKey && key === 'p') { event.preventDefault(); focus.value = !focus.value; }
}

const blockLabel = computed(() => {
  if (format.value.quote) return '引用';
  if (format.value.heading) return `H${format.value.heading}`;
  if (format.value.list) return '列表';
  return '正文';
});

onMounted(() => {
  try {
    const stored = localStorage.getItem('md-mode');
    if (stored === 'source' || stored === 'wysiwyg') mode.value = stored;
  } catch { /* 忽略 */ }
  if (mode.value === 'source') renderSource.value = content.value;
  document.addEventListener('click', closeMenu);
  window.addEventListener('keydown', onWindowKeydown);
  applyMdTheme(mdTheme.value);
  themeObserver = new MutationObserver(() => {
    syncMdThemeAttrs();
    if (mode.value === 'source') {
      void rerenderMermaid();
      void resolveMath();
    }
  });
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-theme', 'data-md-theme', 'data-md-dark'],
  });
});

onBeforeUnmount(() => {
  clearTimeout(renderTimer);
  clearTimeout(noticeTimer);
  document.removeEventListener('click', closeMenu);
  window.removeEventListener('keydown', onWindowKeydown);
  themeObserver?.disconnect();
  themeObserver = null;
});
</script>

<template>
  <div class="md-app" :class="{focus, source: mode === 'source'}">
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
        <div class="md-pick">
          <button class="md-btn" :class="{active: themeMenuOpen}" title="文档主题（只影响 Markdown 编辑区）"
                  @click.stop="themeMenuOpen = !themeMenuOpen; exportMenuOpen = false">
            <Palette :size="15"/>{{ themeLabel }}
          </button>
          <div v-if="themeMenuOpen" class="md-pick-menu">
            <div class="md-pick-head">文档主题</div>
            <button
              v-for="t in mdThemes"
              :key="t.id"
              class="md-pick-item"
              :class="{on: mdTheme === t.id}"
              @click.stop="chooseTheme(t.id)">
              <span class="md-sw" :style="{'--sw-bg': t.swatch[0], '--sw-ink': t.swatch[1], '--sw-brand': t.swatch[2]}">
                <i></i><i></i><i></i>
              </span>
              <span class="md-pick-text"><b>{{ t.label }}</b><small>{{ t.hint }}</small></span>
              <Check v-if="mdTheme === t.id" :size="13" class="md-menu-check"/>
            </button>
          </div>
        </div>
        <div class="md-pick">
          <button class="md-btn" :class="{active: exportMenuOpen}" title="导出 HTML / PDF"
                  @click.stop="exportMenuOpen = !exportMenuOpen; themeMenuOpen = false">
            <Download :size="15"/>导出
          </button>
          <div v-if="exportMenuOpen" class="md-pick-menu md-export-menu">
            <button class="md-pick-item" @click.stop="exportHtml">
              <FileCode2 :size="15"/>
              <span class="md-pick-text"><b>HTML 网页</b><small>单文件，离线可打开</small></span>
            </button>
            <button class="md-pick-item" @click.stop="exportPdf">
              <Printer :size="15"/>
              <span class="md-pick-text"><b>PDF / 打印</b><small>系统打印，选另存为 PDF</small></span>
            </button>
          </div>
        </div>
        <span class="md-divider"></span>
        <div class="md-seg" role="group" aria-label="编辑模式">
          <button :class="{on: mode === 'wysiwyg'}" title="所见即所得：不显示语法符号" @click="setMode('wysiwyg')">
            <PenLine :size="14"/>可视化
          </button>
          <button :class="{on: mode === 'source'}" title="源码模式：见到 markdown 原文" @click="setMode('source')">
            <Eye :size="14"/>源码
          </button>
        </div>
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

      <div class="md-main">
        <!-- 工具栏 -->
        <div v-if="!focus" class="md-toolbar" @mousedown.prevent>
          <div class="md-format">
            <button class="md-format-trigger" :class="{active: menuOpen || format.heading > 0}" @click.stop="toggleMenu">
              <Heading :size="15"/>
              <span class="md-format-label">{{ headingLabel }}</span>
              <ChevronDown :size="12"/>
            </button>
            <div v-if="menuOpen" class="md-menu">
              <button
                v-for="option in headingOptions"
                :key="option.level"
                class="md-menu-item"
                :class="{on: format.heading === option.level}"
                @click.stop="doHeading(option.level)">
                <span class="md-menu-text" :class="`is-h${option.level}`">{{ option.label }}</span>
                <span class="md-menu-hint">{{ option.hint }}</span>
                <Check v-if="format.heading === option.level" :size="13" class="md-menu-check"/>
              </button>
            </div>
          </div>

          <span class="md-tool-sep"></span>
          <button title="加粗（⌘B）" :class="{active: mode === 'wysiwyg' && format.bold}" @click="doInline('bold')"><Bold :size="15"/></button>
          <button title="斜体（⌘I）" :class="{active: mode === 'wysiwyg' && format.italic}" @click="doInline('italic')"><Italic :size="15"/></button>
          <button title="删除线（⇧⌘X）" :class="{active: mode === 'wysiwyg' && format.strike}" @click="doInline('strike')"><Strikethrough :size="15"/></button>
          <button title="高亮（⇧⌘H）" :class="{active: mode === 'wysiwyg' && format.mark}" @click="doInline('mark')"><Highlighter :size="15"/></button>
          <button title="行内代码（⌘E）" :class="{active: mode === 'wysiwyg' && format.code}" @click="doInline('code')"><Code2 :size="15"/></button>
          <span class="md-tool-sep"></span>
          <button title="无序列表（⇧⌘8）" :class="{active: format.list === 'ul'}" @click="doList('ul')"><List :size="15"/></button>
          <button title="有序列表（⇧⌘7）" :class="{active: format.list === 'ol'}" @click="doList('ol')"><ListOrdered :size="15"/></button>
          <button title="任务列表（⇧⌘9）" :class="{active: format.list === 'task'}" @click="doList('task')"><ListChecks :size="15"/></button>
          <button title="引用（⇧⌘Q）" :class="{active: format.quote}" @click="doQuote"><Quote :size="15"/></button>
          <span class="md-tool-sep"></span>
          <button title="链接（⌘K）" :class="{active: mode === 'wysiwyg' && format.link}" @click="doLink"><Link2 :size="15"/></button>
          <button title="图片：直接粘贴到正文" @click="doImageHint"><ImageIcon :size="15"/></button>
          <button title="表格" @click="doTable"><Table2 :size="15"/></button>
          <button title="代码块" @click="doCodeBlock"><SquareCode :size="15"/></button>
          <button title="分隔线" @click="doHr"><Minus :size="15"/></button>
        </div>

        <!-- 所见即所得 -->
        <MarkdownWysiwyg
          v-if="mode === 'wysiwyg'"
          ref="wys"
          :model-value="content"
          :image-resolver="resolveImage"
          @update:model-value="content = $event"
          @outline="outline = $event"
          @format="format = $event"
          @paste-image="onPasteImage"
          @command="onCommand" />

        <!-- 源码 -->
        <div v-else class="md-panes">
          <section class="md-editor">
            <div class="md-area-wrap">
              <textarea
                ref="editorEl"
                v-model="content"
                class="md-area"
                spellcheck="false"
                placeholder="在这里开始写 Markdown……"
                @scroll="onEditorScroll"
                @keydown="onSourceKeydown"
                @keyup="syncCursorLine"
                @click="syncCursorLine"></textarea>
            </div>
          </section>

          <section v-if="!focus" class="md-preview-wrap">
            <div class="md-preview-head">
              <span>预览</span>
              <span class="md-preview-note">{{ stats.words }} 字</span>
            </div>
            <div ref="previewEl" class="md-preview" @scroll="onPreviewScroll">
              <article v-if="rendered.html" class="md-doc" v-html="rendered.html" @click="onPreviewClick"></article>
              <div v-else class="md-empty">
                <div class="md-empty-art"><PenLine :size="18"/></div>
                <b>左侧源码，右侧实时渲染</b>
                <span>不想看语法符号就切回「可视化」，标题、列表、加粗都用工具栏或快捷键。</span>
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>

    <!-- 状态栏 -->
    <footer class="md-status">
      <span>{{ stats.words }} 字</span>
      <span>{{ docBytes ? fmtBytes(docBytes) : '0 B' }}</span>
      <span>{{ stats.lines }} 行</span>
      <span>{{ mode === 'wysiwyg' ? blockLabel : `第 ${cursorLine} 行` }}</span>
      <span class="md-status-grow"></span>
      <span v-if="notice" class="md-notice">{{ notice }}</span>
      <span v-if="focus" class="md-hint">专注模式 · Esc 退出</span>
      <span v-else class="md-hint">
        {{ dirty ? '未保存' : (filePath ? '已保存' : '草稿') }} · {{ mode === 'wysiwyg' ? '所见即所得' : '源码' }}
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
  max-width: 320px;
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

/* ---------- 模式切换 ---------- */
.md-seg {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: color-mix(in srgb, var(--canvas) 60%, transparent);
}

.md-seg button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 24px;
  padding: 0 9px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
  transition: background .15s, color .15s;
}

.md-seg button:hover {
  color: var(--ink);
}

.md-seg button.on {
  background: color-mix(in srgb, var(--brand) 13%, transparent);
  color: var(--brand);
}

/* ---------- 主体 ---------- */
.md-body {
  flex: 1;
  min-height: 0;
  display: flex;
}

.md-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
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

/* ---------- 工具栏 ---------- */
.md-toolbar {
  flex: 0 0 40px;
  height: 40px;
  display: flex;
  align-items: center;
  gap: 1px;
  padding: 0 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
  background: color-mix(in srgb, var(--surface) 40%, transparent);
  overflow: visible;
}

.md-toolbar > button {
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
  transition: background .15s, color .15s;
}

.md-toolbar > button:hover {
  background: color-mix(in srgb, var(--brand) 10%, transparent);
  color: var(--brand);
}

.md-toolbar > button.active {
  background: color-mix(in srgb, var(--brand) 13%, transparent);
  color: var(--brand);
}

.md-tool-sep {
  flex: 0 0 auto;
  width: 1px;
  height: 15px;
  margin: 0 5px;
  background: var(--line);
}

/* ---------- 段落格式下拉 ---------- */
.md-format {
  position: relative;
  flex: 0 0 auto;
}

.md-format-trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 28px;
  padding: 0 7px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
}

.md-format-trigger:hover,
.md-format-trigger.active {
  background: color-mix(in srgb, var(--brand) 10%, transparent);
  color: var(--brand);
}

.md-format-label {
  min-width: 44px;
  text-align: left;
}

.md-menu {
  position: absolute;
  top: 34px;
  left: 0;
  z-index: 40;
  min-width: 190px;
  padding: 5px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: 0 14px 34px rgb(0 0 0 / 16%);
}

.md-menu-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--ink);
  font-size: 12px;
  cursor: pointer;
}

.md-menu-item:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
}

.md-menu-item.on {
  color: var(--brand);
}

.md-menu-text {
  flex: 1;
  text-align: left;
}

.md-menu-text.is-h1 { font-size: 15px; font-weight: 650; }
.md-menu-text.is-h2 { font-size: 13.5px; font-weight: 600; }
.md-menu-text.is-h3 { font-size: 12.5px; font-weight: 600; }
.md-menu-text.is-h4,
.md-menu-text.is-h5 { font-size: 12px; }

.md-menu-hint {
  font-size: 10px;
  color: var(--muted);
}

.md-menu-check {
  color: var(--brand);
}

/* ---------- 文档主题 / 导出下拉 ---------- */
.md-pick {
  position: relative;
  display: flex;
  align-items: center;
}

.md-pick-menu {
  position: absolute;
  top: 34px;
  right: 0;
  z-index: 40;
  min-width: 232px;
  padding: 6px;
  border: 1px solid var(--line);
  border-radius: 11px;
  background: var(--surface);
  box-shadow: 0 14px 34px rgb(0 0 0 / 16%);
}

.md-pick-head {
  padding: 4px 8px 6px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .08em;
  color: var(--muted);
}

.md-pick-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 6px 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font-size: 12px;
  text-align: left;
  cursor: pointer;
}

.md-pick-item:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
}

.md-pick-item.on {
  color: var(--brand);
}

.md-pick-text {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.md-pick-text b {
  font-size: 12px;
  font-weight: 550;
}

.md-pick-text small {
  font-size: 10px;
  color: var(--muted);
}

.md-sw {
  flex: 0 0 34px;
  width: 34px;
  height: 22px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 3px;
  padding: 0 5px;
  border: 1px solid color-mix(in srgb, var(--sw-ink) 18%, transparent);
  border-radius: 5px;
  background: var(--sw-bg);
}

.md-sw i {
  display: block;
  height: 2px;
  border-radius: 2px;
  background: var(--sw-ink);
  opacity: .6;
}

.md-sw i:first-child {
  width: 62%;
  height: 3px;
  background: var(--sw-brand);
  opacity: 1;
}

.md-sw i:last-child {
  width: 78%;
}

.md-export-menu {
  min-width: 226px;
}

/* ---------- 源码模式 ---------- */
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
  max-width: 340px;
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
  max-width: 56%;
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

.md-app.focus .md-panes,
.md-app.focus .md-panes.is-single {
  grid-template-columns: minmax(0, 1fr);
}

.md-app.focus .md-area {
  max-width: 760px;
  padding: 56px 32px 40vh;
  font-size: 14.5px;
  line-height: 2;
}

/* ---------- 窄屏 ---------- */
@media (max-width: 1100px) {
  .md-outline { display: none; }
}

@media (max-width: 900px) {
  .md-panes { grid-template-columns: minmax(0, 1fr); }
  .md-preview-wrap { display: none; }
  .md-btn { padding: 0 8px; }
  .md-format-label { display: none; }
}
</style>
