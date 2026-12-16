/**
 * 编辑器桥接层（文档中心架构的「编辑层」）。
 *
 * 页面里同时存在两套编辑内核：
 * - 可视化：MarkdownWysiwyg（块级缓存 + contenteditable）
 * - 源码：MdSourcePane（textarea + 实时预览）
 *
 * 本模块把「当前模式 / 专注 / 格式状态 / 双模式共用的编辑命令」收敛到一处：
 * 工具栏、右键菜单、原生菜单、快捷键都只调用这里的方法，不再关心当前是哪种模式。
 */
import {nextTick, ref, type Ref} from 'vue';
import type {FormatState} from '../components/MarkdownWysiwyg.vue';
import type {EditorMode, InlineKind, ListKind} from './types';

export interface WysEditorApi {
  flush: () => string;
  focusEditor: () => void;
  scrollToHeading: (id: string) => void;
  activeHeadingId: () => string;
  setHeading: (level: number) => void;
  toggleInline: (kind: InlineKind) => void;
  toggleList: (kind: ListKind) => void;
  toggleQuote: () => void;
  insertTable: () => void;
  insertCodeBlock: () => void;
  insertHr: () => void;
  insertLink: () => void;
  insertImage: (rel: string) => void;
  undo: () => void;
  redo: () => void;
  findNext: (query: string, caseSensitive: boolean, backwards: boolean) => {found: boolean; current: number; total: number} | undefined;
  replaceCurrent: (query: string, replacement: string, caseSensitive: boolean) => {replaced: boolean; found: boolean; current: number; total: number} | undefined;
  replaceAllInDoc: (query: string, replacement: string, caseSensitive: boolean) => number;
}

export interface EditResult {
  text: string;
  start: number;
  end: number;
}

export interface SourceEditorApi {
  focus: () => void;
  applyEdit: (transform: (text: string, start: number, end: number) => EditResult) => Promise<void>;
  wrapSelection: (before: string, after?: string) => void;
  insertText: (snippet: string) => void;
  prefixLines: (prefix: string | ((index: number) => string), pattern: RegExp) => void;
  undo: () => void;
  redo: () => void;
  findNext: (query: string, caseSensitive: boolean, backwards: boolean) => {current: number; total: number} | null;
  replaceCurrent: (query: string, replacement: string, caseSensitive: boolean) => Promise<{current: number; total: number} | null>;
  replaceAll: (query: string, replacement: string, caseSensitive: boolean) => Promise<number>;
  alignToHeading: (index: number) => void;
  activeHeadingIndex: () => number;
  activeHeadingId: () => string;
  scrollPreviewToHeading: (id: string) => void;
}

export const MODE_KEY = 'md-mode';
export const FOCUS_KEY = 'md-focus';
export const ZOOM_DEFAULT = 1;
export const ZOOM_MIN = 0.8;
export const ZOOM_MAX = 1.5;

function emptyFormat(): FormatState {
  return {heading: 0, list: '', quote: false, bold: false, italic: false, strike: false, mark: false, code: false, link: false};
}

function readMode(): EditorMode {
  try {
    const stored = localStorage.getItem(MODE_KEY);
    if (stored === 'source' || stored === 'wysiwyg') return stored;
  } catch { /* 隐私模式忽略 */ }
  return 'wysiwyg';
}

export function useMarkdownEditor(content: Ref<string>) {
  const mode = ref<EditorMode>(readMode());
  const focus = ref(false);
  const format = ref<FormatState>(emptyFormat());
  const wys = ref<WysEditorApi | null>(null);
  const source = ref<SourceEditorApi | null>(null);

  /** 当前模式视口顶部的标题序号（没有则 -1）：可视化看滚动视口，源码看 textarea 滚动位置 */
  function captureHeadingIndex(): number {
    if (mode.value === 'wysiwyg') {
      const id = wys.value?.activeHeadingId() || '';
      const match = /(\d+)$/.exec(id);
      return match ? Number(match[1]) : -1;
    }
    return source.value?.activeHeadingIndex() ?? -1;
  }

  /** 保存前把编辑器里还没回写到 content 的输入落下来 */
  function flushEditor() {
    if (mode.value !== 'wysiwyg' || !wys.value) return;
    const text = wys.value.flush();
    if (typeof text === 'string' && text !== content.value) content.value = text;
  }

  async function setMode(next: EditorMode) {
    if (mode.value === next) return;
    const anchor = captureHeadingIndex();
    flushEditor();
    mode.value = next;
    format.value = emptyFormat();
    try {
      localStorage.setItem(MODE_KEY, next);
    } catch { /* 隐私模式下忽略 */ }
    await nextTick();
    if (next === 'source') {
      source.value?.alignToHeading(anchor);
    } else if (anchor >= 0) {
      // 先聚焦再滚动：focus 会把光标（文档开头）拉进视口，顺序反过来会把恢复的滚动位置顶回 0
      wys.value?.focusEditor();
      wys.value?.scrollToHeading(`wb-h-${anchor}`);
    }
  }

  function toggleMode() {
    void setMode(mode.value === 'wysiwyg' ? 'source' : 'wysiwyg');
  }

  function toggleFocus() {
    focus.value = !focus.value;
  }

  /* ---------------- 双模式共用的编辑命令 ---------------- */

  function doHeading(level: number) {
    if (mode.value === 'wysiwyg') {
      wys.value?.setHeading(level);
      return;
    }
    if (level === 0) source.value?.prefixLines('', /^#{1,6}\s+/);
    else source.value?.prefixLines(`${'#'.repeat(level)} `, /^#{1,6}\s+/);
  }

  function doInline(kind: InlineKind) {
    if (mode.value === 'wysiwyg') {
      wys.value?.toggleInline(kind);
      return;
    }
    const marks: Record<InlineKind, string> = {bold: '**', italic: '*', strike: '~~', mark: '==', code: '`'};
    source.value?.wrapSelection(marks[kind]);
  }

  function doList(kind: ListKind) {
    if (mode.value === 'wysiwyg') {
      wys.value?.toggleList(kind);
      return;
    }
    if (kind === 'ul') source.value?.prefixLines('- ', /^[-*+]\s+/);
    else if (kind === 'ol') source.value?.prefixLines(index => `${index + 1}. `, /^\d{1,9}[.)]\s+/);
    else source.value?.prefixLines('- [ ] ', /^[-*+]\s+\[[ xX]\]\s+/);
  }

  function doQuote() {
    if (mode.value === 'wysiwyg') {
      wys.value?.toggleQuote();
      return;
    }
    source.value?.prefixLines('> ', /^>\s?/);
  }

  function doLink() {
    if (mode.value === 'wysiwyg') {
      wys.value?.insertLink();
      return;
    }
    void source.value?.applyEdit((text, start, end) => {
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
    if (mode.value === 'wysiwyg') {
      wys.value?.insertTable();
      return;
    }
    source.value?.insertText('| 列 1 | 列 2 |\n| --- | --- |\n| 内容 | 内容 |\n');
  }

  function doCodeBlock() {
    if (mode.value === 'wysiwyg') {
      wys.value?.insertCodeBlock();
      return;
    }
    source.value?.insertText('```js\n\n```\n');
  }

  function doHr() {
    if (mode.value === 'wysiwyg') {
      wys.value?.insertHr();
      return;
    }
    source.value?.insertText('\n---\n');
  }

  function undoRedo(redo: boolean) {
    if (mode.value === 'wysiwyg') {
      if (redo) wys.value?.redo();
      else wys.value?.undo();
      return;
    }
    if (redo) source.value?.redo();
    else source.value?.undo();
  }

  return {
    mode,
    focus,
    format,
    wys,
    source,
    flushEditor,
    setMode,
    toggleMode,
    toggleFocus,
    captureHeadingIndex,
    doHeading,
    doInline,
    doList,
    doQuote,
    doLink,
    doTable,
    doCodeBlock,
    doHr,
    undoRedo,
  };
}
