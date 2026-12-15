<script setup lang="ts">
/**
 * 所见即所得编辑面板。
 *
 * - 文档被切成若干 `.wb-b` 块，每块记住自己的 markdown 源码；只有被改过的块重新序列化，
 *   其余块保存时逐字节原样输出（不会像整篇回写的编辑器那样把表格/任务列表规范化掉）。
 * - 块内用 DOM 当模型：标题就是 h2、列表就是 ul>li，`#`、`-`、`**` 一律不出现；
 *   格式全部走工具栏与快捷键，命令自己包节点，不依赖 execCommand。
 */
import {nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {emptyDocBlocks, joinBlocks, renderBlockElement, serializeBlockEl, splitTopBlocks} from '../services/wysiwyg';
import {mermaidThemeKey, renderMermaidDiagram} from '../services/mermaid';
import {renderMath} from '../services/katex';
import {syncMdThemeAttrs} from '../services/mdTheme';

export interface FormatState {
  heading: number;
  list: '' | 'ul' | 'ol' | 'task';
  quote: boolean;
  bold: boolean;
  italic: boolean;
  strike: boolean;
  mark: boolean;
  code: boolean;
  link: boolean;
}

interface OutlineEntry {
  level: number;
  text: string;
  id: string;
}

interface BlockMeta {
  src: string;
  sep: string;
}

const props = defineProps<{
  modelValue: string;
  placeholder?: string;
  imageResolver?: (rel: string) => Promise<string | null>;
}>();

const emit = defineEmits<{
  'update:modelValue': [value: string];
  outline: [items: OutlineEntry[]];
  format: [state: FormatState];
  'paste-image': [file: File];
  command: [name: 'save' | 'save-as' | 'open' | 'new' | 'focus'];
}>();

const host = ref<HTMLElement | null>(null);
const scrollEl = ref<HTMLElement | null>(null);
const linkInput = ref<HTMLInputElement | null>(null);
const empty = ref(true);

const linkState = ref({open: false, x: 0, y: 0, href: ''});
const tableTools = ref({open: false, x: 0, y: 0});
/** 工具栏点击时选区可能已经移动，行/列操作始终以最后一次落在单元格里的光标为准。 */
let activeCell: HTMLTableCellElement | null = null;

const meta = new WeakMap<Element, BlockMeta>();
/** 只回写「被改过」的块：没动的块保留打开时的原始字节，保存不会把表格/任务列表规范化掉 */
const dirtyBlocks = new WeakSet<Element>();
let observer: MutationObserver | null = null;
let rendering = false;
let lead = '';
let lastEmitted = '';
let composing = false;
let linkAnchor: HTMLAnchorElement | null = null;
let emitTimer: ReturnType<typeof setTimeout> | undefined;
let mermaidGeneration = 0;
let mathGeneration = 0;
let themeObserver: MutationObserver | null = null;

/* ============================ 渲染 / 回收 ============================ */

function render(text: string) {
  const el = host.value;
  if (!el) return;
  const parsed = splitTopBlocks(text);
  lead = parsed.lead;
  const blocks = parsed.blocks.length ? parsed.blocks : emptyDocBlocks();
  const frag = document.createDocumentFragment();
  for (const block of blocks) {
    const wrap = renderBlockElement(block.src);
    meta.set(wrap, {src: block.src, sep: block.sep});
    frag.appendChild(wrap);
  }
  rendering = true;
  el.innerHTML = '';
  el.appendChild(frag);
  observer?.takeRecords();
  rendering = false;
  lastEmitted = text;
  empty.value = !text.trim();
  applyGhostHint();
  void resolveImages();
  emitOutline();
  void refreshMermaid();
  void refreshMath();
}

/** 提示文案：默认那句，允许上层覆盖 */
function hintText(): string {
  return props.placeholder || '直接开始写。⌘1~⌘6 设标题，选中文字后 ⌘B 加粗。';
}

/**
 * 空文档提示：作为第一个段落里一个不可编辑的行内节点存在，光标永远落在它前面。
 * 走的是这一行自己的行盒，字号/行高/基线/左边距全由段落决定，所以不可能和光标错开；
 * 也不能用绝对定位浮层——浮层在 WKWebView 里会因为 width/transform 计算不同而整体居中，和光标各在一处。
 */
function applyGhostHint() {
  const el = host.value;
  if (!el) return;
  const para = empty.value ? el.querySelector<HTMLElement>('.wb-b > p') : null;
  const ghosts = Array.from(el.querySelectorAll<HTMLElement>('.wb-ghost'));
  if (para && ghosts.length === 1 && ghosts[0].parentElement === para && ghosts[0].textContent === hintText()) return;
  if (!para && !ghosts.length) return;
  rendering = true;
  ghosts.forEach(node => node.remove());
  if (para) {
    const ghost = document.createElement('span');
    ghost.className = 'wb-ghost';
    ghost.contentEditable = 'false';
    ghost.textContent = hintText();
    para.insertBefore(ghost, para.firstChild);
  }
  rendering = false;
  observer?.takeRecords();
}

/** 敲了字就立刻撤掉提示，不等 140ms 防抖，否则会闪一下「a直接开始写……」 */
function dropGhostIfTyped() {
  const ghost = host.value?.querySelector<HTMLElement>('.wb-ghost');
  const para = ghost?.parentElement;
  if (!ghost || !para) return;
  const typed = Array.from(para.childNodes).some(node => {
    if (node.nodeType !== 1) return (node.textContent || '').trim() !== '';
    const el = node as HTMLElement;
    if (el.classList.contains('wb-ghost')) return false;
    return el.tagName === 'IMG' || (el.textContent || '').trim() !== '';
  });
  if (!typed) return;
  rendering = true;
  ghost.remove();
  rendering = false;
  observer?.takeRecords();
}

function currentText(): string {
  const el = host.value;
  // 卸载时 contenteditable 被移除会触发 blur，此时 ref 已置空：不能吐出空串，否则上层被清空
  if (!el) return lastEmitted;
  const blocks = Array.from(el.children)
    .map(child => meta.get(child))
    .filter((item): item is BlockMeta => !!item)
    .map(item => ({src: item.src, sep: item.sep}));
  return blocks.length ? joinBlocks(lead, blocks) : '';
}

function syncAll() {
  const el = host.value;
  if (!el) return;
  // 先把还没派发的 DOM 变更收一下，保证「改过的块」一个不漏
  if (observer) handleMutations(observer.takeRecords());
  for (const child of Array.from(el.children)) {
    const known = meta.get(child);
    if (known && !dirtyBlocks.has(child)) continue;
    const src = serializeBlockEl(child as HTMLElement);
    if (known) known.src = src;
    else meta.set(child, {src, sep: '\n\n'});
    dirtyBlocks.delete(child);
  }
  empty.value = !currentText().trim();
  applyGhostHint();
}

/** 标记某个块（默认取光标所在块）需要回写 */
function markDirty(node?: Node | null) {
  markNode(node ?? currentRange()?.startContainer ?? null);
}

function markNode(node: Node | null) {
  if (!node) return;
  const el = node.nodeType === 1 ? (node as Element) : node.parentElement;
  if (!el || !host.value || el === host.value) return;
  const wrap = el.closest?.('.wb-b');
  if (wrap) dirtyBlocks.add(wrap);
}

function handleMutations(records: MutationRecord[]) {
  if (rendering) return;
  for (const record of records) {
    markNode(record.target);
    if (record.type === 'childList') {
      record.addedNodes.forEach(markNode);
      record.removedNodes.forEach(markNode);
    }
  }
}

function emitNow() {
  clearTimeout(emitTimer);
  if (!host.value) return;
  syncAll();
  const text = currentText();
  if (text !== lastEmitted) {
    lastEmitted = text;
    emit('update:modelValue', text);
  }
  emitOutline();
  emitFormat();
  if (host.value?.querySelector('.wb-mermaid')) void refreshMermaid();
  if (host.value?.querySelector('.wb-math')) void refreshMath();
}

function scheduleEmit() {
  clearTimeout(emitTimer);
  emitTimer = setTimeout(emitNow, 140);
}

function emitOutline() {
  const el = host.value;
  if (!el) return;
  const items = Array.from(el.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6')).map((head, index) => {
    head.id = `wb-h-${index}`;
    return {level: Number(head.tagName[1]), text: (head.textContent || '').trim(), id: head.id};
  });
  emit('outline', items);
}

/* ============================ 选区与定位工具 ============================ */

function selection(): Selection | null {
  return window.getSelection();
}

function currentRange(): Range | null {
  const sel = selection();
  return sel && sel.rangeCount ? sel.getRangeAt(0) : null;
}

function insideHost(node: Node | null): boolean {
  const el = host.value;
  return !!el && !!node && (node === el || el.contains(node));
}

function closestTag(node: Node | null, tag: string): HTMLElement | null {
  let cursor: Node | null = node;
  while (cursor && insideHost(cursor)) {
    if (cursor.nodeType === 1 && (cursor as HTMLElement).tagName === tag) return cursor as HTMLElement;
    cursor = cursor.parentNode;
  }
  return null;
}

function closestWrap(node: Node | null): HTMLElement | null {
  let cursor: Node | null = node;
  while (cursor) {
    if (cursor.nodeType === 1 && (cursor as HTMLElement).classList.contains('wb-b')) return cursor as HTMLElement;
    cursor = cursor.parentNode;
  }
  return null;
}

/** 光标所在的「块内叶子」：p / h1-6 / li / pre / div（不含 .wb-b 外壳）。 */
function leafAt(node: Node | null): HTMLElement | null {
  let cursor: Node | null = node;
  while (cursor && cursor !== host.value) {
    if (cursor.nodeType === 1) {
      const el = cursor as HTMLElement;
      if (!el.classList.contains('wb-b') && /^(P|H[1-6]|LI|PRE|DIV|BLOCKQUOTE)$/.test(el.tagName)) return el;
    }
    cursor = cursor.parentNode;
  }
  return null;
}

/** 光标直接落在 .wb-b 里（没有 p 包着）时补一个段落，后续命令才好处理。 */
function ensureLeaf(): HTMLElement | null {
  const range = currentRange();
  const wrap = closestWrap(range?.startContainer ?? null);
  if (!wrap) return null;
  const found = leafAt(range?.startContainer ?? null);
  if (found && found !== wrap) return found;
  const para = document.createElement('p');
  while (wrap.firstChild) para.appendChild(wrap.firstChild);
  wrap.appendChild(para);
  const target = document.createRange();
  target.selectNodeContents(para);
  target.collapse(true);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(target);
  return para;
}

function placeCaret(root: HTMLElement, start: number, end = start) {
  const range = document.createRange();
  let acc = 0;
  let placed = false;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Node | null = walker.nextNode();
  while (node) {
    const len = (node.textContent || '').length;
    if (acc + len >= start) {
      range.setStart(node, Math.max(0, Math.min(len, start - acc)));
      range.setEnd(node, Math.max(0, Math.min(len, end - acc)));
      placed = true;
      break;
    }
    acc += len;
    node = walker.nextNode();
  }
  const sel = selection();
  if (!sel) return;
  sel.removeAllRanges();
  if (placed) sel.addRange(range);
  else {
    const tail = document.createRange();
    tail.selectNodeContents(root);
    tail.collapse(false);
    sel.addRange(tail);
  }
}

function placeCaretAtEnd(root: HTMLElement) {
  const len = (root.textContent || '').length;
  placeCaret(root, len);
}

function offsetWithin(root: HTMLElement, node: Node, offset: number): number {
  if (!root.contains(node) && node !== root) return (root.textContent || '').length;
  const range = document.createRange();
  range.selectNodeContents(root);
  try {
    range.setEnd(node, offset);
  } catch {
    return 0;
  }
  return range.toString().length;
}

/** 光标是否贴在 root 内容的最前 / 最后；忽略零宽占位符。 */
function atBoundary(root: HTMLElement, node: Node, offset: number, edge: 'start' | 'end'): boolean {
  const probe = document.createRange();
  probe.selectNodeContents(root);
  try {
    if (edge === 'start') probe.setEnd(node, offset);
    else probe.setStart(node, offset);
  } catch {
    return false;
  }
  return probe.toString().replace(/\u200b/g, '').length === 0;
}

function makeParagraphBlock(): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'wb-b';
  wrap.dataset.kind = 'p';
  wrap.innerHTML = '<p><br></p>';
  return wrap;
}

/** 跨块合并时能接住文字的叶子；代码块、表格、引用里的节点不参与，避免把结构塞坏。 */
function isMergeLeaf(el: HTMLElement): boolean {
  return /^(P|H[1-6]|LI)$/.test(el.tagName) && !el.closest('.wb-fence, table, .md-table-wrap');
}

function mergeLeaves(wrap: HTMLElement | null): HTMLElement[] {
  if (!wrap) return [];
  return Array.from(wrap.querySelectorAll<HTMLElement>('p, h1, h2, h3, h4, h5, h6, li')).filter(isMergeLeaf);
}

/** 把 src 的节点挪到 dst 末尾；跳过开头的 <br> 占位和编辑器自己的提示节点。 */
function moveContentInto(src: HTMLElement, dst: HTMLElement): void {
  let atHead = true;
  for (const node of Array.from(src.childNodes)) {
    if (atHead && node.nodeType === 1) {
      const el = node as HTMLElement;
      if (el.classList.contains('wb-ghost') || el.tagName === 'BR') {
        node.remove();
        continue;
      }
    }
    atHead = false;
    dst.appendChild(node);
  }
}

/* ============================ 行内即时渲染 ============================ */

/** 顺序很重要：** 要先于 *，否则 **粗** 会被当成斜体。 */
const INLINE_RULES: Array<{delim: string; tag: string}> = [
  {delim: '**', tag: 'strong'},
  {delim: '~~', tag: 'del'},
  {delim: '`', tag: 'code'},
  {delim: '*', tag: 'em'},
];

function markInlineNode(el: HTMLElement) {
  const mark: Record<string, string> = {STRONG: '**', EM: '*', CODE: '`', DEL: '~~', MARK: '=='};
  el.dataset.md = mark[el.tagName] || '';
}

function closestInlineNode(node: Node | null): HTMLElement | null {
  let cursor = node;
  while (cursor && cursor !== host.value) {
    if (cursor.nodeType === 1) {
      const el = cursor as HTMLElement;
      if (el.dataset.md && /^(STRONG|EM|CODE|DEL|MARK)$/.test(el.tagName)) return el;
    }
    cursor = cursor.parentNode;
  }
  return null;
}

function updateInlineHighlight() {
  const el = host.value;
  if (!el) return;
  el.querySelectorAll('.wb-inline-active').forEach(node => node.classList.remove('wb-inline-active'));
  const range = currentRange();
  if (!range || !insideHost(range.startContainer)) return;
  closestInlineNode(range.startContainer)?.classList.add('wb-inline-active');
}

/**
 * 光标停在一个行内格式的首/尾时按退格：先拆掉格式、还原成普通文字；
 * 再按一次才真的删字。这里不把 `*` 塞回文本节点，避免保存时被 escapeText 转义成字面量。
 */
function handleInlineBackspace(event: KeyboardEvent): boolean {
  const range = currentRange();
  if (!range || !range.collapsed) return false;
  const inline = closestInlineNode(range.startContainer);
  if (!inline) return false;
  const text = inline.textContent || '';
  const caret = offsetWithin(inline, range.startContainer, range.startOffset);
  const atStart = caret === 0;
  const atEnd = caret === text.length;
  if (!atStart && !atEnd) return false;

  event.preventDefault();
  const plain = document.createTextNode(text);
  rendering = true;
  inline.replaceWith(plain);
  observer?.takeRecords();
  rendering = false;
  const next = document.createRange();
  next.setStart(plain, atStart ? 0 : text.length);
  next.collapse(true);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(next);
  markDirty(plain);
  scheduleEmit();
  updateInlineHighlight();
  return true;
}

/**
 * 在同一文本节点里找到刚打完的成对标记，把中间文字包成格式节点。
 * 只处理同一 text node 的情况——这正是逐字输入时的形态，跨节点场景交给后续迭代。
 */
function applyInlineRule(): boolean {
  const range = currentRange();
  if (!range || !range.collapsed) return false;
  const container = range.startContainer;
  if (container.nodeType !== Node.TEXT_NODE) return false;
  const textNode = container as Text;
  const parent = textNode.parentElement;
  if (!parent || parent.closest('pre, code, a, .wb-fence, .wb-mermaid')) return false;
  // 第一轮只做单层行内格式，嵌套（粗体里再写斜体）留到后续迭代
  if (closestInlineNode(textNode)) return false;

  const offset = range.startOffset;
  const before = textNode.data.slice(0, offset);
  if (!before) return false;

  for (const rule of INLINE_RULES) {
    if (!before.endsWith(rule.delim)) continue;
    const closeStart = offset - rule.delim.length;
    const searchArea = before.slice(0, closeStart);
    const openStart = searchArea.lastIndexOf(rule.delim);
    if (openStart < 0) continue;
    const innerStart = openStart + rule.delim.length;
    if (closeStart <= innerStart) continue;
    const inner = textNode.data.slice(innerStart, closeStart);
    if (!inner || /[\r\n]/.test(inner)) continue;
    // 避免把 *** / ~~~ 这类三重标记拆成一对半
    if (rule.delim === '*' || rule.delim === '**') {
      if (textNode.data[openStart - 1] === '*' || textNode.data[innerStart] === '*') continue;
    }
    if (rule.delim === '~~' && (textNode.data[openStart - 1] === '~' || textNode.data[innerStart] === '~')) continue;

    const el = document.createElement(rule.tag);
    markInlineNode(el);
    el.textContent = inner;
    const frag = document.createDocumentFragment();
    const head = textNode.data.slice(0, openStart);
    const tail = textNode.data.slice(offset);
    if (head) frag.appendChild(document.createTextNode(head));
    frag.appendChild(el);
    if (tail) frag.appendChild(document.createTextNode(tail));
    rendering = true;
    textNode.replaceWith(frag);
    observer?.takeRecords();
    rendering = false;
    placeCaret(el, inner.length);
    updateInlineHighlight();
    return true;
  }
  return false;
}

/* ============================ 输入事件 ============================ */

function onInput(event: Event) {
  if (composing || (event as InputEvent).isComposing) return;
  dropGhostIfTyped();
  applyInlineRule();
  applyInputRule();
  scheduleEmit();
}

/**
 * Markdown 输入习惯：空段落里敲出 `# `、`- `、`1. `、`> ` 直接变成标题/列表/引用。
 * 只有「整段就这几字符」时才转换，避免把正文里的连字符误判成列表。
 */
function applyInputRule() {
  const range = currentRange();
  if (!range || !range.collapsed) return;
  const li = closestTag(range.startContainer, 'LI');
  const leaf = li ?? leafAt(range.startContainer);
  if (!leaf) return;
  const text = leaf.textContent || '';
  if (!/^(#{1,6}|[-*+]|\d{1,9}[.)]|>)\s$/.test(text)) return;
  const marker = text.trim();
  const blockMarker = marker.startsWith('#') || marker === '>';

  if (li) {
    // 列表项里敲标题/引用符号：先退出列表，再转换（`- ` 这类在列表里没意义，忽略）
    if (!blockMarker) return;
    const para = exitListToParagraph(li);
    if (!para) return;
    if (marker === '>') toggleQuote();
    else setHeading(marker.length);
    return;
  }
  if (leaf.tagName !== 'P' || leaf.closest('blockquote, td, th')) return;
  leaf.innerHTML = '<br>';
  placeCaret(leaf, 0);
  if (marker.startsWith('#')) setHeading(marker.length);
  else if (marker === '>') toggleQuote();
  else if (/^\d/.test(marker)) toggleList('ol');
  else toggleList('ul');
}

/** 列表项退成独立段落块（用于「在列表项里敲 # / > 」） */
function exitListToParagraph(li: HTMLElement): HTMLElement | null {
  const list = li.parentElement;
  const wrap = closestWrap(li);
  if (!list || !wrap) return null;
  li.remove();
  const fresh = document.createElement('div');
  fresh.className = 'wb-b';
  fresh.dataset.kind = 'p';
  const para = document.createElement('p');
  para.innerHTML = '<br>';
  fresh.appendChild(para);
  meta.set(fresh, {src: '', sep: takeSep(wrap)});
  if (!list.children.length) {
    wrap.after(fresh);
    meta.delete(wrap);
    wrap.remove();
  } else {
    wrap.after(fresh);
  }
  placeCaret(para, 0);
  return para;
}

function onCompositionStart() {
  composing = true;
}

function onCompositionEnd() {
  composing = false;
  scheduleEmit();
}

function insertPlainText(text: string) {
  const range = currentRange();
  if (!range) return;
  range.deleteContents();
  // 代码块里粘贴多行：换成 <br>，否则裸 \n 会被后续编辑命令挪位置
  if (text.includes('\n') && closestTag(range.startContainer, 'PRE')) {
    const fragment = document.createDocumentFragment();
    text.split('\n').forEach((line, index) => {
      if (index) fragment.appendChild(document.createElement('br'));
      if (line) fragment.appendChild(document.createTextNode(line));
    });
    const last: Node = fragment.lastChild || document.createTextNode('');
    if (!fragment.lastChild) fragment.appendChild(last);
    range.insertNode(fragment);
    const spot = document.createRange();
    spot.setStartAfter(last);
    spot.collapse(true);
    const selectionNow = selection();
    selectionNow?.removeAllRanges();
    selectionNow?.addRange(spot);
    return;
  }
  const node = document.createTextNode(text);
  range.insertNode(node);
  const after = document.createRange();
  after.setStart(node, text.length);
  after.collapse(true);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(after);
}

/** 代码块/表格单元格里换行：插 <br>，别插裸 `\n`（会被编辑命令当行尾空白挪走） */
function insertLineBreak() {
  const range = currentRange();
  if (!range) return;
  range.deleteContents();
  const br = document.createElement('br');
  const tail = document.createTextNode('\u200b');
  range.insertNode(tail);
  tail.before(br);
  const after = document.createRange();
  after.setStart(tail, 1);
  after.collapse(true);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(after);
}

async function onPaste(event: ClipboardEvent) {
  const items = event.clipboardData?.items;
  if (items) {
    for (const item of Array.from(items)) {
      if (item.kind === 'file' && item.type.startsWith('image/')) {
        const file = item.getAsFile();
        if (file) {
          event.preventDefault();
          emit('paste-image', file);
          return;
        }
      }
    }
  }
  // 纯文本粘贴：剥掉外部 HTML，避免把网页样式带进来
  const text = event.clipboardData?.getData('text/plain');
  if (text === undefined) return;
  event.preventDefault();
  insertPlainText(text.replace(/\r\n?/g, '\n'));
  scheduleEmit();
}

function onClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (!target) return;

  const mathToggle = target.closest<HTMLElement>('.wb-math-toggle');
  if (mathToggle && insideHost(mathToggle)) {
    event.preventDefault();
    const fence = mathToggle.closest<HTMLElement>('.wb-math');
    if (!fence) return;
    mathGeneration += 1;
    const toSource = fence.dataset.view !== 'source';
    fence.dataset.view = toSource ? 'source' : 'preview';
    mathToggle.textContent = toSource ? '预览' : '源码';
    if (toSource) {
      const pre = fence.querySelector<HTMLElement>('pre.wb-math-source');
      if (pre) placeCaretAtEnd(pre);
    } else {
      void refreshMath();
    }
    return;
  }

  const mermaidToggle = target.closest<HTMLElement>('.wb-mermaid-toggle');
  if (mermaidToggle && insideHost(mermaidToggle)) {
    event.preventDefault();
    const fence = mermaidToggle.closest<HTMLElement>('.wb-mermaid');
    if (!fence) return;
    mermaidGeneration += 1; // 丢弃还没完成的渲染，避免它把用户刚切到的视图改回去
    const toSource = fence.dataset.view !== 'source';
    fence.dataset.view = toSource ? 'source' : 'preview';
    mermaidToggle.textContent = toSource ? '预览' : '源码';
    if (toSource) {
      const pre = fence.querySelector<HTMLElement>('pre.wb-mermaid-source');
      if (pre) placeCaretAtEnd(pre);
    } else {
      void refreshMermaid();
    }
    return;
  }

  const check = target.closest('.wb-check');
  if (check) {
    event.preventDefault();
    check.setAttribute('data-checked', check.getAttribute('data-checked') === '1' ? '0' : '1');
    markDirty(check);
    emitNow();
    return;
  }
  const anchor = target.closest('a');
  if (anchor && insideHost(anchor)) {
    event.preventDefault();
    openLink(anchor as HTMLAnchorElement);
    return;
  }
  // 空文档里提示是 ::before，不是文本节点；点提示右边会让光标落到 <br> 之后的第二行。
  // 空文档只有一个合法插入点，直接放回行首，和提示文字同一行。
  if (empty.value) {
    const para = host.value?.querySelector<HTMLElement>('.wb-b > p');
    if (!para) return;
    const range = document.createRange();
    range.setStart(para, 0);
    range.collapse(true);
    const sel = selection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  }
}

function onBlur() {
  clearTimeout(emitTimer);
  if (!host.value) return;
  syncAll();
  const text = currentText();
  if (text !== lastEmitted) {
    lastEmitted = text;
    emit('update:modelValue', text);
  }
  closeLink();
  tableTools.value.open = false;
}

/* ============================ 回车 / 退格 / Tab ============================ */

/** 在某块后面插入新块时，分隔符要调成空行，否则会把新段落粘连到上一行 */
function takeSep(wrap: Element): string {
  const known = meta.get(wrap);
  if (!known) return '\n\n';
  const inherited = known.sep;
  known.sep = '\n\n';
  return inherited;
}

/** 列表项里回车：自己拆 li（浏览器的默认行为会把 <div> 插到 </ul> 外面）。 */
function handleEnterInList(event: KeyboardEvent, range: Range, li: HTMLElement) {
  event.preventDefault();
  const list = li.parentElement;
  const wrap = closestWrap(li);
  if (!list || !wrap) return;

  // 子列表不算这一项的内容：空项带子列表时按“非空”处理，回车只新增同级项
  const nested = Array.from(li.children).filter(el => /^(UL|OL)$/.test(el.tagName)) as HTMLElement[];
  const own = li.cloneNode(true) as HTMLElement;
  own.querySelectorAll(':scope > ul, :scope > ol').forEach(node => node.remove());
  const empty = !nested.length && !(own.textContent || '').replace(/\u200b/g, '').trim();

  if (empty) {
    const prev = li.previousElementSibling as HTMLElement | null;
    const parentLi = list.closest('li') as HTMLElement | null;
    if (parentLi) {
      // 嵌套空项：先退出一级，仍留在列表里
      parentLi.after(li);
      if (!list.children.length) list.remove();
      dirtyBlocks.add(wrap);
      placeCaret(li, 0);
      emitNow();
      return;
    }
    li.remove();
    if (!list.children.length) {
      // 最后一项退出列表：换成一个独立的段落块，别把 <p> 塞进空列表外壳
      const fresh = makeParagraphBlock();
      wrap.after(fresh);
      meta.set(fresh, {src: '', sep: takeSep(wrap)});
      meta.delete(wrap);
      wrap.remove();
      dirtyBlocks.add(fresh);
      placeCaret(fresh.querySelector('p') as HTMLElement, 0);
    } else if (prev) {
      dirtyBlocks.add(wrap);
      placeCaretAtEnd(prev);
    } else {
      const fresh = makeParagraphBlock();
      wrap.before(fresh);
      meta.set(fresh, {src: '', sep: '\n\n'});
      dirtyBlocks.add(fresh);
      placeCaret(fresh.querySelector('p') as HTMLElement, 0);
    }
    emitNow();
    return;
  }

  const tail = range.cloneRange();
  tail.setEnd(li, li.childNodes.length);
  tail.setStart(range.endContainer, range.endOffset);
  const rest = tail.extractContents();
  // 子列表留在原项：回车不该把已经嵌套的内容一起顺走
  for (const node of Array.from(rest.querySelectorAll('ul, ol'))) {
    const parent = node.parentNode;
    if (parent && parent !== rest) parent.removeChild(node);
    li.appendChild(node);
  }
  const next = document.createElement('li');
  if (li.classList.contains('wb-task') || li.querySelector(':scope > .wb-check')) {
    next.classList.add('wb-task');
    const check = document.createElement('span');
    check.className = 'wb-check';
    check.contentEditable = 'false';
    check.setAttribute('data-checked', '0');
    next.appendChild(check);
  }
  next.appendChild(rest);
  li.after(next);
  dirtyBlocks.add(wrap);
  placeCaret(next, 0);
  scheduleEmit();
}

function handleEnter(event: KeyboardEvent) {
  const range = currentRange();
  if (!range) return;
  const cell = closestTag(range.startContainer, 'TD') ?? closestTag(range.startContainer, 'TH');
  if (cell || closestTag(range.startContainer, 'PRE')) {
    event.preventDefault();
    insertLineBreak();
    scheduleEmit();
    return;
  }
  const li = closestTag(range.startContainer, 'LI');
  if (li) {
    handleEnterInList(event, range, li);
    return;
  }
  if (!range.collapsed) {
    range.deleteContents();
    range.collapse(true);
  }
  const wrap = closestWrap(range.startContainer);
  const leaf = leafAt(range.startContainer) ?? ensureLeaf();
  if (!wrap || !leaf) return;
  event.preventDefault();

  if (leaf.tagName === 'BLOCKQUOTE') {
    const para = document.createElement('p');
    para.innerHTML = '<br>';
    leaf.after(para);
    dirtyBlocks.add(wrap);
    placeCaret(para, 0);
    scheduleEmit();
    return;
  }

  // 空标题回车：就地退成普通段落，而不是在上面留一个空标题
  if (/^H[1-6]$/.test(leaf.tagName) && !(leaf.textContent || '').replace(/\u200b/g, '').trim()) {
    const para = document.createElement('p');
    while (leaf.firstChild) para.appendChild(leaf.firstChild);
    if (!para.textContent) para.innerHTML = '<br>';
    leaf.replaceWith(para);
    wrap.dataset.kind = 'p';
    dirtyBlocks.add(wrap);
    placeCaret(para, 0);
    emitNow();
    return;
  }

  const tail = range.cloneRange();
  tail.selectNodeContents(leaf);
  tail.setStart(range.endContainer, range.endOffset);
  const fragment = tail.extractContents();
  const para = document.createElement('p');
  para.appendChild(fragment);
  if (!para.textContent && !para.querySelector('img')) para.innerHTML = '<br>';

  if (leaf.parentElement === wrap) {
    // 顶层段落/标题：分裂成独立的一个块（块外壳与源码块保持一一对应，转列表才不会吞掉前面的内容）
    const fresh = document.createElement('div');
    fresh.className = 'wb-b';
    fresh.dataset.kind = 'p';
    fresh.appendChild(para);
    meta.set(fresh, {src: '', sep: takeSep(wrap)});
    wrap.after(fresh);
    dirtyBlocks.add(wrap);
    dirtyBlocks.add(fresh);
  } else {
    leaf.after(para); // 引用等容器内部：就地新起一段
    dirtyBlocks.add(wrap);
  }
  placeCaret(para, 0);
  scheduleEmit();
}

/** 表格里 Tab 走到下一个单元格。 */
function moveToTableCell(step: number): boolean {
  const cell = closestTag(currentRange()?.startContainer ?? null, 'TD') ?? closestTag(currentRange()?.startContainer ?? null, 'TH');
  if (!cell) return false;
  const cells = Array.from(cell.closest('table')?.querySelectorAll('th, td') ?? []) as HTMLElement[];
  const index = cells.indexOf(cell);
  const next = cells[index + step];
  if (!next) return true;
  placeCaretAtEnd(next);
  return true;
}

/* ============================ 表格行列编辑 ============================ */

function tableContext(cell = activeCell) {
  if (!cell || !insideHost(cell)) return null;
  const table = cell.closest('table') as HTMLTableElement | null;
  const row = cell.closest('tr') as HTMLTableRowElement | null;
  const wrap = closestWrap(cell);
  if (!table || !row || !wrap) return null;
  return {table, row, wrap, col: Array.from(row.cells).indexOf(cell)};
}

function positionTableTools(cell: HTMLElement) {
  const table = cell.closest('table');
  const scroll = scrollEl.value;
  if (!table || !scroll) return;
  const rect = table.getBoundingClientRect();
  const view = scroll.getBoundingClientRect();
  const above = rect.top - view.top - 36;
  tableTools.value = {
    open: true,
    x: Math.max(6, Math.min(rect.left - view.left + scroll.scrollLeft, Math.max(6, scroll.clientWidth - 232))),
    y: (above > 4 ? above : rect.bottom - view.top + 6) + scroll.scrollTop,
  };
}

function updateTableTools() {
  const range = currentRange();
  const cell = range && insideHost(range.startContainer)
    ? ((closestTag(range.startContainer, 'TD') ?? closestTag(range.startContainer, 'TH')) as HTMLTableCellElement | null)
    : null;
  if (!cell || !insideHost(cell)) {
    tableTools.value.open = false;
    activeCell = null;
    return;
  }
  activeCell = cell;
  positionTableTools(cell);
}

function focusTableCell(cell: HTMLElement | null, notify = true) {
  if (!cell) return;
  activeCell = cell as HTMLTableCellElement;
  placeCaret(cell, 0);
  if (notify) emitNow();
  else updateTableTools();
}

function tableInsertRow(where: 'before' | 'after') {
  const ctx = tableContext();
  if (!ctx) return;
  const {table, row, wrap} = ctx;
  const inHead = row.parentElement === table.tHead;
  const fresh = document.createElement('tr');
  for (const template of Array.from(table.rows[0]?.cells ?? [])) {
    const cell = document.createElement(inHead ? 'th' : 'td');
    const style = (template as HTMLElement).getAttribute('style');
    if (style) cell.setAttribute('style', style);
    cell.innerHTML = '<br>';
    fresh.appendChild(cell);
  }
  if (!fresh.cells.length) return;
  // 表头前插行会让 Markdown 出现两个表头，改插到表体第一行
  if (inHead && where === 'before') table.tBodies[0]?.prepend(fresh);
  else if (where === 'before') row.before(fresh);
  else row.after(fresh);
  markDirty(wrap);
  focusTableCell(fresh.cells[0] as HTMLElement);
}

function tableDeleteRow() {
  const ctx = tableContext();
  if (!ctx) return;
  const {table, row, wrap} = ctx;
  const index = Array.from(table.rows).indexOf(row);
  const focusNext = () => {
    const rows = Array.from(table.rows);
    return (rows[index] ?? rows[rows.length - 1] ?? null)?.cells[0] ?? null;
  };
  if (row.parentElement === table.tHead) {
    const firstBody = table.tBodies[0]?.rows[0] as HTMLTableRowElement | undefined;
    if (firstBody) {
      row.innerHTML = '';
      for (const cell of Array.from(firstBody.cells)) {
        const head = document.createElement('th');
        const style = (cell as HTMLElement).getAttribute('style');
        if (style) head.setAttribute('style', style);
        head.innerHTML = cell.innerHTML;
        row.appendChild(head);
      }
      firstBody.remove();
    } else {
      for (const cell of Array.from(row.cells)) cell.innerHTML = '<br>';
    }
  } else {
    row.remove();
  }
  markDirty(wrap);
  focusTableCell(focusNext());
}

function tableInsertCol(where: 'before' | 'after') {
  const ctx = tableContext();
  if (!ctx || ctx.col < 0) return;
  const {table, row, wrap, col} = ctx;
  const at = col + (where === 'after' ? 1 : 0);
  for (const target of Array.from(table.rows)) {
    const ref = target.cells[at] ?? null;
    const cell = document.createElement(target.parentElement === table.tHead ? 'th' : 'td');
    const style = (ref as HTMLElement | null)?.getAttribute('style')
      ?? (target.cells[Math.max(0, at - 1)] as HTMLElement | null)?.getAttribute('style');
    if (style) cell.setAttribute('style', style);
    cell.innerHTML = '<br>';
    target.insertBefore(cell, ref);
  }
  markDirty(wrap);
  focusTableCell(row.cells[at] as HTMLElement);
}

function tableDeleteCol() {
  const ctx = tableContext();
  if (!ctx || ctx.col < 0) return;
  const {table, row, wrap, col} = ctx;
  const total = table.rows[0]?.cells.length ?? 0;
  if (total <= 1) {
    for (const target of Array.from(table.rows)) {
      const cell = target.cells[col] as HTMLElement | undefined;
      if (cell) cell.innerHTML = '<br>';
    }
  } else {
    for (const target of Array.from(table.rows)) target.cells[col]?.remove();
  }
  markDirty(wrap);
  const at = Math.min(col, Math.max(0, (table.rows[0]?.cells.length ?? 1) - 1));
  focusTableCell(row.cells[at] as HTMLElement);
}

function onScroll() {
  if (tableTools.value.open && activeCell?.isConnected) positionTableTools(activeCell);
}

/** 块首退格：空块直接删掉；有内容就并到上一块末尾。上一块是代码/表格/分割线时吞掉按键。 */
function mergeBlockIntoPrev(wrap: HTMLElement): boolean {
  const prev = wrap.previousElementSibling as HTMLElement | null;
  if (!prev) return false;
  const leaves = mergeLeaves(prev);
  const target = leaves[leaves.length - 1];
  if (!target) return false;
  const caret = (target.textContent || '').replace(/\u200b/g, '').length;
  const sourceLeaves = mergeLeaves(wrap);
  if (sourceLeaves.length) {
    moveContentInto(sourceLeaves[0], target);
    for (const leaf of sourceLeaves.slice(1)) {
      if (leaf !== sourceLeaves[0]) {
        target.appendChild(document.createElement('br'));
        moveContentInto(leaf, target);
      }
    }
  }
  wrap.remove();
  meta.delete(wrap);
  dirtyBlocks.add(prev);
  placeCaret(target, caret);
  emitNow();
  return true;
}

/** 块尾 Delete：只并结构简单的下一块；复杂块宁可不动，也不能吞掉它的内容。 */
function mergeNextIntoBlock(wrap: HTMLElement): boolean {
  const next = wrap.nextElementSibling as HTMLElement | null;
  if (!next) return false;
  const leaves = mergeLeaves(wrap);
  const target = leaves[leaves.length - 1];
  const source = mergeLeaves(next)[0];
  if (!target || !source || source !== next.firstElementChild || next.children.length !== 1) return false;
  const caret = (target.textContent || '').replace(/\u200b/g, '').length;
  moveContentInto(source, target);
  next.remove();
  meta.delete(next);
  dirtyBlocks.add(wrap);
  placeCaret(target, caret);
  emitNow();
  return true;
}

/** 列表项首退格：嵌套项退一级；顶层项变成普通段落，后续列表项保留。 */
function listItemBackspace(li: HTMLElement): boolean {
  const list = li.parentElement;
  const wrap = closestWrap(li);
  if (!list || !wrap) return false;
  const parentLi = list.closest('li') as HTMLElement | null;
  if (parentLi) {
    parentLi.after(li);
    if (!list.children.length) list.remove();
    dirtyBlocks.add(wrap);
    placeCaret(li, 0);
    emitNow();
    return true;
  }

  const para = document.createElement('p');
  while (li.firstChild) para.appendChild(li.firstChild);
  if (list.children.length === 1) {
    list.replaceWith(para);
    wrap.dataset.kind = 'p';
    dirtyBlocks.add(wrap);
    placeCaret(para, 0);
    emitNow();
    return true;
  }
  const fresh = makeParagraphBlock();
  fresh.innerHTML = '';
  fresh.appendChild(para);
  meta.set(fresh, {src: '', sep: '\n\n'});
  const wasFirst = li === list.firstElementChild;
  li.remove();
  if (wasFirst) wrap.before(fresh);
  else wrap.after(fresh);
  dirtyBlocks.add(wrap);
  dirtyBlocks.add(fresh);
  placeCaret(para, 0);
  emitNow();
  return true;
}

function handleBackspace(event: KeyboardEvent): boolean {
  const range = currentRange();
  if (!range || !range.collapsed) return false;
  const cell = closestTag(range.startContainer, 'TD') ?? closestTag(range.startContainer, 'TH');
  if (cell) {
    // 单元格开头不能再退：否则会删单元格、并排或整张表
    if (atBoundary(cell, range.startContainer, range.startOffset, 'start')) event.preventDefault();
    return false;
  }
  const li = closestTag(range.startContainer, 'LI');
  if (li && atBoundary(li, range.startContainer, range.startOffset, 'start')) {
    event.preventDefault();
    return listItemBackspace(li);
  }
  const leaf = leafAt(range.startContainer);
  if (!leaf || leaf.tagName === 'BLOCKQUOTE' || !atBoundary(leaf, range.startContainer, range.startOffset, 'start')) return false;
  const wrap = closestWrap(leaf);
  if (!wrap) return false;
  // 代码块/表格是整体块：退格到头时只拦住，不把里面的内容拆出来并到别的块
  if (leaf.tagName === 'PRE' || leaf.closest('.wb-fence, table, .md-table-wrap')) {
    event.preventDefault();
    return true;
  }

  if (/^H[1-6]$/.test(leaf.tagName)) {
    // 标题开头退格：先退成普通段落，下一次才跨块合并
    event.preventDefault();
    const para = document.createElement('p');
    while (leaf.firstChild) para.appendChild(leaf.firstChild);
    leaf.replaceWith(para);
    wrap.dataset.kind = 'p';
    dirtyBlocks.add(wrap);
    placeCaret(para, 0);
    emitNow();
    return true;
  }
  event.preventDefault();
  return mergeBlockIntoPrev(wrap);
}

function handleDelete(event: KeyboardEvent): boolean {
  const range = currentRange();
  if (!range || !range.collapsed) return false;
  const cell = closestTag(range.startContainer, 'TD') ?? closestTag(range.startContainer, 'TH');
  if (cell) {
    if (atBoundary(cell, range.startContainer, range.startOffset, 'end')) event.preventDefault();
    return false;
  }
  const leaf = leafAt(range.startContainer);
  if (!leaf || !/^(P|H[1-6])$/.test(leaf.tagName) || !atBoundary(leaf, range.startContainer, range.startOffset, 'end')) return false;
  const wrap = closestWrap(leaf);
  if (!wrap) return false;
  event.preventDefault();
  return mergeNextIntoBlock(wrap);
}

function indentListItem(): boolean {
  const li = closestTag(currentRange()?.startContainer ?? null, 'LI');
  const list = li?.parentElement;
  const prev = li?.previousElementSibling;
  if (!li || !list || !prev) return false;
  let nested = prev.querySelector(':scope > ul, :scope > ol');
  if (!nested) {
    nested = document.createElement(list.tagName.toLowerCase() === 'ol' ? 'ol' : 'ul');
    prev.appendChild(nested);
  }
  nested.appendChild(li);
  scheduleEmit();
  return true;
}

function outdentListItem(): boolean {
  const li = closestTag(currentRange()?.startContainer ?? null, 'LI');
  const list = li?.parentElement;
  const parentLi = list?.closest('li');
  if (!li || !list || !parentLi) return false;
  parentLi.after(li);
  if (!list.children.length) list.remove();
  scheduleEmit();
  return true;
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing || composing) return;
  const mod = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();

  if (mod && !event.altKey) {
    if (key === 's') {
      event.preventDefault();
      emit('command', event.shiftKey ? 'save-as' : 'save');
      return;
    }
    if (key === 'o') { event.preventDefault(); emit('command', 'open'); return; }
    if (key === 'n') { event.preventDefault(); emit('command', 'new'); return; }
    if (event.shiftKey && key === 'p') { event.preventDefault(); emit('command', 'focus'); return; }
    if (event.shiftKey && event.code === 'Digit8') { event.preventDefault(); toggleList('ul'); return; }
    if (event.shiftKey && event.code === 'Digit7') { event.preventDefault(); toggleList('ol'); return; }
    if (event.shiftKey && event.code === 'Digit9') { event.preventDefault(); toggleList('task'); return; }
    if (event.shiftKey && key === 'q') { event.preventDefault(); toggleQuote(); return; }
    if (event.shiftKey && key === 'x') { event.preventDefault(); toggleInline('strike'); return; }
    if (event.shiftKey && key === 'h') { event.preventDefault(); toggleInline('mark'); return; }
    if (!event.shiftKey && /^[0-6]$/.test(key)) {
      event.preventDefault();
      setHeading(Number(key));
      return;
    }
    if (!event.shiftKey && key === 'b') { event.preventDefault(); toggleInline('bold'); return; }
    if (!event.shiftKey && key === 'i') { event.preventDefault(); toggleInline('italic'); return; }
    if (!event.shiftKey && key === 'e') { event.preventDefault(); toggleInline('code'); return; }
    if (!event.shiftKey && key === 'k') { event.preventDefault(); insertLink(); return; }
  }

  if (event.key === 'Enter' && !event.shiftKey && !event.altKey) {
    handleEnter(event);
    return;
  }
  if (event.key === 'Backspace') {
    if (!handleInlineBackspace(event)) handleBackspace(event);
    return;
  }
  if (event.key === 'Delete') {
    handleDelete(event);
    return;
  }
  if (event.key === 'Tab') {
    if (closestTag(currentRange()?.startContainer ?? null, 'PRE')) {
      event.preventDefault();
      insertPlainText('  ');
      scheduleEmit();
      return;
    }
    if (moveToTableCell(event.shiftKey ? -1 : 1)) {
      event.preventDefault();
      return;
    }
    if (event.shiftKey ? outdentListItem() : indentListItem()) {
      event.preventDefault();
      return;
    }
    event.preventDefault();
  }
}

/* ============================ 命令：块格式 ============================ */

function setHeading(level: number) {
  const leaf = ensureLeaf();
  if (!leaf) return;
  const range = currentRange();
  const start = range ? offsetWithin(leaf, range.startContainer, range.startOffset) : 0;
  const end = range ? offsetWithin(leaf, range.endContainer, range.endOffset) : start;
  const current = /^H[1-6]$/.test(leaf.tagName) ? Number(leaf.tagName[1]) : 0;
  const next = level && current !== level ? level : 0;
  const tag = next ? `h${next}` : 'p';
  if (leaf.tagName.toLowerCase() === tag) return;
  const replacement = document.createElement(tag);
  replacement.innerHTML = leaf.innerHTML;
  leaf.replaceWith(replacement);
  placeCaret(replacement, start, end);
  emitNow();
}

function wrapperParagraphs(wrap: HTMLElement): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (const child of Array.from(wrap.childNodes)) {
    if (child.nodeType === 1) {
      const el = child as HTMLElement;
      if (el.tagName === 'UL' || el.tagName === 'OL') {
        for (const li of Array.from(el.querySelectorAll('li'))) {
          const clone = li.cloneNode(true) as HTMLElement;
          clone.querySelectorAll('ul, ol').forEach(nested => nested.remove());
          const para = document.createElement('p');
          para.innerHTML = clone.innerHTML;
          out.push(para);
        }
        continue;
      }
      if (el.tagName === 'BLOCKQUOTE') {
        el.querySelectorAll('p').forEach(para => out.push(para.cloneNode(true) as HTMLElement));
        continue;
      }
      out.push(el);
      continue;
    }
    if ((child.textContent || '').trim()) {
      const para = document.createElement('p');
      para.appendChild(child.cloneNode(true));
      out.push(para);
    }
  }
  return out;
}

function toggleList(kind: 'ul' | 'ol' | 'task') {
  const range = currentRange();
  const wrap = closestWrap(range?.startContainer ?? null) ?? ensureWrapAtEnd();
  if (!wrap) return;
  const existing = wrap.querySelector(':scope > ul, :scope > ol');
  if (existing) {
    const paragraphs = wrapperParagraphs(wrap);
    wrap.innerHTML = '';
    for (const para of paragraphs) wrap.appendChild(para);
    if (paragraphs[0]) placeCaretAtEnd(paragraphs[0]);
    emitNow();
    return;
  }
  const sources = Array.from(wrap.children) as HTMLElement[];
  const list = document.createElement(kind === 'ol' ? 'ol' : 'ul');
  const seeds = sources.length ? sources : [document.createElement('p')];
  for (const node of seeds) {
    const li = document.createElement('li');
    if (kind === 'task') {
      li.classList.add('wb-task');
      const check = document.createElement('span');
      check.className = 'wb-check';
      check.contentEditable = 'false';
      check.setAttribute('data-checked', '0');
      li.appendChild(check);
    }
    while (node.firstChild) li.appendChild(node.firstChild);
    list.appendChild(li);
  }
  wrap.innerHTML = '';
  wrap.appendChild(list);
  const first = list.querySelector('li');
  if (first) placeCaretAtEnd(first as HTMLElement);
  emitNow();
}

function toggleQuote() {
  const wrap = closestWrap(currentRange()?.startContainer ?? null) ?? ensureWrapAtEnd();
  if (!wrap) return;
  const existing = wrap.querySelector(':scope > blockquote');
  if (existing) {
    const paragraphs = Array.from(existing.querySelectorAll('p')) as HTMLElement[];
    wrap.innerHTML = '';
    if (paragraphs.length) for (const para of paragraphs) wrap.appendChild(para);
    else wrap.innerHTML = '<p><br></p>';
    const first = wrap.querySelector('p');
    if (first) placeCaretAtEnd(first as HTMLElement);
    emitNow();
    return;
  }
  const quote = document.createElement('blockquote');
  quote.className = 'md-quote';
  for (const node of Array.from(wrap.childNodes)) {
    if (node.nodeType === 1 && /^(P|H[1-6]|UL|OL|PRE)$/.test((node as HTMLElement).tagName)) {
      quote.appendChild(node);
    } else {
      const para = document.createElement('p');
      para.appendChild(node);
      quote.appendChild(para);
    }
  }
  if (!quote.querySelector('p, ul, ol, pre')) quote.innerHTML = '<p><br></p>';
  wrap.innerHTML = '';
  wrap.appendChild(quote);
  const first = quote.querySelector('p');
  if (first) placeCaretAtEnd(first as HTMLElement);
  emitNow();
}

/* ============================ 命令：行内格式 ============================ */

const TAG_OF: Record<string, string> = {bold: 'STRONG', italic: 'EM', strike: 'DEL', mark: 'MARK', code: 'CODE'};
const MAKE_OF: Record<string, string> = {bold: 'strong', italic: 'em', strike: 'del', mark: 'mark', code: 'code'};

function unwrap(el: HTMLElement) {
  const parent = el.parentNode;
  if (!parent) return;
  while (el.firstChild) parent.insertBefore(el.firstChild, el);
  parent.removeChild(el);
}

function toggleInline(kind: 'bold' | 'italic' | 'strike' | 'mark' | 'code') {
  const range = currentRange();
  if (!range || !insideHost(range.startContainer)) return;
  const hostEl = host.value;
  if (!hostEl) return;
  const target = closestTag(range.startContainer, TAG_OF[kind]);
  if (target) {
    const start = offsetWithin(target.parentElement as HTMLElement, range.startContainer, range.startOffset);
    const parentEl = target.parentElement as HTMLElement;
    unwrap(target);
    placeCaret(parentEl, start);
    emitNow();
    return;
  }
  if (range.collapsed) {
    const node = document.createElement(MAKE_OF[kind]);
    markInlineNode(node);
    node.appendChild(document.createTextNode('\u200b'));
    range.insertNode(node);
    const inner = document.createRange();
    inner.setStart(node.firstChild as Text, 1);
    inner.collapse(true);
    const sel = selection();
    sel?.removeAllRanges();
    sel?.addRange(inner);
    scheduleEmit();
    return;
  }
  const node = document.createElement(MAKE_OF[kind]);
  markInlineNode(node);
  try {
    range.surroundContents(node);
  } catch {
    node.appendChild(range.extractContents());
    range.insertNode(node);
  }
  const inner = document.createRange();
  inner.selectNodeContents(node);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(inner);
  emitNow();
}

/* ============================ 命令：插入块 ============================ */

function ensureWrapAtEnd(): HTMLElement | null {
  const el = host.value;
  if (!el) return null;
  if (el.lastElementChild) return el.lastElementChild as HTMLElement;
  const wrap = renderBlockElement('');
  meta.set(wrap, {src: '', sep: '\n'});
  el.appendChild(wrap);
  return wrap;
}

function insertBlockAfter(wrap: HTMLElement, node: HTMLElement) {
  meta.set(node, {src: '', sep: takeSep(wrap)});
  wrap.after(node);
  const inner = node.querySelector('p, li, pre, th, td');
  if (inner) placeCaretAtEnd(inner as HTMLElement);
  void resolveImages();
  emitNow();
}

function insertTable() {
  const range = currentRange();
  const wrap = closestWrap(range?.startContainer ?? null) ?? ensureWrapAtEnd();
  if (!wrap) return;
  const fresh = document.createElement('div');
  fresh.className = 'wb-b';
  fresh.dataset.kind = 'table';
  fresh.innerHTML =
    '<div class="md-table-wrap wb-table"><table class="md-table"><thead><tr><th>列 1</th><th>列 2</th></tr></thead>' +
    '<tbody><tr><td>内容</td><td>内容</td></tr><tr><td></td><td></td></tr></tbody></table></div>';
  insertBlockAfter(wrap, fresh);
}

function insertCodeBlock() {
  const range = currentRange();
  const wrap = closestWrap(range?.startContainer ?? null) ?? ensureWrapAtEnd();
  if (!wrap) return;
  const fresh = document.createElement('div');
  fresh.className = 'wb-b';
  fresh.dataset.kind = 'fence';
  fresh.innerHTML =
    '<div class="wb-fence" data-lang=""><div class="wb-fence-bar" contenteditable="false"><span>text</span></div>' +
    '<pre class="wb-code" spellcheck="false">\u200b</pre></div>';
  insertBlockAfter(wrap, fresh);
}

function insertHr() {
  const range = currentRange();
  const wrap = closestWrap(range?.startContainer ?? null) ?? ensureWrapAtEnd();
  if (!wrap) return;
  const fresh = document.createElement('div');
  fresh.className = 'wb-b';
  fresh.dataset.kind = 'hr';
  fresh.innerHTML = '<hr class="md-hr">';
  insertBlockAfter(wrap, fresh);
  const para = document.createElement('div');
  para.className = 'wb-b';
  para.innerHTML = '<p><br></p>';
  meta.set(para, {src: '', sep: '\n\n'});
  fresh.after(para);
  placeCaret(para.querySelector('p') as HTMLElement, 0);
}

function insertImage(rel: string) {
  const range = currentRange() ?? (() => {
    const el = host.value;
    if (!el) return null;
    const wrap = el.lastElementChild as HTMLElement | null;
    const last = wrap?.querySelector('p') ?? wrap;
    if (!last) return null;
    const r = document.createRange();
    r.selectNodeContents(last);
    r.collapse(false);
    return r;
  })();
  if (!range) return;
  const img = document.createElement('img');
  img.className = 'md-img';
  img.dataset.rel = rel;
  img.dataset.loaded = '0';
  img.alt = rel.split('/').pop() || '';
  range.deleteContents();
  range.insertNode(img);
  const after = document.createRange();
  after.setStartAfter(img);
  after.collapse(true);
  const sel = selection();
  sel?.removeAllRanges();
  sel?.addRange(after);
  void resolveImages();
  emitNow();
}

/* ============================ 链接气泡 ============================ */

function normalizeUrl(raw: string): string {
  const url = raw.trim();
  if (!url) return '';
  if (/^[a-z][a-z0-9+.-]*:/i.test(url) || url.startsWith('#') || url.startsWith('/') || url.startsWith('./') || url.startsWith('../')) return url;
  return `https://${url}`;
}

function openLink(anchor: HTMLAnchorElement) {
  linkAnchor = anchor;
  const rect = anchor.getBoundingClientRect();
  linkState.value = {
    open: true,
    x: Math.max(12, Math.min(rect.left, window.innerWidth - 330)),
    y: Math.min(rect.bottom + 6, window.innerHeight - 56),
    href: anchor.getAttribute('href') || '',
  };
  void nextTick(() => {
    linkInput.value?.focus();
    linkInput.value?.select();
  });
}

function closeLink() {
  linkState.value.open = false;
  linkAnchor = null;
}

function insertLink() {
  const range = currentRange();
  if (!range || !insideHost(range.startContainer)) return;
  let anchor = closestTag(range.startContainer, 'A') as HTMLAnchorElement | null;
  if (!anchor) {
    anchor = document.createElement('a');
    anchor.setAttribute('href', 'https://');
    if (range.collapsed) {
      anchor.textContent = '链接文字';
      range.insertNode(anchor);
    } else {
      try {
        range.surroundContents(anchor);
      } catch {
        anchor.appendChild(range.extractContents());
        range.insertNode(anchor);
      }
    }
  }
  const target = anchor;
  const rect = target.getBoundingClientRect();
  linkAnchor = target;
  linkState.value = {
    open: true,
    x: Math.max(12, Math.min(rect.left, window.innerWidth - 330)),
    y: Math.min(rect.bottom + 6, window.innerHeight - 56),
    href: target.getAttribute('href') === 'https://' ? '' : target.getAttribute('href') || '',
  };
  void nextTick(() => {
    linkInput.value?.focus();
    linkInput.value?.select();
  });
}

function applyLink() {
  if (!linkAnchor) {
    closeLink();
    return;
  }
  const url = normalizeUrl(linkState.value.href);
  if (!url) {
    removeLink();
    return;
  }
  linkAnchor.setAttribute('href', url);
  const parentEl = linkAnchor.parentElement as HTMLElement | null;
  const anchor = linkAnchor;
  closeLink();
  if (parentEl) placeCaretAtEnd(anchor);
  emitNow();
}

function removeLink() {
  const anchor = linkAnchor;
  const parentEl = anchor?.parentElement as HTMLElement | null;
  if (anchor && parentEl) {
    unwrap(anchor);
    placeCaretAtEnd(parentEl);
  }
  closeLink();
  emitNow();
}

/* ============================ 图片解析 ============================ */

async function resolveImages() {
  const el = host.value;
  const resolver = props.imageResolver;
  if (!el || !resolver) return;
  for (const img of Array.from(el.querySelectorAll<HTMLImageElement>('img[data-rel]'))) {
    if (img.dataset.loaded === '1') continue;
    const rel = img.dataset.rel || '';
    if (!rel) continue;
    img.dataset.loaded = '1';
    try {
      const url = await resolver(rel);
      if (url) img.src = url;
      else img.classList.add('md-img-missing');
    } catch {
      img.classList.add('md-img-missing');
    }
  }
}

/* ============================ Mermaid 预览 ============================ */

/**
 * 给 mermaid 围栏渲染图形。源码始终留在隐藏的 <pre> 中：
 * - 用户没动过的块，保存时沿用缓存里的原始 markdown；
 * - 切到「源码」改完后，serializeFence 仍从 <pre> 读回最新内容。
 */
async function refreshMermaid() {
  const el = host.value;
  if (!el) return;
  const fences = Array.from(el.querySelectorAll<HTMLElement>('.wb-fence.wb-mermaid'));
  if (!fences.length) return;
  const generation = ++mermaidGeneration;

  for (const fence of fences) {
    const pre = fence.querySelector<HTMLElement>('pre.wb-mermaid-source');
    const holder = fence.querySelector<HTMLElement>('.wb-mermaid-preview');
    if (!pre || !holder) continue;
    const code = (pre.textContent || '').replace(/\u200b/g, '');
    const cacheKey = `${mermaidThemeKey()}\u0000${code}`;
    if (holder.dataset.code === cacheKey) continue;

    const html = await renderMermaidDiagram(code);
    if (generation !== mermaidGeneration || !holder.isConnected) continue;

    rendering = true;
    holder.innerHTML = html;
    holder.dataset.code = cacheKey;
    if (fence.dataset.view !== 'source') fence.dataset.view = 'preview';
    observer?.takeRecords();
    rendering = false;
  }
}

/** 块公式预览：源码一直留在 pre 里，渲染只替换展示区，不影响序列化。 */
async function refreshMath() {
  const el = host.value;
  if (!el) return;
  const fences = Array.from(el.querySelectorAll<HTMLElement>('.wb-fence.wb-math'));
  if (!fences.length) return;
  const generation = ++mathGeneration;

  for (const fence of fences) {
    const pre = fence.querySelector<HTMLElement>('pre.wb-math-source');
    const holder = fence.querySelector<HTMLElement>('.wb-math-preview');
    if (!pre || !holder) continue;
    const code = (pre.textContent || '').replace(/\u200b/g, '');
    if (holder.dataset.code === code) continue;
    const html = await renderMath(code, true);
    if (generation !== mathGeneration || !holder.isConnected) continue;
    rendering = true;
    holder.innerHTML = html;
    holder.dataset.code = code;
    if (fence.dataset.view !== 'source') fence.dataset.view = 'preview';
    observer?.takeRecords();
    rendering = false;
  }
}

/* ============================ 状态回报（工具栏 / 状态栏） ============================ */

let lastFormat = '';

function emitFormat() {
  const range = currentRange();
  if (!range || !insideHost(range.startContainer)) return;
  const leaf = leafAt(range.startContainer);
  const heading = leaf && /^H[1-6]$/.test(leaf.tagName) ? Number(leaf.tagName[1]) : 0;
  const li = closestTag(range.startContainer, 'LI');
  let list: FormatState['list'] = '';
  if (li) {
    const parent = li.parentElement;
    if (li.querySelector(':scope > .wb-check')) list = 'task';
    else list = parent?.tagName === 'OL' ? 'ol' : 'ul';
  }
  const state: FormatState = {
    heading,
    list,
    quote: !!closestTag(range.startContainer, 'BLOCKQUOTE'),
    bold: !!closestTag(range.startContainer, 'STRONG'),
    italic: !!closestTag(range.startContainer, 'EM'),
    strike: !!closestTag(range.startContainer, 'DEL'),
    mark: !!closestTag(range.startContainer, 'MARK'),
    code: !!closestTag(range.startContainer, 'CODE'),
    link: !!closestTag(range.startContainer, 'A'),
  };
  const key = JSON.stringify(state);
  if (key === lastFormat) return;
  lastFormat = key;
  emit('format', state);
}

function onSelectionChange() {
  updateInlineHighlight();
  emitFormat();
  updateTableTools();
}

/* ============================ 对外 API ============================ */

function flush(): string {
  emitNow();
  return currentText();
}

function focusEditor() {
  host.value?.focus();
}

function scrollToHeading(id: string) {
  const target = host.value?.querySelector<HTMLElement>(`#${id}`);
  const pane = scrollEl.value;
  if (!target || !pane) return;
  const offset = target.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
  pane.scrollTo({top: Math.max(0, offset - 12), behavior: 'smooth'});
}

defineExpose({
  flush,
  focusEditor,
  scrollToHeading,
  setHeading,
  toggleInline,
  toggleList,
  toggleQuote,
  insertTable,
  insertCodeBlock,
  insertHr,
  insertLink,
  insertImage,
});

/* ============================ 生命周期 ============================ */

watch(
  () => props.modelValue,
  value => {
    if (value === lastEmitted) return;
    if (value === currentText()) {
      lastEmitted = value;
      return;
    }
    render(value);
  },
);

onMounted(() => {
  render(props.modelValue);
  document.addEventListener('selectionchange', onSelectionChange);
  if (host.value) {
    observer = new MutationObserver(handleMutations);
    observer.observe(host.value, {childList: true, subtree: true, characterData: true});
  }
  themeObserver = new MutationObserver(() => {
    syncMdThemeAttrs();
    if (host.value?.querySelector('.wb-mermaid')) void refreshMermaid();
    if (host.value?.querySelector('.wb-math')) void refreshMath();
  });
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-theme', 'data-md-theme', 'data-md-dark'],
  });
});

onBeforeUnmount(() => {
  clearTimeout(emitTimer);
  observer?.disconnect();
  observer = null;
  themeObserver?.disconnect();
  themeObserver = null;
  document.removeEventListener('selectionchange', onSelectionChange);
});
</script>

<template>
  <div ref="scrollEl" class="wb-scroll" @scroll.passive="onScroll">
    <div
      ref="host"
      class="wb-host md-doc"
      contenteditable="true"
      spellcheck="false"
      @input="onInput"
      @keydown="onKeydown"
      @paste="onPaste"
      @click="onClick"
      @blur="onBlur"
      @compositionstart="onCompositionStart"
      @compositionend="onCompositionEnd"></div>

    <div
      v-if="linkState.open"
      class="wb-link-pop"
      :style="{left: `${linkState.x}px`, top: `${linkState.y}px`}"
      @mousedown.prevent>
      <input
        ref="linkInput"
        v-model="linkState.href"
        class="wb-link-input"
        placeholder="输入链接地址"
        spellcheck="false"
        @keydown.enter.prevent="applyLink"
        @keydown.esc.prevent="closeLink" />
      <button class="wb-link-btn ok" @click="applyLink">确定</button>
      <button class="wb-link-btn" @click="removeLink">移除</button>
    </div>

    <div
      v-if="tableTools.open"
      class="wb-table-tools"
      :style="{left: `${tableTools.x}px`, top: `${tableTools.y}px`}"
      @mousedown.prevent>
      <button type="button" title="上方插入行" @click="tableInsertRow('before')">↑行</button>
      <button type="button" title="下方插入行" @click="tableInsertRow('after')">↓行</button>
      <button type="button" title="左侧插入列" @click="tableInsertCol('before')">←列</button>
      <button type="button" title="右侧插入列" @click="tableInsertCol('after')">→列</button>
      <button type="button" title="删除当前行" @click="tableDeleteRow">删行</button>
      <button type="button" title="删除当前列" @click="tableDeleteCol">删列</button>
    </div>
  </div>
</template>

<style scoped>
.wb-scroll {
  /* 编辑区顶部内边距：占位提示要复用同一个值，才能和第一行文字对齐 */
  --wb-pad-top: 28px;
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: auto;
  scrollbar-width: thin;
}

.wb-host {
  min-height: 100%;
  max-width: 760px;
  margin: 0 auto;
  padding: var(--wb-pad-top) 30px 40vh;
  outline: none;
  caret-color: var(--brand);
}

.wb-host:focus {
  outline: none;
}

.wb-b {
  margin: 0;
}

.wb-host :deep(p),
.wb-host :deep(li),
.wb-host :deep(th),
.wb-host :deep(td) {
  position: relative;
}

/* 空块也要能点进去 */
.wb-host :deep(p:empty)::after,
.wb-host :deep(td:empty)::after,
.wb-host :deep(th:empty)::after,
.wb-host :deep(li:empty)::after {
  content: '\200B';
}

/* ---------- 空文档提示 ---------- */
/* 提示是段落里的一个不可编辑行内节点（不是浮层，也不是伪元素）：
   它和正文共用这一行的行盒，光标落在它前面的插入点，
   所以位置、基线、左边距天然和正文一致，引擎之间也不会有差异。 */
.wb-host :deep(.wb-ghost) {
  color: color-mix(in srgb, var(--muted) 70%, transparent);
  pointer-events: none;
  user-select: none;
}


/* ---------- 代码块（innerHTML 插入的节点拿不到 scoped 属性，必须 :deep） ---------- */
.wb-host :deep(.wb-fence) {
  margin: .9em 0;
  border: 1px solid var(--line);
  border-radius: 10px;
  overflow: hidden;
  background: color-mix(in srgb, var(--canvas) 70%, var(--surface));
}

.wb-host :deep(.wb-fence-bar) {
  display: flex;
  align-items: center;
  padding: 5px 12px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 74%, transparent);
  font-size: 10px;
  letter-spacing: .06em;
  text-transform: uppercase;
  color: var(--muted);
  user-select: none;
}

.wb-host :deep(.wb-code) {
  margin: 0;
  padding: 12px 14px;
  overflow-x: auto;
  white-space: pre-wrap;
  word-break: break-word;
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: 12.5px;
  line-height: 1.7;
  tab-size: 2;
  color: var(--ink);
  outline: none;
}

/* ---------- Mermaid：默认出图，点「源码」才露出可编辑的代码 ---------- */
.wb-host :deep(.wb-mermaid .wb-fence-bar) {
  justify-content: space-between;
}

.wb-host :deep(.wb-mermaid-toggle) {
  padding: 2px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: var(--surface);
  color: var(--muted);
  font: inherit;
  font-size: 10px;
  letter-spacing: normal;
  text-transform: none;
  cursor: pointer;
}

.wb-host :deep(.wb-mermaid-toggle:hover) {
  border-color: color-mix(in srgb, var(--brand) 50%, var(--line));
  color: var(--brand);
}

.wb-host :deep(.wb-mermaid[data-view='preview'] .wb-mermaid-source),
.wb-host :deep(.wb-mermaid[data-view='source'] .wb-mermaid-preview),
.wb-host :deep(.wb-math[data-view='preview'] .wb-math-source),
.wb-host :deep(.wb-math[data-view='source'] .wb-math-preview) {
  display: none;
}

.wb-host :deep(.wb-mermaid-preview) {
  padding: 14px;
  overflow-x: auto;
  text-align: center;
  background: var(--surface);
  user-select: none;
}

.wb-host :deep(.wb-mermaid-preview svg) {
  display: block;
  max-width: 100%;
  height: auto;
  margin: 0 auto;
}

.wb-host :deep(.wb-mermaid-loading) {
  color: var(--muted);
  font-size: 12px;
}

.wb-host :deep(.md-mermaid-error) {
  padding: 10px 12px;
  border: 1px solid color-mix(in srgb, #e5484d 45%, var(--line));
  border-radius: 8px;
  background: color-mix(in srgb, #e5484d 8%, var(--surface));
  color: #d13438;
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.6;
  text-align: left;
  white-space: pre-wrap;
  word-break: break-word;
}

/* ---------- 块公式 ---------- */
.wb-host :deep(.wb-math-preview) {
  padding: 16px 12px;
  overflow-x: auto;
  text-align: center;
  background: var(--surface);
  user-select: none;
}

.wb-host :deep(.wb-math-loading) {
  color: var(--muted);
  font-size: 12px;
}

.wb-host :deep(.wb-math .katex-display) {
  margin: 0;
}

.wb-host :deep(.wb-math-toggle) {
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--canvas);
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
}

.wb-host :deep(.wb-math-toggle:hover) {
  color: var(--ink);
}

.wb-host :deep(.md-math-error) {
  color: #d13438;
  font-size: 12px;
}

.wb-host :deep(.md-math-inline) {
  padding: 0 3px;
  border-radius: 4px;
  background: color-mix(in srgb, var(--brand) 8%, transparent);
  color: var(--ink);
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: .92em;
}

.wb-host :deep(.md-fn-ref) {
  color: var(--brand);
  font-size: .82em;
  user-select: none;
}

/* ---------- 脚注定义块 ---------- */
.wb-host :deep(.wb-fn-def) {
  padding: 6px 0;
  color: var(--muted);
  font-size: 12.5px;
}

.wb-host :deep(.wb-fn-label) {
  margin-right: 6px;
  color: var(--muted-foreground);
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  user-select: none;
}

.wb-host :deep(.wb-fn-text) {
  color: var(--ink);
}

/* ---------- 行内标记：光标进入格式时露出 ** / * / ` / ~~ ---------- */
.wb-host :deep([data-md]) {
  position: relative;
}

.wb-host :deep(.wb-inline-active[data-md])::before,
.wb-host :deep(.wb-inline-active[data-md])::after {
  content: attr(data-md);
  position: absolute;
  top: 0;
  color: var(--muted-foreground);
  font-family: 'SFMono-Regular', ui-monospace, Menlo, Consolas, monospace;
  font-size: 11px;
  line-height: inherit;
  opacity: .75;
  pointer-events: none;
  user-select: none;
}

.wb-host :deep(.wb-inline-active[data-md])::before {
  right: 100%;
  margin-right: 1px;
}

.wb-host :deep(.wb-inline-active[data-md])::after {
  left: 100%;
  margin-left: 1px;
}

/* ---------- 任务列表勾选框 ---------- */
.wb-host :deep(.wb-check) {
  display: inline-block;
  width: 14px;
  height: 14px;
  margin-right: 7px;
  vertical-align: -2px;
  border: 1px solid color-mix(in srgb, var(--muted) 60%, transparent);
  border-radius: 4px;
  background: color-mix(in srgb, var(--surface) 80%, transparent);
  cursor: pointer;
  position: relative;
}

.wb-host :deep(.wb-check[data-checked='1']) {
  border-color: var(--brand);
  background: color-mix(in srgb, var(--brand) 16%, transparent);
}

.wb-host :deep(.wb-check[data-checked='1'])::after {
  content: '';
  position: absolute;
  left: 4px;
  top: 1px;
  width: 4px;
  height: 8px;
  border-right: 1.6px solid var(--brand);
  border-bottom: 1.6px solid var(--brand);
  transform: rotate(40deg);
}

.wb-host :deep(li:has(> .wb-check)) {
  list-style: none;
  margin-left: -1.15em;
}

/* ---------- 图片 ---------- */
.wb-host :deep(.md-img) {
  cursor: default;
}

/* ---------- 链接气泡 ---------- */
.wb-link-pop {
  position: fixed;
  z-index: 60;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 5px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: 0 12px 30px rgb(0 0 0 / 16%);
}

/* 表格光标工具条：绝对定位在滚动内容里，跟着表格一起滚 */
.wb-table-tools {
  position: absolute;
  z-index: 55;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 4px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--surface);
  box-shadow: 0 8px 24px rgb(0 0 0 / 14%);
}

.wb-table-tools button {
  min-width: 30px;
  height: 24px;
  padding: 0 6px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
}

.wb-table-tools button:hover {
  background: var(--canvas);
  color: var(--ink);
}

.wb-link-input {
  width: 190px;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--canvas);
  color: var(--ink);
  font-size: 12px;
  outline: none;
}

.wb-link-input:focus {
  border-color: color-mix(in srgb, var(--brand) 46%, transparent);
}

.wb-link-btn {
  height: 26px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 11.5px;
  cursor: pointer;
}

.wb-link-btn:hover {
  background: color-mix(in srgb, var(--brand) 9%, transparent);
  color: var(--ink);
}

.wb-link-btn.ok {
  color: var(--brand);
}
</style>
