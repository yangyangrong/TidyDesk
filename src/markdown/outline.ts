/**
 * 文档大纲（侧栏目录）：条目、当前项、折叠状态与跳转。
 *
 * 条目由两个编辑器（可视化 / 源码预览）的 outline 事件写入；
 * 当前项在正文滚动时通过 `syncActive` 更新；折叠状态持久化到 localStorage。
 */
import {nextTick, ref, type Ref} from 'vue';
import type {OutlineItem} from '../services/markdown';
import type {SourceEditorApi, WysEditorApi} from './editor';
import type {EditorMode} from './types';

const OUTLINE_OPEN_KEY = 'tidydesk-md-outline-open';

function readOutlineOpen(): boolean {
  try {
    return localStorage.getItem(OUTLINE_OPEN_KEY) !== '0';
  } catch {
    return true;
  }
}

export interface MarkdownOutlineOptions {
  mode: Ref<EditorMode>;
  wys: Ref<WysEditorApi | null>;
  source: Ref<SourceEditorApi | null>;
}

export function useMarkdownOutline(options: MarkdownOutlineOptions) {
  const items = ref<OutlineItem[]>([]);
  const activeId = ref('');
  const open = ref(readOutlineOpen());
  /** 点击目录后短暂锁定当前项，避免平滑滚动的中间帧立刻把高亮拉回上一个标题 */
  let activeLockUntil = 0;

  function setOpen(value: boolean) {
    open.value = value;
    try {
      localStorage.setItem(OUTLINE_OPEN_KEY, value ? '1' : '0');
    } catch { /* 隐私模式忽略 */ }
  }

  function toggle() {
    setOpen(!open.value);
  }

  function setItems(next: OutlineItem[]) {
    items.value = next;
    if (activeId.value && !next.some(item => item.id === activeId.value)) activeId.value = '';
    if (!next.length) activeId.value = '';
    else if (!activeId.value) void nextTick(syncActive);
  }

  function reset() {
    items.value = [];
    activeId.value = '';
  }

  /** 正文滚动 / 光标变化后刷新当前标题 */
  function syncActive() {
    if (performance.now() < activeLockUntil) return;
    if (!items.value.length) {
      activeId.value = '';
      return;
    }
    const next = options.mode.value === 'wysiwyg'
      ? options.wys.value?.activeHeadingId() || ''
      : options.source.value?.activeHeadingId() || '';
    if (next && next !== activeId.value && items.value.some(item => item.id === next)) {
      activeId.value = next;
    }
  }

  function jumpTo(item: OutlineItem, index: number) {
    activeLockUntil = performance.now() + 650;
    activeId.value = item.id;
    if (options.mode.value === 'wysiwyg') {
      options.wys.value?.scrollToHeading(item.id);
      options.wys.value?.focusEditor();
      return;
    }
    options.source.value?.scrollPreviewToHeading(item.id);
    options.source.value?.alignToHeading(index);
    options.source.value?.focus();
  }

  return {
    items,
    activeId,
    open,
    setOpen,
    toggle,
    setItems,
    reset,
    syncActive,
    jumpTo,
  };
}
