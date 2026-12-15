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
  ClipboardPaste,
  Clock,
  Code2,
  Copy,
  Eye,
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
  PenLine,
  Quote,
  Redo2,
  RotateCcw,
  Save,
  Scissors,
  Search,
  SlidersHorizontal,
  SquareCode,
  Strikethrough,
  Table2,
  Trash2,
  Undo2,
  Upload,
  X,
} from 'lucide-vue-next';
import {countStats, type OutlineItem, renderMarkdown} from '../services/markdown';
import {mermaidThemeKey, renderMermaidDiagram} from '../services/mermaid';
import {renderMath} from '../services/katex';
import MarkdownWysiwyg, {type FormatState} from '../components/MarkdownWysiwyg.vue';
import {pendingOpenPath} from '../services/mdOpen';
import {
  addCustomTheme,
  allThemes,
  currentTheme,
  editorCssVars,
  mdAppDark,
  mdPrefs,
  mdRenderOptions,
  removeCustomTheme,
  resetMdPrefs,
  type MdThemeDef,
} from '../services/mdThemes';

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

interface FileStamp {
  modifiedMs: number;
  size: number;
  modified: string;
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

/* ============================ 外观偏好 / 主题模板 ============================ */

const prefsOpen = ref(false);
const recentOpen = ref(false);
const themeFileInput = ref<HTMLInputElement | null>(null);
const themeVars = computed(() => editorCssVars());
const activeTheme = computed(() => currentTheme());
const themes = computed(() => allThemes());

function themePalette(theme: MdThemeDef) {
  return theme.auto && mdAppDark.value && theme.dark ? theme.dark : theme.light;
}

function isDarkTheme(theme: MdThemeDef): boolean {
  const hex = themePalette(theme).canvas.replace('#', '');
  if (!/^[0-9a-f]{6}$/i.test(hex)) return false;
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  return r * 0.299 + g * 0.587 + b * 0.114 < 128;
}

function themeCardStyle(theme: MdThemeDef) {
  const p = themePalette(theme);
  return {background: p.canvas, color: p.ink, borderColor: p.line};
}

function themeDotStyle(theme: MdThemeDef) {
  return {background: themePalette(theme).brand};
}

let customStyleEl: HTMLStyleElement | null = null;
watch(
  () => activeTheme.value.css,
  css => {
    if (!css) {
      customStyleEl?.remove();
      customStyleEl = null;
      return;
    }
    if (!customStyleEl) {
      customStyleEl = document.createElement('style');
      customStyleEl.dataset.mdThemeStyle = activeTheme.value.id;
      document.head.appendChild(customStyleEl);
    }
    customStyleEl.dataset.mdThemeStyle = activeTheme.value.id;
    customStyleEl.textContent = css;
  },
  {immediate: true},
);

async function onThemeFile(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  try {
    const text = await file.text();
    const theme = addCustomTheme(text);
    flash(`已导入并应用主题「${theme.name}」`, 3200);
  } catch (e) {
    flash('导入主题失败：' + (e instanceof Error ? e.message : String(e)), 6000);
  }
}

function dropCustomTheme(id: string) {
  removeCustomTheme(id);
  flash('已移除自定义主题', 2500);
}

function restorePrefs() {
  resetMdPrefs();
  flash('已恢复默认编辑器偏好', 2500);
}

/* ============================ 最近打开 ============================ */

interface RecentDoc {
  path: string;
  name: string;
  openedAt: number;
}

const RECENT_KEY = 'tidydesk-md-recent';

function readRecent(): RecentDoc[] {
  try {
    const raw = JSON.parse(localStorage.getItem(RECENT_KEY) || '[]');
    if (!Array.isArray(raw)) return [];
    return raw
      .filter((item): item is RecentDoc => Boolean(item) && typeof item.path === 'string' && typeof item.name === 'string')
      .slice(0, 10);
  } catch {
    return [];
  }
}

function saveRecent(list: RecentDoc[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch { /* 忽略 */ }
}

const recentDocs = ref<RecentDoc[]>(readRecent());

function rememberRecent(path: string, name: string) {
  if (!path) return;
  const next = [{path, name: name || '未命名.md', openedAt: Date.now()}, ...recentDocs.value.filter(doc => doc.path !== path)].slice(0, 10);
  recentDocs.value = next;
  saveRecent(next);
}

function forgetRecent(path: string) {
  const next = recentDocs.value.filter(doc => doc.path !== path);
  if (next.length !== recentDocs.value.length) {
    recentDocs.value = next;
    saveRecent(next);
  }
}

async function openRecent(path: string) {
  recentOpen.value = false;
  if (!isTauri.value) return;
  if (dirty.value && !(await confirmDiscard())) return;
  await loadDoc(path);
}

async function openFromSystem(path: string) {
  if (!isTauri.value || !path) return;
  if (dirty.value && !(await confirmDiscard())) return;
  recentOpen.value = false;
  await loadDoc(path);
}

watch(
  pendingOpenPath,
  path => {
    if (!path) return;
    pendingOpenPath.value = null;
    void openFromSystem(path);
  },
  {immediate: true},
);

/* ============================ 右键菜单 ============================ */

const ctxMenu = ref({open: false, x: 0, y: 0});
const ctxEl = ref<HTMLElement | null>(null);

function onContextMenu(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  // 输入框（查找栏、偏好面板）保留系统右键菜单
  if (target?.closest('input, textarea, .md-prefs, .md-find, .md-drop')) return;
  event.preventDefault();
  ctxMenu.value = {open: true, x: event.clientX, y: event.clientY};
  void nextTick(() => {
    const el = ctxEl.value;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    ctxMenu.value = {
      open: true,
      x: Math.max(8, Math.min(ctxMenu.value.x, window.innerWidth - rect.width - 8)),
      y: Math.max(8, Math.min(ctxMenu.value.y, window.innerHeight - rect.height - 8)),
    };
  });
}

function closeCtx() {
  ctxMenu.value.open = false;
}

function ctxRun(run: () => void) {
  ctxMenu.value.open = false;
  run();
}

function nativeEdit(kind: 'cut' | 'copy' | 'paste') {
  ctxMenu.value.open = false;
  try {
    const ok = document.execCommand(kind);
    if (!ok) {
      const hint = kind === 'paste' ? '脚本粘贴被系统拦截，请直接按 ⌘V / Ctrl+V' : kind === 'copy' ? '复制失败，请按 ⌘C / Ctrl+C' : '剪切失败，请按 ⌘X / Ctrl+X';
      flash(hint, 3200);
    }
  } catch {
    flash('当前环境不允许脚本操作剪贴板，请用快捷键', 3200);
  }
}

function undoRedo(redo: boolean) {
  if (mode.value === 'wysiwyg') {
    if (redo) wys.value?.redo();
    else wys.value?.undo();
    return;
  }
  const ta = editorEl.value;
  if (!ta) return;
  ta.focus();
  try {
    document.execCommand(redo ? 'redo' : 'undo');
  } catch { /* 忽略 */ }
}

/* ============================ 原生菜单事件 ============================ */

function onMenuAction(action: string) {
  const key = action.toLowerCase();
  if (key === 'md:new') { void newDoc(); return; }
  if (key === 'md:open') { void openDoc(); return; }
  if (key === 'md:save') { void saveDoc(); return; }
  if (key === 'md:save-as') { void saveAs(); return; }
  if (key === 'md:find') { openFind(); return; }
  if (key === 'md:prefs') { prefsOpen.value = !prefsOpen.value; return; }
  if (key === 'md:undo' || key === 'edit:undo') { undoRedo(false); return; }
  if (key === 'md:redo' || key === 'edit:redo') { undoRedo(true); return; }
  if (key === 'md:toggle-mode') { setMode(mode.value === 'wysiwyg' ? 'source' : 'wysiwyg'); return; }
  if (key === 'md:focus') { focus.value = !focus.value; return; }
  if (key === 'md:bold') { doInline('bold'); return; }
  if (key === 'md:italic') { doInline('italic'); return; }
  if (key === 'md:strike') { doInline('strike'); return; }
  if (key === 'md:mark') { doInline('mark'); return; }
  if (key === 'md:inline-code') { doInline('code'); return; }
  if (key === 'md:link') { doLink(); return; }
  if (key === 'md:quote') { doQuote(); return; }
  if (key === 'md:ul') { doList('ul'); return; }
  if (key === 'md:ol') { doList('ol'); return; }
  if (key === 'md:task') { doList('task'); return; }
  if (key === 'md:table') { doTable(); return; }
  if (key === 'md:code-block') { doCodeBlock(); return; }
  if (key === 'md:hr') { doHr(); return; }
  if (/^md:h[0-6]$/.test(key)) { doHeading(Number(key.slice(4))); return; }
}

let menuUnlisten: (() => void) | null = null;

/* ============================ 自动保存 / 外部修改检测 ============================ */

const EXTERNAL_POLL_MS = 2600;
const autoSaveLabel = ref('');
const externalChange = ref<{modified: string} | null>(null);
let fileStamp: FileStamp | null = null;
let autoSaveTimer: ReturnType<typeof setTimeout> | undefined;
let stampTimer: number | undefined;
let saveInFlight = false;
let stampChecking = false;

/* ============================ 查找 / 替换 ============================ */

const findOpen = ref(false);
const findQuery = ref('');
const replaceWith = ref('');
const caseSensitive = ref(false);
const findInfo = ref({current: 0, total: 0});
const findInput = ref<HTMLInputElement | null>(null);

/* ============================ 视图状态 ============================ */

/** 默认进「所见即所得」：不显示 `#`/`-`/`**`，格式靠工具栏与快捷键 */
const mode = ref<'wysiwyg' | 'source'>('wysiwyg');
const focus = ref(false);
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
const saveHint = computed(() => {
  if (dirty.value) {
    if (!filePath.value) return '草稿';
    return autoSaveOff() ? '未保存' : '未保存（即将自动保存）';
  }
  return autoSaveLabel.value || (filePath.value ? '已保存' : '草稿');
});

/* ---------------- 源码模式的预览渲染 ---------------- */

const renderSource = ref('');
let renderTimer: ReturnType<typeof setTimeout> | undefined;

watch(content, value => {
  if (mode.value !== 'source') return;
  clearTimeout(renderTimer);
  renderTimer = setTimeout(() => { renderSource.value = value; }, 90);
}, {immediate: true});

const rendered = computed(() => renderMarkdown(renderSource.value, mdRenderOptions()));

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
  findInfo.value = {current: 0, total: 0};
  format.value = {heading: 0, list: '', quote: false, bold: false, italic: false, strike: false, mark: false, code: false, link: false};
  if (next === 'source') {
    renderSource.value = content.value;
    outline.value = renderMarkdown(content.value, mdRenderOptions()).outline;
  }
  try { localStorage.setItem('md-mode', next); } catch { /* 隐私模式下忽略 */ }
}

/* ============================ 图片路径解析 ============================ */

const imageCache = new Map<string, string>();

function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

/**
 * 图片地址 → 本地绝对路径：
 * - `file:///...`（含 Windows `file:///C:/...` 与百分号编码）解成文件路径；
 * - 已是绝对路径（`/a/b.png`、`C:\a\b.png`）直接用，不要求与文档同目录；
 * - 其余按文档所在目录解析相对路径（`assets/x.png`、`../pic/x.png`）。
 */
function resolveLocalImagePath(rel: string): string | null {
  let raw = rel.trim();
  if (!raw) return null;
  if (/^file:\/\//i.test(raw)) {
    try {
      const parsed = new URL(raw);
      raw = decodeURIComponent(parsed.pathname || '');
      if (parsed.host && parsed.host !== 'localhost') raw = `//${parsed.host}${raw}`;
      if (/^\/[A-Za-z]:[\\/]/.test(raw)) raw = raw.slice(1);
    } catch {
      return null;
    }
    if (!raw) return null;
  }
  if (raw.startsWith('/') || /^[A-Za-z]:[\\/]/.test(raw) || raw.startsWith('\\\\')) return raw;
  const base = filePath.value ? dirOf(filePath.value) : '';
  if (!base) return null;
  return `${base}/${raw.replace(/^\.\//, '')}`;
}

async function resolveImage(rel: string): Promise<string | null> {
  const abs = resolveLocalImagePath(rel);
  if (!abs) return null;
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
  const fences = Array.from(root.querySelectorAll<HTMLElement>('.md-fence.md-mermaid-fence'));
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

async function fetchFileStamp(path: string): Promise<FileStamp | null> {
  if (!isTauri.value || !path) return null;
  try {
    return await invoke<FileStamp>('markdown_stamp', {path});
  } catch {
    return null;
  }
}

function autoSaveDelayMs(): number {
  const sec = Number(mdPrefs.autoSaveSec);
  return Number.isFinite(sec) && sec > 0 ? Math.round(sec * 1000) : 0;
}

function autoSaveOff(): boolean {
  return autoSaveDelayMs() <= 0;
}

function cancelAutoSave() {
  clearTimeout(autoSaveTimer);
  autoSaveTimer = undefined;
}

function scheduleAutoSave() {
  if (!isTauri.value || !filePath.value || externalChange.value) return;
  cancelAutoSave();
  const delay = autoSaveDelayMs();
  if (delay <= 0) return;
  autoSaveTimer = setTimeout(() => {
    autoSaveTimer = undefined;
    void autoSaveNow();
  }, delay);
}

watch(
  () => mdPrefs.autoSaveSec,
  () => {
    if (autoSaveOff()) {
      cancelAutoSave();
      return;
    }
    if (dirty.value && filePath.value && isTauri.value && !externalChange.value) scheduleAutoSave();
  },
);

async function autoSaveNow() {
  if (!isTauri.value || !filePath.value || saveInFlight || busy.value || externalChange.value) return;
  flushEditor();
  if (!dirty.value) return;
  const path = filePath.value;
  const snapshot = content.value;
  saveInFlight = true;
  try {
    const saved = await invoke<SavedMarkdown>('save_markdown', {path, content: snapshot});
    if (filePath.value !== path) return;
    savedContent.value = snapshot;
    filePath.value = saved.path;
    fileName.value = saved.name;
    fileStamp = await fetchFileStamp(saved.path);
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, '0');
    const mm = String(now.getMinutes()).padStart(2, '0');
    autoSaveLabel.value = `已自动保存 ${hh}:${mm}`;
  } catch (e) {
    autoSaveLabel.value = '自动保存失败';
    flash('自动保存失败：' + String(e), 8000);
  } finally {
    saveInFlight = false;
    if (dirty.value && filePath.value && isTauri.value && !externalChange.value && autoSaveLabel.value !== '自动保存失败') {
      scheduleAutoSave();
    }
  }
}

/** 轻量轮询文件指纹：发现磁盘上的文件被别的程序改了，暂停自动保存并提示冲突。 */
async function checkExternalChange() {
  if (!isTauri.value || !filePath.value || stampChecking || saveInFlight || busy.value || externalChange.value) return;
  stampChecking = true;
  const path = filePath.value;
  const baseline = fileStamp;
  try {
    const stamp = await fetchFileStamp(path);
    if (!stamp || filePath.value !== path || fileStamp !== baseline || saveInFlight || busy.value) return;
    if (!baseline) {
      fileStamp = stamp;
      return;
    }
    if (stamp.modifiedMs !== baseline.modifiedMs || stamp.size !== baseline.size) {
      externalChange.value = {modified: stamp.modified};
      cancelAutoSave();
    }
  } finally {
    stampChecking = false;
  }
}

async function reloadFromExternal() {
  if (!filePath.value) return;
  cancelAutoSave();
  try {
    const doc = await invoke<MarkdownDoc>('read_markdown', {path: filePath.value});
    content.value = doc.content;
    renderSource.value = doc.content;
    savedContent.value = doc.content;
    filePath.value = doc.path;
    fileName.value = doc.name;
    fileModified.value = doc.modified || '';
    imageCache.clear();
    outline.value = renderMarkdown(doc.content, mdRenderOptions()).outline;
    fileStamp = await fetchFileStamp(doc.path);
    externalChange.value = null;
    autoSaveLabel.value = '';
    flash(`已重新加载 ${doc.name}`, 3000);
  } catch (e) {
    flash('重新加载失败：' + String(e), 8000);
  }
}

async function keepLocalOverwrite() {
  externalChange.value = null;
  fileStamp = await fetchFileStamp(filePath.value);
  await saveDoc();
}

watch(content, value => {
  if (!isTauri.value || !filePath.value || externalChange.value) return;
  if (value !== savedContent.value) scheduleAutoSave();
  else cancelAutoSave();
});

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

async function loadDoc(path: string): Promise<boolean> {
  cancelAutoSave();
  try {
    const doc = await invoke<MarkdownDoc>('read_markdown', {path});
    content.value = doc.content;
    renderSource.value = doc.content;
    savedContent.value = doc.content;
    filePath.value = doc.path;
    fileName.value = doc.name;
    fileModified.value = doc.modified || '';
    externalChange.value = null;
    autoSaveLabel.value = '';
    imageCache.clear();
    outline.value = renderMarkdown(doc.content, mdRenderOptions()).outline;
    fileStamp = await fetchFileStamp(doc.path);
    rememberRecent(doc.path, doc.name);
    flash(doc.modified ? `已打开 ${doc.name}（${doc.modified} 修改）` : `已打开 ${doc.name}`);
    return true;
  } catch (e) {
    forgetRecent(path);
    flash('打开失败：' + String(e), 8000);
    return false;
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
  cancelAutoSave();
  busy.value = true;
  saveInFlight = true;
  const path = filePath.value;
  const snapshot = content.value;
  try {
    const saved = await invoke<SavedMarkdown>('save_markdown', {path, content: snapshot});
    if (filePath.value === path) {
      savedContent.value = snapshot;
      filePath.value = saved.path;
      fileName.value = saved.name;
      externalChange.value = null;
      autoSaveLabel.value = '';
      fileStamp = await fetchFileStamp(saved.path);
      flash(`已保存 ${saved.name}`);
    }
  } catch (e) {
    flash('保存失败：' + String(e), 8000);
  } finally {
    busy.value = false;
    saveInFlight = false;
    if (dirty.value) scheduleAutoSave();
  }
}

async function saveAs() {
  flushEditor();
  if (!isTauri.value) { notice.value = '浏览器模式无法写文件，请在桌面端使用'; return; }
  cancelAutoSave();
  try {
    const target = await saveDialog({
      title: '保存 Markdown 文件',
      defaultPath: filePath.value || fileName.value,
      filters: [{name: 'Markdown', extensions: ['md']}],
    });
    if (!target) return;
    const snapshot = content.value;
    saveInFlight = true;
    const saved = await invoke<SavedMarkdown>('save_markdown', {path: target, content: snapshot});
    savedContent.value = snapshot;
    filePath.value = saved.path;
    fileName.value = saved.name;
    externalChange.value = null;
    autoSaveLabel.value = '';
    fileStamp = await fetchFileStamp(saved.path);
    flash(`已保存到 ${saved.path}`);
    if (dirty.value) scheduleAutoSave();
  } catch (e) {
    flash('另存为失败：' + String(e), 8000);
  } finally {
    saveInFlight = false;
  }
}

async function newDoc() {
  if (dirty.value && !(await confirmDiscard())) return;
  cancelAutoSave();
  content.value = '';
  renderSource.value = '';
  savedContent.value = '';
  filePath.value = '';
  fileName.value = '未命名.md';
  fileModified.value = '';
  externalChange.value = null;
  autoSaveLabel.value = '';
  fileStamp = null;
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

  if (mod && key === 'f') { event.preventDefault(); openFind(); return; }
  if (event.key === 'Escape' && findOpen.value) { event.preventDefault(); closeFind(); return; }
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

/* ============================ 查找 / 替换 ============================ */

function openFind() {
  findOpen.value = true;
  void nextTick(() => {
    findInput.value?.focus();
    findInput.value?.select();
  });
}

function closeFind() {
  findOpen.value = false;
  findInfo.value = {current: 0, total: 0};
  if (mode.value === 'wysiwyg') wys.value?.focusEditor();
  else editorEl.value?.focus();
}

function onFindQueryInput() {
  findInfo.value = {current: 0, total: 0};
}

function toggleCaseSensitive() {
  caseSensitive.value = !caseSensitive.value;
  findInfo.value = {current: 0, total: 0};
}

function onFindKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Enter') {
    event.preventDefault();
    doFind(event.shiftKey);
  } else if (event.key === 'Escape') {
    event.preventDefault();
    closeFind();
  }
}

function doFind(backwards: boolean) {
  const query = findQuery.value;
  if (!query) return;
  if (mode.value === 'wysiwyg') {
    const result = wys.value?.findNext(query, caseSensitive.value, backwards);
    if (result) findInfo.value = {current: result.current, total: result.total};
    return;
  }
  sourceFindNext(backwards);
}

function sourceTextMatches(): number[] {
  const text = content.value;
  const query = findQuery.value;
  if (!text || !query) return [];
  const haystack = caseSensitive.value ? text : text.toLowerCase();
  const needle = caseSensitive.value ? query : query.toLowerCase();
  const out: number[] = [];
  let from = 0;
  while (from <= haystack.length - needle.length) {
    const idx = haystack.indexOf(needle, from);
    if (idx < 0) break;
    out.push(idx);
    from = idx + Math.max(1, needle.length);
  }
  return out;
}

function scrollTextareaToOffset(ta: HTMLTextAreaElement, pos: number) {
  const line = content.value.slice(0, pos).split('\n').length;
  const lineHeight = parseFloat(getComputedStyle(ta).lineHeight) || 22;
  const target = Math.max(0, (line - 5) * lineHeight);
  if (Math.abs(ta.scrollTop - target) > lineHeight) ta.scrollTop = target;
}

function sourceFindNext(backwards: boolean) {
  const ta = editorEl.value;
  if (!ta) return;
  const matches = sourceTextMatches();
  if (!matches.length) {
    findInfo.value = {current: 0, total: 0};
    return;
  }
  const length = findQuery.value.length;
  const selStart = ta.selectionStart;
  const selEnd = ta.selectionEnd;
  const exact = matches.findIndex(start => start === selStart && selEnd === selStart + length);
  let index = -1;
  if (exact >= 0) {
    index = backwards ? exact - 1 : exact + 1;
  } else if (backwards) {
    for (let i = matches.length - 1; i >= 0; i -= 1) {
      if (matches[i] <= selStart) {
        index = i;
        break;
      }
    }
    if (index < 0) index = matches.length - 1;
  } else {
    for (let i = 0; i < matches.length; i += 1) {
      if (matches[i] >= selStart) {
        index = i;
        break;
      }
    }
    if (index < 0) index = 0;
  }
  index = ((index % matches.length) + matches.length) % matches.length;
  const start = matches[index];
  ta.focus();
  ta.setSelectionRange(start, start + length);
  scrollTextareaToOffset(ta, start);
  syncCursorLine();
  findInfo.value = {current: index + 1, total: matches.length};
}

async function sourceReplaceCurrent() {
  const ta = editorEl.value;
  const query = findQuery.value;
  if (!ta || !query) return;
  const matches = sourceTextMatches();
  if (!matches.length) {
    findInfo.value = {current: 0, total: 0};
    return;
  }
  const start = ta.selectionStart;
  const end = ta.selectionEnd;
  const exact = matches.some(pos => pos === start && end === start + query.length);
  if (exact) {
    const replacement = replaceWith.value;
    await applyEdit((text, s, e) => ({
      text: text.slice(0, s) + replacement + text.slice(e),
      start: s + replacement.length,
      end: s + replacement.length,
    }));
  }
  sourceFindNext(false);
}

async function sourceReplaceAllMatches() {
  const query = findQuery.value;
  if (!query) return;
  const matches = sourceTextMatches();
  if (!matches.length) {
    findInfo.value = {current: 0, total: 0};
    flash('没有可替换的匹配项', 2000);
    return;
  }
  const replacement = replaceWith.value;
  let next = content.value;
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    const start = matches[i];
    next = next.slice(0, start) + replacement + next.slice(start + query.length);
  }
  content.value = next;
  await nextTick();
  const ta = editorEl.value;
  if (ta) {
    const pos = Math.min(matches[0], next.length);
    ta.focus();
    ta.setSelectionRange(pos, pos);
    scrollTextareaToOffset(ta, pos);
    syncCursorLine();
  }
  findInfo.value = {current: 0, total: 0};
  flash(`已替换 ${matches.length} 处`, 2500);
}

async function replaceOne() {
  const query = findQuery.value;
  if (!query) return;
  if (mode.value !== 'wysiwyg') {
    await sourceReplaceCurrent();
    return;
  }
  const result = wys.value?.replaceCurrent(query, replaceWith.value, caseSensitive.value);
  if (result) findInfo.value = {current: result.current, total: result.total};
}

/** 从查找栏跳到正文后，连续按 Enter 仍应「下一个」而不是在正文里换行 */
function onFindGlobalKeydown(event: KeyboardEvent) {
  if (!findOpen.value || event.key !== 'Enter' || event.isComposing) return;
  const target = event.target as HTMLElement | null;
  if (!target || target.closest('.md-find')) return;
  if (!target.closest('.wb-host, .md-area')) return;
  event.preventDefault();
  event.stopPropagation();
  doFind(event.shiftKey);
}

async function replaceEverywhere() {
  const query = findQuery.value;
  if (!query) return;
  if (mode.value !== 'wysiwyg') {
    await sourceReplaceAllMatches();
    return;
  }
  const count = wys.value?.replaceAllInDoc(query, replaceWith.value, caseSensitive.value) ?? 0;
  findInfo.value = {current: 0, total: 0};
  flash(count ? `已替换 ${count} 处` : '没有可替换的匹配项', 2500);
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
  if (!target?.closest('.md-format')) menuOpen.value = false;
  if (!target?.closest('.md-recent')) recentOpen.value = false;
  if (!target?.closest('.md-prefs') && !target?.closest('[data-prefs-toggle]')) prefsOpen.value = false;
  if (!target?.closest('.md-ctx')) ctxMenu.value.open = false;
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

/* ============================ 杂项 ============================ */

function fmtBytes(bytes: number): string {
  if (!bytes) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

function onCommand(name: 'save' | 'save-as' | 'open' | 'new' | 'focus' | 'find') {
  if (name === 'save') void saveDoc();
  else if (name === 'save-as') void saveAs();
  else if (name === 'open') void openDoc();
  else if (name === 'new') void newDoc();
  else if (name === 'find') openFind();
  else focus.value = !focus.value;
}

/** 窗口级快捷键：焦点不在正文里（点过大纲、点过工具栏）也能 ⌘S 保存 / ⌘F 查找 */
function onWindowKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Escape') {
    if (ctxMenu.value.open) {
      event.preventDefault();
      closeCtx();
      return;
    }
    if (recentOpen.value) {
      event.preventDefault();
      recentOpen.value = false;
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
      focus.value = false;
      return;
    }
  }
  const mod = event.metaKey || event.ctrlKey;
  if (!mod || event.defaultPrevented || event.altKey) return;
  const key = event.key.toLowerCase();
  if (key === 'f') {
    event.preventDefault();
    openFind();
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
  mdAppDark.value = document.documentElement.dataset.theme === 'dark';
  document.addEventListener('click', closeMenu);
  window.addEventListener('keydown', onWindowKeydown);
  window.addEventListener('keydown', onFindGlobalKeydown, true);
  window.addEventListener('blur', closeCtx);
  stampTimer = window.setInterval(() => void checkExternalChange(), EXTERNAL_POLL_MS);
  themeObserver = new MutationObserver(() => {
    mdAppDark.value = document.documentElement.dataset.theme === 'dark';
    if (mode.value === 'source') void rerenderMermaid();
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
  clearTimeout(renderTimer);
  clearTimeout(noticeTimer);
  cancelAutoSave();
  if (stampTimer !== undefined) window.clearInterval(stampTimer);
  stampTimer = undefined;
  document.removeEventListener('click', closeMenu);
  window.removeEventListener('keydown', onWindowKeydown);
  window.removeEventListener('keydown', onFindGlobalKeydown, true);
  window.removeEventListener('blur', closeCtx);
  menuUnlisten?.();
  menuUnlisten = null;
  customStyleEl?.remove();
  customStyleEl = null;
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
        <div class="md-recent" @click.stop>
          <button class="md-btn" :class="{active: recentOpen}" title="最近打开的文档" @click="recentOpen = !recentOpen">
            <Clock :size="15"/>最近
          </button>
          <div v-if="recentOpen" class="md-drop">
            <div class="md-drop-head">最近打开</div>
            <div v-if="!recentDocs.length" class="md-drop-empty">还没有打开过的文档</div>
            <button
              v-for="doc in recentDocs"
              :key="doc.path"
              type="button"
              class="md-drop-item"
              :title="doc.path"
              @click="openRecent(doc.path)">
              <span class="md-drop-name">{{ doc.name }}</span>
              <small>{{ doc.path }}</small>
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
        <button
          class="md-btn"
          :class="{active: prefsOpen}"
          data-prefs-toggle
          title="编辑器偏好设置：主题、字体、字号、行宽、自动保存、扩展开关"
          @click="prefsOpen = !prefsOpen">
          <SlidersHorizontal :size="15"/>偏好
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
          <span class="md-tool-sep"></span>
          <button title="查找替换（⌘F）" @mousedown.prevent @click="openFind"><Search :size="15"/></button>
        </div>

        <!-- 外部修改提示 -->
        <div v-if="externalChange" class="md-banner" role="alert">
          <span class="md-banner-text">
            文件已在外部被修改（{{ externalChange.modified }}），自动保存已暂停。
            {{ dirty ? '当前有未保存的本地修改，请选择保留哪一份。' : '可以直接重新加载磁盘上的最新内容。' }}
          </span>
          <div class="md-banner-actions">
            <button type="button" class="md-banner-btn" @click="reloadFromExternal">重新加载</button>
            <button type="button" class="md-banner-btn primary" @click="keepLocalOverwrite">保留并覆盖</button>
          </div>
        </div>

        <!-- 查找 / 替换 -->
        <div v-if="findOpen" class="md-find" @keydown="onFindKeydown">
          <Search :size="14" class="md-find-ico" />
          <input
            ref="findInput"
            v-model="findQuery"
            class="md-find-input"
            placeholder="查找"
            spellcheck="false"
            @input="onFindQueryInput" />
          <span class="md-find-info">{{ findQuery ? `${findInfo.current}/${findInfo.total}` : '' }}</span>
          <button
            type="button"
            class="md-find-btn"
            :class="{on: caseSensitive}"
            title="区分大小写"
            @mousedown.prevent
            @click="toggleCaseSensitive">Aa</button>
          <button type="button" class="md-find-btn" title="上一个（⇧Enter）" @mousedown.prevent @click="doFind(true)">上一个</button>
          <button type="button" class="md-find-btn" title="下一个（Enter）" @mousedown.prevent @click="doFind(false)">下一个</button>
          <span class="md-find-sep"></span>
          <input
            v-model="replaceWith"
            class="md-find-input replace"
            placeholder="替换为"
            spellcheck="false"
            @keydown.enter.stop.prevent="replaceOne" />
          <button type="button" class="md-find-btn" title="替换当前匹配" @mousedown.prevent @click="replaceOne">替换</button>
          <button type="button" class="md-find-btn" title="替换全部匹配" @mousedown.prevent @click="replaceEverywhere">全部替换</button>
          <button type="button" class="md-find-close" title="关闭（Esc）" @mousedown.prevent @click="closeFind">
            <X :size="14"/>
          </button>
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
                :spellcheck="mdPrefs.spellcheck ? 'true' : 'false'"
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
        {{ saveHint }} · {{ mode === 'wysiwyg' ? '所见即所得' : '源码' }}
      </span>
    </footer>

    <!-- 编辑器偏好设置抽屉 -->
    <aside v-if="prefsOpen" class="md-prefs" data-prefs-panel>
      <header class="md-prefs-head">
        <b><SlidersHorizontal :size="15"/>编辑器偏好</b>
        <span class="md-prefs-actions">
          <button type="button" title="恢复默认（保留已导入主题）" @click="restorePrefs"><RotateCcw :size="13"/></button>
          <button type="button" title="关闭（Esc）" @click="prefsOpen = false"><X :size="14"/></button>
        </span>
      </header>
      <div class="md-prefs-body">
        <section class="md-pref-group">
          <h4>主题模板</h4>
          <div class="md-theme-grid">
            <button
              v-for="theme in themes"
              :key="theme.id"
              type="button"
              class="md-theme-card"
              :class="{on: mdPrefs.themeId === theme.id}"
              :style="themeCardStyle(theme)"
              @click="mdPrefs.themeId = theme.id">
              <span class="md-theme-dot" :style="themeDotStyle(theme)"></span>
              <span class="md-theme-name">{{ theme.name }}</span>
              <small>{{ theme.auto ? '自动' : (isDarkTheme(theme) ? '深色' : '浅色') }}</small>
              <span v-if="theme.custom" class="md-theme-del" title="移除该主题" @click.stop="dropCustomTheme(theme.id)"><X :size="11"/></span>
              <Check v-if="mdPrefs.themeId === theme.id" class="md-theme-check" :size="13"/>
            </button>
          </div>
          <div class="md-pref-row">
            <span>导入社区主题（JSON）</span>
            <button type="button" class="md-pref-btn" @click="themeFileInput?.click()"><Upload :size="12"/>选择文件</button>
            <input ref="themeFileInput" type="file" accept=".json,application/json" hidden @change="onThemeFile" />
          </div>
          <p class="md-pref-tip">主题 JSON 含 name，可选 dark，配色 vars（canvas、surface、ink、muted、line、brand、fenceBg、kw 等）；也支持 light / dark 两套与可选 css 追加样式。</p>
        </section>

        <section class="md-pref-group">
          <h4>排版</h4>
          <label class="md-pref-field">
            <span>正文字体</span>
            <select v-model="mdPrefs.fontKey">
              <option value="sans">无衬线（默认）</option>
              <option value="source">思源黑体 / 苹方</option>
              <option value="serif">衬线（宋体）</option>
              <option value="mono">等宽</option>
              <option value="custom">自定义…</option>
            </select>
          </label>
          <label v-if="mdPrefs.fontKey === 'custom'" class="md-pref-field">
            <span>字体栈</span>
            <input v-model="mdPrefs.fontCustom" type="text" placeholder="'LXGW WenKai', serif" spellcheck="false" />
          </label>
          <label class="md-pref-field">
            <span>字号 <em>{{ mdPrefs.fontSize }}px</em></span>
            <input v-model.number="mdPrefs.fontSize" type="range" min="12" max="22" step="1" />
          </label>
          <label class="md-pref-field">
            <span>行高 <em>{{ mdPrefs.lineHeight.toFixed(2) }}</em></span>
            <input v-model.number="mdPrefs.lineHeight" type="range" min="1.4" max="2.4" step="0.05" />
          </label>
          <label class="md-pref-field">
            <span>正文行宽 <em>{{ mdPrefs.width }}px</em></span>
            <input v-model.number="mdPrefs.width" type="range" min="560" max="1200" step="20" />
          </label>
          <label class="md-pref-field">
            <span>左右边距 <em>{{ mdPrefs.paddingX }}px</em></span>
            <input v-model.number="mdPrefs.paddingX" type="range" min="12" max="80" step="2" />
          </label>
        </section>

        <section class="md-pref-group">
          <h4>代码块与保存</h4>
          <label class="md-pref-field">
            <span>代码块样式</span>
            <select v-model="mdPrefs.codeStyle">
              <option value="auto">跟随主题</option>
              <option value="light">浅色</option>
              <option value="dark">深色</option>
            </select>
          </label>
          <label class="md-pref-field">
            <span>自动保存间隔 <em>{{ mdPrefs.autoSaveSec > 0 ? `${mdPrefs.autoSaveSec} 秒` : '已关闭' }}</em></span>
            <input v-model.number="mdPrefs.autoSaveSec" type="range" min="0" max="10" step="0.5" />
          </label>
          <label class="md-pref-check">
            <input v-model="mdPrefs.spellcheck" type="checkbox" />
            <span>源码模式拼写检查</span>
          </label>
          <p class="md-pref-tip">自动保存只作用于已经保存过路径的文件；设为 0 后只保留手动 ⌘S。</p>
        </section>

        <section class="md-pref-group">
          <h4>Markdown 扩展</h4>
          <label class="md-pref-check">
            <input v-model="mdPrefs.ext.mermaid" type="checkbox" />
            <span>Mermaid 图表（mermaid 围栏）</span>
          </label>
          <label class="md-pref-check">
            <input v-model="mdPrefs.ext.math" type="checkbox" />
            <span>KaTeX 数学公式（行内与块公式）</span>
          </label>
          <label class="md-pref-check">
            <input v-model="mdPrefs.ext.footnotes" type="checkbox" />
            <span>脚注（[^id]）</span>
          </label>
          <label class="md-pref-check">
            <input v-model="mdPrefs.ext.highlight" type="checkbox" />
            <span>高亮（==文字==）</span>
          </label>
          <p class="md-pref-tip">关闭后对应语法按原文显示，不改动文件内容。</p>
        </section>
      </div>
    </aside>

    <!-- 右键菜单 -->
    <div v-if="ctxMenu.open" ref="ctxEl" class="md-ctx" :style="{left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px`}" @mousedown.prevent @click.stop>
      <button type="button" class="md-ctx-item" @click="nativeEdit('cut')"><Scissors :size="13"/><span>剪切</span><kbd>⌘X</kbd></button>
      <button type="button" class="md-ctx-item" @click="nativeEdit('copy')"><Copy :size="13"/><span>复制</span><kbd>⌘C</kbd></button>
      <button type="button" class="md-ctx-item" @click="nativeEdit('paste')"><ClipboardPaste :size="13"/><span>粘贴</span><kbd>⌘V</kbd></button>
      <i class="md-ctx-sep"></i>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => undoRedo(false))"><Undo2 :size="13"/><span>撤销</span><kbd>⌘Z</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => undoRedo(true))"><Redo2 :size="13"/><span>重做</span><kbd>⇧⌘Z</kbd></button>
      <i class="md-ctx-sep"></i>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doInline('bold'))"><Bold :size="13"/><span>加粗</span><kbd>⌘B</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doInline('italic'))"><Italic :size="13"/><span>斜体</span><kbd>⌘I</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doInline('strike'))"><Strikethrough :size="13"/><span>删除线</span><kbd>⇧⌘X</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doInline('mark'))"><Highlighter :size="13"/><span>高亮</span><kbd>⇧⌘H</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doInline('code'))"><Code2 :size="13"/><span>行内代码</span><kbd>⌘E</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(doLink)"><Link2 :size="13"/><span>链接</span><kbd>⌘K</kbd></button>
      <i class="md-ctx-sep"></i>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doHeading(1))"><Heading :size="13"/><span>一级标题</span><kbd>⌘1</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doHeading(2))"><Heading :size="13"/><span>二级标题</span><kbd>⌘2</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(doQuote)"><Quote :size="13"/><span>引用</span><kbd>⇧⌘Q</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doList('ul'))"><List :size="13"/><span>无序列表</span><kbd>⇧⌘8</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => doList('task'))"><ListChecks :size="13"/><span>任务列表</span><kbd>⇧⌘9</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(doTable)"><Table2 :size="13"/><span>插入表格</span></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(doCodeBlock)"><SquareCode :size="13"/><span>插入代码块</span></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(doHr)"><Minus :size="13"/><span>插入分隔线</span></button>
      <i class="md-ctx-sep"></i>
      <button type="button" class="md-ctx-item" @click="ctxRun(openFind)"><Search :size="13"/><span>查找与替换…</span><kbd>⌘F</kbd></button>
      <button type="button" class="md-ctx-item" @click="ctxRun(() => { prefsOpen = true; })"><SlidersHorizontal :size="13"/><span>编辑器偏好设置…</span></button>
    </div>
  </div>
</template>

<style scoped>
.md-app {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--canvas);
  color: var(--ink);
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
  max-width: calc(var(--md-width, 760px) + 60px);
  min-height: 0;
  resize: none;
  border: 0;
  outline: 0;
  padding: 20px var(--md-padding-x, 26px) 80px;
  background: transparent;
  color: var(--ink);
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, 'Noto Sans Mono CJK SC', monospace;
  font-size: var(--md-font-size, 13px);
  line-height: var(--md-line-height, 1.9);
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
  padding: 22px var(--md-padding-x, 30px) 90px;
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
  max-width: var(--md-width, 760px);
  padding: 56px var(--md-padding-x, 32px) 40vh;
  font-size: calc(var(--md-font-size, 14px) + 0.5px);
  line-height: var(--md-line-height, 2);
}

/* ---------- 外部修改提示条 ---------- */
.md-banner {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 14px;
  padding: 8px 18px;
  border-bottom: 1px solid color-mix(in srgb, var(--brand) 28%, var(--line));
  background: color-mix(in srgb, var(--brand) 9%, var(--surface));
  color: var(--ink);
  font-size: 11.5px;
}

.md-banner-text {
  flex: 1;
  min-width: 220px;
  line-height: 1.6;
}

.md-banner-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.md-banner-btn {
  height: 26px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--surface);
  color: var(--ink);
  font-size: 11px;
  cursor: pointer;
}

.md-banner-btn.primary {
  border-color: color-mix(in srgb, var(--brand) 34%, var(--line));
  background: color-mix(in srgb, var(--brand) 13%, transparent);
  color: var(--brand);
}

.md-banner-btn:hover {
  border-color: color-mix(in srgb, var(--brand) 45%, var(--line));
}

/* ---------- 查找 / 替换栏 ---------- */
.md-find {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 6px 18px;
  border-bottom: 1px solid var(--line);
  background: color-mix(in srgb, var(--surface) 70%, transparent);
  font-size: 11px;
  color: var(--muted);
}

.md-find-ico {
  flex: 0 0 auto;
  color: var(--muted);
}

.md-find-input {
  flex: 0 1 190px;
  min-width: 100px;
  height: 26px;
  padding: 0 9px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--canvas);
  color: var(--ink);
  font-size: 11.5px;
  outline: none;
}

.md-find-input.replace {
  flex: 0 1 170px;
}

.md-find-input:focus {
  border-color: color-mix(in srgb, var(--brand) 45%, var(--line));
}

.md-find-info {
  min-width: 34px;
  text-align: center;
  font-variant-numeric: tabular-nums;
  color: var(--muted);
}

.md-find-btn {
  height: 26px;
  padding: 0 8px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
  white-space: nowrap;
}

.md-find-btn:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
  color: var(--ink);
}

.md-find-btn.on {
  border-color: color-mix(in srgb, var(--brand) 30%, var(--line));
  background: color-mix(in srgb, var(--brand) 12%, transparent);
  color: var(--brand);
}

.md-find-sep {
  flex: 0 0 1px;
  width: 1px;
  height: 16px;
  margin: 0 4px;
  background: var(--line);
}

.md-find-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  margin-left: auto;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}

.md-find-close:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
  color: var(--ink);
}

/* ---------- 最近打开下拉 ---------- */
.md-recent {
  position: relative;
}

.md-drop {
  position: absolute;
  top: 34px;
  right: 0;
  z-index: 60;
  width: 320px;
  max-height: 360px;
  overflow: auto;
  padding: 6px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: 0 14px 34px rgb(0 0 0 / 16%);
}

.md-drop-head {
  padding: 4px 8px 6px;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: .08em;
  text-transform: uppercase;
  color: var(--muted);
}

.md-drop-empty {
  padding: 8px 8px 10px;
  font-size: 11.5px;
  color: var(--muted);
}

.md-drop-item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: 100%;
  padding: 6px 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer;
}

.md-drop-item:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
}

.md-drop-name {
  font-size: 12px;
  font-weight: 600;
}

.md-drop-item small {
  font-size: 10px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
}

/* ---------- 编辑器偏好抽屉 ---------- */
.md-prefs {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 80;
  width: 348px;
  max-width: 92%;
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--line);
  background: var(--surface);
  color: var(--ink);
  box-shadow: -18px 0 40px rgb(0 0 0 / 18%);
}

.md-prefs-head {
  flex: 0 0 46px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 10px 0 16px;
  border-bottom: 1px solid var(--line);
}

.md-prefs-head b {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 12.5px;
  color: var(--ink);
}

.md-prefs-actions {
  display: flex;
  gap: 2px;
}

.md-prefs-actions button {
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

.md-prefs-actions button:hover {
  background: color-mix(in srgb, var(--brand) 10%, transparent);
  color: var(--brand);
}

.md-prefs-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 4px 16px 26px;
  scrollbar-width: thin;
}

.md-pref-group {
  padding: 12px 0 14px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 72%, transparent);
}

.md-pref-group:last-child {
  border-bottom: 0;
}

.md-pref-group h4 {
  margin: 0 0 9px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: .06em;
  text-transform: uppercase;
  color: var(--muted);
}

.md-theme-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 7px;
}

.md-theme-card {
  position: relative;
  display: grid;
  grid-template-columns: 16px minmax(0, 1fr) auto;
  align-items: center;
  gap: 6px;
  min-height: 40px;
  padding: 6px 8px;
  border: 1px solid var(--line);
  border-radius: 9px;
  font-size: 11.5px;
  font-weight: 600;
  text-align: left;
  cursor: pointer;
  transition: transform .12s, box-shadow .12s;
}

.md-theme-card:hover {
  transform: translateY(-1px);
  box-shadow: 0 6px 14px rgb(0 0 0 / 12%);
}

.md-theme-card.on {
  outline: 2px solid var(--brand);
  outline-offset: 1px;
}

.md-theme-dot {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 12%);
}

.md-theme-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-theme-card small {
  font-size: 9.5px;
  font-weight: 500;
  opacity: .68;
}

.md-theme-del {
  position: absolute;
  top: -6px;
  right: -6px;
  width: 16px;
  height: 16px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  background: #e5484d;
  color: #fff;
  box-shadow: 0 2px 5px rgb(0 0 0 / 22%);
}

.md-theme-check {
  position: absolute;
  bottom: -5px;
  right: -5px;
  padding: 1px;
  border-radius: 50%;
  background: var(--surface);
  color: var(--brand);
}

.md-pref-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 10px;
  font-size: 11.5px;
  color: var(--ink);
}

.md-pref-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  padding: 0 9px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--canvas);
  color: var(--ink);
  font-size: 11px;
  cursor: pointer;
}

.md-pref-btn:hover {
  border-color: color-mix(in srgb, var(--brand) 45%, var(--line));
  color: var(--brand);
}

.md-pref-tip {
  margin: 8px 0 0;
  font-size: 10.5px;
  line-height: 1.6;
  color: var(--muted);
}

.md-pref-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-bottom: 10px;
  font-size: 11.5px;
  color: var(--ink);
}

.md-pref-field > span {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.md-pref-field em {
  font-style: normal;
  font-size: 10.5px;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}

.md-pref-field select,
.md-pref-field input[type='text'] {
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--canvas);
  color: var(--ink);
  font-size: 11.5px;
  outline: none;
}

.md-pref-field input[type='range'] {
  width: 100%;
  accent-color: var(--brand);
}

.md-pref-check {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 7px 0;
  font-size: 11.5px;
  color: var(--ink);
  cursor: pointer;
}

.md-pref-check input {
  accent-color: var(--brand);
}

/* ---------- 右键菜单 ---------- */
.md-ctx {
  position: fixed;
  z-index: 120;
  min-width: 198px;
  padding: 5px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  color: var(--ink);
  box-shadow: 0 16px 40px rgb(0 0 0 / 22%);
  font-size: 11.5px;
}

.md-ctx-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 26px;
  padding: 0 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--ink);
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}

.md-ctx-item:hover {
  background: color-mix(in srgb, var(--brand) 12%, transparent);
  color: var(--brand);
}

.md-ctx-item svg {
  flex: 0 0 auto;
  color: var(--muted);
}

.md-ctx-item:hover svg {
  color: var(--brand);
}

.md-ctx-item span {
  flex: 1;
}

.md-ctx-item kbd {
  font-family: inherit;
  font-size: 10px;
  color: var(--muted);
}

.md-ctx-sep {
  display: block;
  height: 1px;
  margin: 4px 6px;
  background: var(--line);
}

/* ---------- 窄屏 ---------- */
@media (max-width: 1320px) {
  .md-path { display: none; }
}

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
