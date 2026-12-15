/**
 * 查找 / 替换（两种编辑模式共用一套状态与入口）。
 *
 * - 可视化模式：交给 MarkdownWysiwyg 的 findNext / replaceCurrent / replaceAllInDoc
 * - 源码模式：交给 MdSourcePane 的 findNext / replaceCurrent / replaceAll
 * 本模块只维护查找栏状态、匹配计数与全局 Enter 行为，屏蔽模式差异。
 */
import {nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref} from 'vue';
import type {SourceEditorApi, WysEditorApi} from './editor';
import type {EditorMode, FindInfo} from './types';

export interface FindBarApi {
  focusInput: () => void;
}

export interface MarkdownFindOptions {
  mode: Ref<EditorMode>;
  wys: Ref<WysEditorApi | null>;
  source: Ref<SourceEditorApi | null>;
  flash: (message: string, ms?: number) => void;
}

export function useMarkdownFind(options: MarkdownFindOptions) {
  const findOpen = ref(false);
  const findQuery = ref('');
  const replaceWith = ref('');
  const caseSensitive = ref(false);
  const findInfo = ref<FindInfo>({current: 0, total: 0});
  const findBar = ref<FindBarApi | null>(null);

  watch([findQuery, caseSensitive], () => {
    findInfo.value = {current: 0, total: 0};
  });

  function openFind() {
    findOpen.value = true;
    void nextTick(() => findBar.value?.focusInput());
  }

  function closeFind() {
    findOpen.value = false;
    findInfo.value = {current: 0, total: 0};
    if (options.mode.value === 'wysiwyg') options.wys.value?.focusEditor();
    else options.source.value?.focus();
  }

  function toggleCase() {
    caseSensitive.value = !caseSensitive.value;
  }

  function doFind(backwards: boolean) {
    const query = findQuery.value;
    if (!query) return;
    const cs = caseSensitive.value;
    if (options.mode.value === 'wysiwyg') {
      const result = options.wys.value?.findNext(query, cs, backwards);
      if (result) findInfo.value = {current: result.current, total: result.total};
      return;
    }
    const result = options.source.value?.findNext(query, cs, backwards);
    if (result) findInfo.value = result;
  }

  async function replaceOne() {
    const query = findQuery.value;
    if (!query) return;
    const cs = caseSensitive.value;
    const replacement = replaceWith.value;
    if (options.mode.value === 'wysiwyg') {
      const result = options.wys.value?.replaceCurrent(query, replacement, cs);
      if (result) findInfo.value = {current: result.current, total: result.total};
      return;
    }
    const result = await options.source.value?.replaceCurrent(query, replacement, cs);
    if (result) findInfo.value = result;
  }

  async function replaceAll() {
    const query = findQuery.value;
    if (!query) return;
    const cs = caseSensitive.value;
    const replacement = replaceWith.value;
    let count = 0;
    if (options.mode.value === 'wysiwyg') {
      count = options.wys.value?.replaceAllInDoc(query, replacement, cs) ?? 0;
    } else {
      count = (await options.source.value?.replaceAll(query, replacement, cs)) ?? 0;
    }
    findInfo.value = {current: 0, total: 0};
    options.flash(count ? `已替换 ${count} 处` : '没有可替换的匹配项', 2500);
  }

  /** 从查找栏跳到正文后，连续按 Enter 仍应「下一个」而不是在正文里换行 */
  function onGlobalKeydown(event: KeyboardEvent) {
    if (!findOpen.value || event.key !== 'Enter' || event.isComposing) return;
    const target = event.target as HTMLElement | null;
    if (!target || target.closest('.md-find')) return;
    if (!target.closest('.wb-host, .md-area')) return;
    event.preventDefault();
    event.stopPropagation();
    doFind(event.shiftKey);
  }

  onMounted(() => window.addEventListener('keydown', onGlobalKeydown, true));
  onBeforeUnmount(() => window.removeEventListener('keydown', onGlobalKeydown, true));

  return {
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
  };
}
