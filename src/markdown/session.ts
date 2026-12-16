/**
 * Markdown 文档会话（文档中心架构的「文档层」）。
 *
 * 负责一篇 Markdown 文档的全部状态与文件生命周期，页面层只关心渲染和交互：
 * 内容 / 已保存基线 / dirty / 保存状态 / 自动保存 / 外部修改检测 / 最近文档 /
 * 打开、保存、另存为、新建，以及系统传入的打开路径。
 *
 * 与编辑器内核解耦：保存前通过 `flush` 回调让当前编辑器把未回写的内容落下来；
 * 文档加载或重置后通过 `onDocumentOpened` / `onDocumentReset` 通知上层刷新派生状态。
 */
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {ask, open as openDialog, save as saveDialog} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {pendingOpenPath} from '../services/mdOpen';
import {mdPrefs} from '../services/mdThemes';
import {countStats} from '../services/markdown';
import type {FileStamp, MarkdownDoc, RecentDoc, SaveState, SavedMarkdown} from './types';

const EXTERNAL_POLL_MS = 2600;
const RECENT_KEY = 'tidydesk-md-recent';
const RECENT_LIMIT = 10;

export interface MarkdownSessionOptions {
  /** 保存 / 自动保存前，把当前编辑器里还没回写到 content 的输入落下来 */
  flush: () => void;
  /** 文档加载完成（打开、重新加载） */
  onDocumentOpened?: (doc: MarkdownDoc) => void;
  /** 文档被重置为空白草稿 */
  onDocumentReset?: () => void;
}

function readRecent(): RecentDoc[] {
  try {
    const raw = JSON.parse(localStorage.getItem(RECENT_KEY) || '[]');
    if (!Array.isArray(raw)) return [];
    return raw
      .filter((item): item is RecentDoc => Boolean(item) && typeof item.path === 'string' && typeof item.name === 'string')
      .slice(0, RECENT_LIMIT);
  } catch {
    return [];
  }
}

function writeRecent(list: RecentDoc[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch { /* 隐私模式忽略 */ }
}

export function useMarkdownSession(options: MarkdownSessionOptions) {
  /* ---------------- 文档状态 ---------------- */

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
    noticeTimer = setTimeout(() => {
      notice.value = '';
    }, ms);
  }

  const dirty = computed(() => content.value !== savedContent.value);
  const isTauri = computed(() => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window);
  const stats = computed(() => countStats(content.value));
  const docBytes = computed(() => new TextEncoder().encode(content.value).length);

  /* ---------------- 保存状态 ---------------- */

  const autoSaveLabel = ref('');
  const saveError = ref('');
  /** 正在进行的保存类型：'' | 'manual' | 'auto' */
  const savingKind = ref<'' | 'manual' | 'auto'>('');
  const externalChange = ref<{modified: string} | null>(null);
  let fileStamp: FileStamp | null = null;
  let autoSaveTimer: ReturnType<typeof setTimeout> | undefined;
  let stampTimer: number | undefined;
  let saveInFlight = false;
  let stampChecking = false;

  const saveState = computed<SaveState>(() => {
    if (busy.value || savingKind.value) return 'saving';
    if (saveError.value) return 'failed';
    if (dirty.value) return filePath.value ? 'pending' : 'draft';
    return filePath.value ? 'saved' : 'draft';
  });

  const saveLabel = computed(() => (dirty.value ? '保存*' : '保存'));

  const saveHint = computed(() => {
    if (saveState.value === 'saving') return savingKind.value === 'auto' ? '自动保存中…' : '保存中…';
    if (saveState.value === 'failed') return saveError.value || '保存失败';
    if (dirty.value) {
      if (!filePath.value) return '草稿';
      return autoSaveOff() ? '未保存' : '未保存（即将自动保存）';
    }
    return autoSaveLabel.value || (filePath.value ? '已保存' : '草稿');
  });

  /* ---------------- 最近文档 ---------------- */

  const recentDocs = ref<RecentDoc[]>(readRecent());

  function rememberRecent(path: string, name: string) {
    if (!path) return;
    const next = [
      {path, name: name || '未命名.md', openedAt: Date.now()},
      ...recentDocs.value.filter(doc => doc.path !== path),
    ].slice(0, RECENT_LIMIT);
    recentDocs.value = next;
    writeRecent(next);
  }

  function forgetRecent(path: string) {
    const next = recentDocs.value.filter(doc => doc.path !== path);
    if (next.length !== recentDocs.value.length) {
      recentDocs.value = next;
      writeRecent(next);
    }
  }

  /* ---------------- 文件指纹 / 自动保存 ---------------- */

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
    saveError.value = '';
    autoSaveTimer = setTimeout(() => {
      autoSaveTimer = undefined;
      void autoSaveNow();
    }, delay);
  }

  async function autoSaveNow() {
    if (!isTauri.value || !filePath.value || saveInFlight || busy.value || externalChange.value) return;
    options.flush();
    if (!dirty.value) return;
    const path = filePath.value;
    const snapshot = content.value;
    saveInFlight = true;
    savingKind.value = 'auto';
    try {
      const saved = await invoke<SavedMarkdown>('save_markdown', {path, content: snapshot});
      if (filePath.value !== path) return;
      savedContent.value = snapshot;
      filePath.value = saved.path;
      fileName.value = saved.name;
      fileStamp = await fetchFileStamp(saved.path);
      saveError.value = '';
      const now = new Date();
      const hh = String(now.getHours()).padStart(2, '0');
      const mm = String(now.getMinutes()).padStart(2, '0');
      autoSaveLabel.value = `已自动保存 ${hh}:${mm}`;
    } catch (e) {
      saveError.value = '自动保存失败';
      flash('自动保存失败：' + String(e), 8000);
    } finally {
      savingKind.value = '';
      saveInFlight = false;
      if (dirty.value && filePath.value && isTauri.value && !externalChange.value && !saveError.value) {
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
      savedContent.value = doc.content;
      filePath.value = doc.path;
      fileName.value = doc.name;
      fileModified.value = doc.modified || '';
      fileStamp = await fetchFileStamp(doc.path);
      externalChange.value = null;
      autoSaveLabel.value = '';
      saveError.value = '';
      options.onDocumentOpened?.(doc);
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

  /* ---------------- 打开 / 保存 / 新建 ---------------- */

  async function confirmDiscard(): Promise<boolean> {
    const text = '当前文档有未保存的修改，继续会丢失。';
    if (!isTauri.value) return window.confirm(text);
    try {
      return await ask(text, {title: '有未保存的修改', kind: 'warning', okLabel: '放弃修改', cancelLabel: '返回编辑'});
    } catch {
      return window.confirm(text);
    }
  }

  async function loadDoc(path: string): Promise<boolean> {
    cancelAutoSave();
    try {
      const doc = await invoke<MarkdownDoc>('read_markdown', {path});
      content.value = doc.content;
      savedContent.value = doc.content;
      filePath.value = doc.path;
      fileName.value = doc.name;
      fileModified.value = doc.modified || '';
      externalChange.value = null;
      autoSaveLabel.value = '';
      saveError.value = '';
      fileStamp = await fetchFileStamp(doc.path);
      rememberRecent(doc.path, doc.name);
      options.onDocumentOpened?.(doc);
      flash(doc.modified ? `已打开 ${doc.name}（${doc.modified} 修改）` : `已打开 ${doc.name}`);
      return true;
    } catch (e) {
      forgetRecent(path);
      flash('打开失败：' + String(e), 8000);
      return false;
    }
  }

  async function openDoc() {
    if (!isTauri.value) {
      flash('浏览器模式无法读取本地文件，请在桌面端使用');
      return;
    }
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
      flash('选择文件失败：' + String(e));
    }
  }

  async function saveDoc() {
    options.flush();
    if (!filePath.value) return saveAs();
    if (!isTauri.value) {
      flash('浏览器模式无法写文件，请在桌面端使用');
      return;
    }
    cancelAutoSave();
    busy.value = true;
    saveInFlight = true;
    savingKind.value = 'manual';
    saveError.value = '';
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
      saveError.value = '保存失败';
      flash('保存失败：' + String(e), 8000);
    } finally {
      busy.value = false;
      savingKind.value = '';
      saveInFlight = false;
      if (dirty.value && !saveError.value) scheduleAutoSave();
    }
  }

  async function saveAs() {
    options.flush();
    if (!isTauri.value) {
      flash('浏览器模式无法写文件，请在桌面端使用');
      return;
    }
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
      savingKind.value = 'manual';
      saveError.value = '';
      const saved = await invoke<SavedMarkdown>('save_markdown', {path: target, content: snapshot});
      savedContent.value = snapshot;
      filePath.value = saved.path;
      fileName.value = saved.name;
      externalChange.value = null;
      autoSaveLabel.value = '';
      fileStamp = await fetchFileStamp(saved.path);
      rememberRecent(saved.path, saved.name);
      flash(`已保存到 ${saved.path}`);
      if (dirty.value) scheduleAutoSave();
    } catch (e) {
      saveError.value = '另存为失败';
      flash('另存为失败：' + String(e), 8000);
    } finally {
      savingKind.value = '';
      saveInFlight = false;
    }
  }

  async function newDoc() {
    if (dirty.value && !(await confirmDiscard())) return;
    cancelAutoSave();
    content.value = '';
    savedContent.value = '';
    filePath.value = '';
    fileName.value = '未命名.md';
    fileModified.value = '';
    externalChange.value = null;
    autoSaveLabel.value = '';
    saveError.value = '';
    fileStamp = null;
    options.onDocumentReset?.();
    flash('已新建空白文档');
  }

  async function openRecent(path: string) {
    if (!isTauri.value) return;
    if (dirty.value && !(await confirmDiscard())) return;
    await loadDoc(path);
  }

  async function openFromSystem(path: string) {
    if (!isTauri.value || !path) return;
    if (dirty.value && !(await confirmDiscard())) return;
    await loadDoc(path);
  }

  /* ---------------- 响应式联动与生命周期 ---------------- */

  watch(content, value => {
    if (!isTauri.value || !filePath.value || externalChange.value) return;
    if (value !== savedContent.value) scheduleAutoSave();
    else cancelAutoSave();
  });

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

  watch(
    pendingOpenPath,
    path => {
      if (!path) return;
      pendingOpenPath.value = null;
      void openFromSystem(path);
    },
    {immediate: true},
  );

  onMounted(() => {
    stampTimer = window.setInterval(() => void checkExternalChange(), EXTERNAL_POLL_MS);
  });

  onBeforeUnmount(() => {
    clearTimeout(noticeTimer);
    cancelAutoSave();
    if (stampTimer !== undefined) window.clearInterval(stampTimer);
    stampTimer = undefined;
  });

  return {
    // 文档
    content,
    savedContent,
    filePath,
    fileName,
    fileModified,
    dirty,
    isTauri,
    stats,
    docBytes,
    // 状态提示
    notice,
    flash,
    busy,
    saveState,
    saveLabel,
    saveHint,
    saveError,
    // 外部修改
    externalChange,
    // 最近文档
    recentDocs,
    // 文件动作
    confirmDiscard,
    loadDoc,
    openDoc,
    openRecent,
    saveDoc,
    saveAs,
    newDoc,
    reloadFromExternal,
    keepLocalOverwrite,
    // 设置页
    autoSaveOff,
    setFilePath: (path: string) => {
      filePath.value = path;
    },
  };
}
