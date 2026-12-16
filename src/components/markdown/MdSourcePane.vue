<script setup lang="ts">
/**
 * 源码模式面板：左侧 Markdown 原文 textarea，右侧实时预览（专注模式下只留源码）。
 *
 * 源码模式的所有文本编辑、查找替换、滚动同步与预览增强（图片 / Mermaid / KaTeX）
 * 都收敛在本组件里，页面层只通过 defineExpose 的方法调用它，保持两套编辑内核边界清晰。
 */
import {computed, nextTick, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {PenLine} from 'lucide-vue-next';
import {renderMarkdown, type OutlineItem, type RenderOptions} from '../../services/markdown';
import {mermaidThemeKey, renderMermaidDiagram} from '../../services/mermaid';
import {renderMath} from '../../services/katex';
import type {EditResult} from '../../markdown/editor';
import type {EditorCommand, FindInfo} from '../../markdown/types';

const props = defineProps<{
  modelValue: string;
  spellcheck?: boolean;
  options?: RenderOptions;
  imageResolver?: (rel: string) => Promise<string | null>;
  /** 专注模式：只留原文，不显示预览 */
  single?: boolean;
}>();

const emit = defineEmits<{
  'update:modelValue': [value: string];
  outline: [items: OutlineItem[]];
  'cursor-line': [line: number];
  command: [name: EditorCommand];
  scroll: [];
}>();

const editorEl = ref<HTMLTextAreaElement | null>(null);
const previewEl = ref<HTMLElement | null>(null);

/* ============================ 预览渲染 ============================ */

const renderSource = ref(props.modelValue);
let renderTimer: ReturnType<typeof setTimeout> | undefined;

watch(
  () => props.modelValue,
  value => {
    clearTimeout(renderTimer);
    renderTimer = setTimeout(() => {
      renderSource.value = value;
    }, 90);
  },
);

const rendered = computed(() => renderMarkdown(renderSource.value, props.options));

watch(rendered, () => {
  void nextTick(() => {
    emit('outline', rendered.value.outline);
    void resolveImages();
    void resolveMermaid();
    void resolveMath();
  });
});

/* ---------------- 预览增强：图片 ---------------- */

async function resolveImages() {
  const root = previewEl.value;
  const resolver = props.imageResolver;
  if (!root || !resolver) return;
  for (const img of Array.from(root.querySelectorAll<HTMLImageElement>('img[data-rel]'))) {
    const rel = img.dataset.rel || '';
    if (!rel || img.dataset.loaded === '1') continue;
    img.dataset.loaded = '1';
    const url = await resolver(rel);
    if (url) img.src = url;
    else img.classList.add('md-img-missing');
  }
}

/* ---------------- 预览增强：Mermaid ---------------- */

let mermaidGeneration = 0;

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

/* ---------------- 预览增强：KaTeX ---------------- */

let mathGeneration = 0;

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
  const refEl = target?.closest<HTMLElement>('.md-fn-ref');
  if (!refEl || !previewEl.value) return;
  const id = refEl.dataset.fn || '';
  const item = Array.from(previewEl.value.querySelectorAll<HTMLElement>('.md-fn-item')).find(node => node.dataset.fn === id);
  item?.scrollIntoView({behavior: 'smooth', block: 'center'});
}

/* ============================ 源码文本编辑 ============================ */

async function applyEdit(transform: (text: string, start: number, end: number) => EditResult) {
  const ta = editorEl.value;
  if (!ta) return;
  const next = transform(props.modelValue, ta.selectionStart, ta.selectionEnd);
  emit('update:modelValue', next.text);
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
  const text = props.modelValue;
  const pos = ta ? ta.selectionStart : 0;
  const start = text.lastIndexOf('\n', pos - 1) + 1;
  const endRaw = text.indexOf('\n', pos);
  const end = endRaw === -1 ? text.length : endRaw;
  return {start, end, text: text.slice(start, end)};
}

function syncCursorLine() {
  const ta = editorEl.value;
  if (!ta) return;
  emit('cursor-line', ta.value.slice(0, ta.selectionStart).split('\n').length);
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

function onInput(event: Event) {
  const ta = event.target as HTMLTextAreaElement;
  emit('update:modelValue', ta.value);
  syncCursorLine();
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  const mod = event.metaKey || event.ctrlKey;
  const key = event.key.toLowerCase();

  if (mod && key === 'f') { event.preventDefault(); emit('command', 'find'); return; }
  if (mod && key === 's') { event.preventDefault(); emit('command', event.shiftKey ? 'save-as' : 'save'); return; }
  if (mod && key === 'o') { event.preventDefault(); emit('command', 'open'); return; }
  if (mod && key === 'n') { event.preventDefault(); emit('command', 'new'); return; }
  if (mod && key === 'b') { event.preventDefault(); wrapSelection('**'); return; }
  if (mod && key === 'i') { event.preventDefault(); wrapSelection('*'); return; }
  if (mod && key === 'e') { event.preventDefault(); wrapSelection('`'); return; }
  if (mod && key === 'k') {
    event.preventDefault();
    insertLinkSnippet();
    return;
  }
  if (mod && !event.shiftKey && /^[0-6]$/.test(key)) {
    event.preventDefault();
    const level = Number(key);
    if (level === 0) prefixLines('', /^#{1,6}\s+/);
    else prefixLines(`${'#'.repeat(level)} `, /^#{1,6}\s+/);
    return;
  }
  if (mod && event.shiftKey && key === 'p') { event.preventDefault(); emit('command', 'focus'); return; }
  if (event.key === 'Tab') { event.preventDefault(); insertText('  '); return; }
  if (event.key === 'Enter' && !event.shiftKey && !event.altKey) continueList(event);
}

function insertLinkSnippet() {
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

function undo() {
  const ta = editorEl.value;
  if (!ta) return;
  ta.focus();
  try {
    document.execCommand('undo');
  } catch { /* 忽略 */ }
}

function redo() {
  const ta = editorEl.value;
  if (!ta) return;
  ta.focus();
  try {
    document.execCommand('redo');
  } catch { /* 忽略 */ }
}

/* ============================ 查找 / 替换 ============================ */

function textMatches(query: string, caseSensitive: boolean): number[] {
  const text = props.modelValue;
  if (!text || !query) return [];
  const haystack = caseSensitive ? text : text.toLowerCase();
  const needle = caseSensitive ? query : query.toLowerCase();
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
  const line = props.modelValue.slice(0, pos).split('\n').length;
  const lineHeight = parseFloat(getComputedStyle(ta).lineHeight) || 22;
  const target = Math.max(0, (line - 5) * lineHeight);
  if (Math.abs(ta.scrollTop - target) > lineHeight) ta.scrollTop = target;
}

function findNext(query: string, caseSensitive: boolean, backwards: boolean): FindInfo | null {
  const ta = editorEl.value;
  if (!ta) return null;
  const matches = textMatches(query, caseSensitive);
  if (!matches.length) return {current: 0, total: 0};
  const length = query.length;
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
  return {current: index + 1, total: matches.length};
}

async function replaceCurrent(query: string, replacement: string, caseSensitive: boolean): Promise<FindInfo | null> {
  const ta = editorEl.value;
  if (!ta || !query) return null;
  const matches = textMatches(query, caseSensitive);
  if (!matches.length) return {current: 0, total: 0};
  const start = ta.selectionStart;
  const end = ta.selectionEnd;
  const exact = matches.some(pos => pos === start && end === start + query.length);
  if (exact) {
    await applyEdit((text, s, e) => ({
      text: text.slice(0, s) + replacement + text.slice(e),
      start: s + replacement.length,
      end: s + replacement.length,
    }));
  }
  return findNext(query, caseSensitive, false);
}

async function replaceAll(query: string, replacement: string, caseSensitive: boolean): Promise<number> {
  if (!query) return 0;
  const matches = textMatches(query, caseSensitive);
  if (!matches.length) return 0;
  let next = props.modelValue;
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    const start = matches[i];
    next = next.slice(0, start) + replacement + next.slice(start + query.length);
  }
  emit('update:modelValue', next);
  await nextTick();
  const ta = editorEl.value;
  if (ta) {
    const pos = Math.min(matches[0], next.length);
    ta.focus();
    ta.setSelectionRange(pos, pos);
    scrollTextareaToOffset(ta, pos);
    syncCursorLine();
  }
  return matches.length;
}

/* ============================ 滚动同步 / 大纲 ============================ */

let syncLock = 0;

function onEditorScroll() {
  syncCursorLine();
  emit('scroll');
  if (props.single) return;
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
  emit('scroll');
  if (props.single) return;
  const ta = editorEl.value;
  const pane = previewEl.value;
  if (!ta || !pane) return;
  if (performance.now() < syncLock) return;
  const pmax = pane.scrollHeight - pane.clientHeight;
  const ratio = pmax > 0 ? pane.scrollTop / pmax : 0;
  syncLock = performance.now() + 160;
  ta.scrollTop = (ta.scrollHeight - ta.clientHeight) * ratio;
}

/**
 * 当前 textarea 视口顶部所在的标题序号（没有则 -1）。
 * 与 alignToHeading 互为逆运算：alignToHeading 把标题滚动到距顶部 3 行的位置，
 * 这里按 scrollTop 换算回顶部行号，再取该行之上（含）最近的标题。
 * 这样源码模式滚动预览/源码后切回可视化，能保持“正在看的位置”而不是光标位置。
 */
function activeHeadingIndex(): number {
  const ta = editorEl.value;
  if (!ta) return -1;
  const lines = props.modelValue.split('\n');
  const lineHeight = parseFloat(getComputedStyle(ta).lineHeight) || 22;
  const topLine = Math.min(lines.length - 1, Math.max(0, Math.floor(ta.scrollTop / lineHeight + 3)));
  let count = 0;
  for (let i = 0; i <= topLine; i += 1) {
    if (/^#{1,6}\s+/.test(lines[i])) count += 1;
  }
  return count - 1;
}

/** 预览视口顶部的标题 id（用于大纲高亮） */
function activeHeadingId(): string {
  const pane = previewEl.value;
  if (!pane) return '';
  const heads = Array.from(pane.querySelectorAll<HTMLElement>('.md-doc h1, .md-doc h2, .md-doc h3, .md-doc h4, .md-doc h5, .md-doc h6'));
  if (!heads.length) return '';
  // 滚到底部时直接高亮最后一个标题
  if (pane.scrollHeight > pane.clientHeight + 2 && pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 2) return heads[heads.length - 1].id || '';
  const top = pane.getBoundingClientRect().top + 24;
  let active = heads[0].id || '';
  for (const head of heads) {
    if (head.getBoundingClientRect().top <= top) active = head.id;
    else break;
  }
  return active;
}

/** 滚动到第 index 个标题所在行（模式切换恢复位置用） */
function alignToHeading(index: number) {
  const ta = editorEl.value;
  if (!ta || index < 0) return;
  const lines = props.modelValue.split('\n');
  let seen = 0;
  let lineNo = 0;
  for (let i = 0; i < lines.length; i += 1) {
    if (/^#{1,6}\s+/.test(lines[i])) {
      if (seen === index) {
        lineNo = i;
        break;
      }
      seen += 1;
    }
  }
  const lineHeight = parseFloat(getComputedStyle(ta).lineHeight) || 22;
  ta.scrollTop = Math.max(0, (lineNo - 3) * lineHeight);
  syncCursorLine();
  // 自己设定的滚动位置不回传给 textarea（否则预览滚动事件会按比例把 textarea 又拽走）
  syncLock = performance.now() + 200;
  const pane = previewEl.value;
  if (pane && !props.single) {
    // 预览按“同一个标题”对齐，而不是按滚动比例换算（比例换算会让预览停在上一个小节）
    const item = rendered.value.outline[index];
    const target = item ? pane.querySelector<HTMLElement>(`#${item.id}`) : null;
    if (target) {
      const top = target.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
      pane.scrollTop = Math.max(0, top - 12);
    } else {
      const max = ta.scrollHeight - ta.clientHeight;
      pane.scrollTop = (pane.scrollHeight - pane.clientHeight) * (max > 0 ? ta.scrollTop / max : 0);
    }
  }
}

function scrollPreviewToHeading(id: string) {
  const pane = previewEl.value;
  const target = pane?.querySelector<HTMLElement>(`#${id}`);
  if (!pane || !target) return;
  const offset = target.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
  pane.scrollTo({top: Math.max(0, offset - 12), behavior: 'smooth'});
}

/* ============================ 生命周期 ============================ */

let themeObserver: MutationObserver | null = null;

onMounted(() => {
  emit('outline', rendered.value.outline);
  emit('cursor-line', 1);
  void nextTick(() => {
    void resolveImages();
    void resolveMermaid();
    void resolveMath();
  });
  themeObserver = new MutationObserver(() => void rerenderMermaid());
  themeObserver.observe(document.documentElement, {attributes: true, attributeFilter: ['data-theme']});
});

onBeforeUnmount(() => {
  clearTimeout(renderTimer);
  themeObserver?.disconnect();
  themeObserver = null;
});

defineExpose({
  focus: () => editorEl.value?.focus(),
  applyEdit,
  wrapSelection,
  insertText,
  prefixLines,
  undo,
  redo,
  findNext,
  replaceCurrent,
  replaceAll,
  alignToHeading,
  activeHeadingIndex,
  activeHeadingId,
  scrollPreviewToHeading,
});
</script>

<template>
  <div class="md-panes" :class="{ 'is-single': single }">
    <section class="md-editor">
      <div class="md-area-wrap">
        <textarea
          ref="editorEl"
          :value="modelValue"
          class="md-area"
          :spellcheck="spellcheck ? 'true' : 'false'"
          placeholder="在这里开始写 Markdown……"
          @input="onInput"
          @scroll="onEditorScroll"
          @keydown="onKeydown"
          @keyup="syncCursorLine"
          @click="syncCursorLine"></textarea>
      </div>
    </section>

    <section v-if="!single" class="md-preview-wrap">
      <div class="md-preview-head">
        <span>预览</span>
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
</template>
