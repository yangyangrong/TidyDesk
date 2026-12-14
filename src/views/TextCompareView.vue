<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue';
import {open, save} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {fetchTask, submitTask} from '../services/task';
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  FolderDown,
  FolderOpen,
  Info,
  LoaderCircle,
  Save,
  ShieldCheck,
  Upload,
  X,
} from 'lucide-vue-next';
import {type ComparePreview, type CompareRow, type CompareSettings, TAURI_EVENTS} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();

/* ============ 输入：双文本粘贴 / 双文件 ============ */
const mode = ref<'paste' | 'files'>('paste');
const leftText = ref('');
const rightText = ref('');
const leftFile = ref('');
const rightFile = ref('');

/* ============ 比较设置 ============ */
const settings = ref<CompareSettings>({ignoreCase: false, whitespace: 'none', context: 3, wordDiff: true});
const outputDir = ref('');

/* ============ 结果与运行态 ============ */
const preview = ref<ComparePreview | null>(null);
const previewing = ref(false);
const previewError = ref('');
const busy = ref(false);
const notice = ref('');
const copied = ref(false);
const resultPaths = ref<string[]>([]);

/* ============ 视图交互：折叠、空白、差异跳转、整块收起 ============ */
const showAll = ref(false);
const expandedGaps = ref<number[]>([]);
const showWhitespace = ref(false);
const previewOpen = ref(true);
const currentHunk = ref(0);

let currentTaskId = '';
let unlistenResult: (() => void) | undefined;
let previewTimer: ReturnType<typeof setTimeout> | undefined;

const pasteReady = computed(() => leftText.value.length > 0 || rightText.value.length > 0);
const hasPair = computed(() => !!leftFile.value && !!rightFile.value);
const totalHunks = computed(() => preview.value?.hunks ?? 0);
const canSave = computed(() => mode.value === 'paste' && !!preview.value && !busy.value);
const canGenerate = computed(() => mode.value === 'files' && hasPair.value && !busy.value);

/** 差异块首行所在的行下标，用来做「上一个/下一个差异」的滚动锚点。 */
const hunkAnchor = computed(() => {
  const map: Record<number, number> = {};
  (preview.value?.rows ?? []).forEach((row, index) => {
    if (row.hunk > 0 && map[row.hunk] === undefined) map[row.hunk] = index;
  });
  return map;
});

interface DisplayItem {
  key: string;
  isGap: boolean;
  row: CompareRow;
  index: number;
  count: number;
  expandable: boolean;
}

const GAP_SHELL: CompareRow = {kind: 'gap', leftNo: null, rightNo: null, left: '', right: '', leftSpans: [], rightSpans: [], gap: 0, hunk: 0};

/** 前端折叠：差异行 + 上下文行可见，长串相同行压成一行；点了可单独展开。 */
const displayItems = computed<DisplayItem[]>(() => {
  const rows = preview.value?.rows ?? [];
  if (!rows.length) return [];
  const asRow = (row: CompareRow, index: number): DisplayItem => ({key: `r${index}`, isGap: false, row, index, count: 0, expandable: false});
  // 完全一致就照原样铺开，比只留一行「相同 N 行」更有用
  if (showAll.value || preview.value?.identical) return rows.map(asRow);

  const context = settings.value.context;
  const keep = new Array<boolean>(rows.length).fill(false);
  rows.forEach((row, index) => {
    if (row.kind === 'equal' || row.kind === 'gap') return;
    const from = Math.max(0, index - context);
    const to = Math.min(rows.length - 1, index + context);
    for (let k = from; k <= to; k++) keep[k] = true;
  });

  const items: DisplayItem[] = [];
  let index = 0;
  while (index < rows.length) {
    const row = rows[index];
    if (row.kind === 'gap') {
      // 后端因行数超限折叠的段落，不再重复展开
      items.push({key: `g${index}`, isGap: true, row: GAP_SHELL, index, count: row.gap, expandable: false});
      index += 1;
      continue;
    }
    if (keep[index]) {
      items.push(asRow(row, index));
      index += 1;
      continue;
    }
    let end = index;
    while (end < rows.length && !keep[end] && rows[end].kind !== 'gap') end += 1;
    if (expandedGaps.value.includes(index)) {
      for (let k = index; k < end; k++) items.push(asRow(rows[k], k));
    } else {
      items.push({key: `g${index}`, isGap: true, row: GAP_SHELL, index, count: end - index, expandable: true});
    }
    index = end;
  }
  return items;
});

function expandGap(item: DisplayItem) {
  if (!item.expandable) return;
  if (!expandedGaps.value.includes(item.index)) expandedGaps.value.push(item.index);
}

function resetView() {
  showAll.value = false;
  expandedGaps.value = [];
  currentHunk.value = (preview.value?.hunks ?? 0) > 0 ? 1 : 0;
}

/* ============ 预览：只读，绝不写文件 ============ */
function schedulePreview() {
  clearTimeout(previewTimer);
  previewError.value = '';
  previewTimer = setTimeout(() => void refreshPreview(), 220);
}

async function refreshPreview() {
  if (!('__TAURI_INTERNALS__' in window)) {
    preview.value = null;
    previewError.value = '预览需要桌面端运行（开发浏览器模式无法读取本地文件）';
    return;
  }
  if (mode.value === 'paste') {
    if (!pasteReady.value) {
      preview.value = null;
      return;
    }
    previewing.value = true;
    try {
      preview.value = await invoke<ComparePreview>('compare_texts', {
        left: leftText.value,
        right: rightText.value,
        leftName: '左侧文本',
        rightName: '右侧文本',
        options: settings.value,
      });
    } catch (e) {
      preview.value = null;
      previewError.value = '比较失败：' + String(e);
    } finally {
      previewing.value = false;
    }
    return;
  }
  if (!hasPair.value) {
    preview.value = null;
    return;
  }
  previewing.value = true;
  try {
    preview.value = await invoke<ComparePreview>('compare_files', {
      leftPath: leftFile.value,
      rightPath: rightFile.value,
      options: settings.value,
    });
  } catch (e) {
    preview.value = null;
    previewError.value = '比较失败：' + String(e);
  } finally {
    previewing.value = false;
  }
}

watch([mode, leftText, rightText, leftFile, rightFile, settings], schedulePreview, {deep: true});
watch(preview, resetView);

/* ============ 文件与目录 ============ */
async function pickFile(side: 'left' | 'right') {
  try {
    const picked = await open({
      title: side === 'left' ? '选择左侧文件' : '选择右侧文件',
      multiple: false,
      filters: [{name: '文本文件', extensions: ['txt', 'md', 'log', 'json', 'csv', 'html', 'xml', 'yml', 'yaml', 'ini', 'conf', 'js', 'ts', 'css', 'java', 'py', 'rs', 'sql']}, {name: '所有文件', extensions: ['*']}],
    });
    if (!picked || Array.isArray(picked)) return;
    if (side === 'left') leftFile.value = picked;
    else rightFile.value = picked;
    mode.value = 'files';
    resultPaths.value = [];
    notice.value = '';
  } catch (e) {
    notice.value = '选择文件失败：' + String(e);
  }
}

function swapSides() {
  if (mode.value === 'paste') {
    const text = leftText.value;
    leftText.value = rightText.value;
    rightText.value = text;
    return;
  }
  const file = leftFile.value;
  leftFile.value = rightFile.value;
  rightFile.value = file;
}

async function chooseOutputDir() {
  try {
    const picked = await open({title: '选择报告输出文件夹', directory: true});
    if (picked) outputDir.value = picked as string;
  } catch (e) {
    notice.value = '选择文件夹失败：' + String(e);
  }
}

function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/* ============ 保存报告：单文件导出例外（不进任务中心） ============ */
async function saveReport() {
  if (!canSave.value) return;
  busy.value = true;
  notice.value = '';
  try {
    const target = await save({
      title: '保存比较报告',
      defaultPath: '比较报告.html',
      filters: [{name: 'HTML 对照报告', extensions: ['html']}, {name: 'Unified diff 文本', extensions: ['diff', 'txt']}],
    });
    if (!target) {
      busy.value = false;
      return;
    }
    const written = await invoke<string>('export_compare_report', {
      path: target,
      left: leftText.value,
      right: rightText.value,
      leftName: '左侧文本',
      rightName: '右侧文本',
      options: settings.value,
    });
    resultPaths.value = [written];
    notice.value = `已保存报告：${written}`;
  } catch (e) {
    notice.value = '保存失败：' + String(e);
  } finally {
    busy.value = false;
  }
}

/* ============ 生成报告：文件模式走统一任务中心 ============ */
async function generate() {
  if (!canGenerate.value) return;
  const dir = outputDir.value.trim() || dirOf(leftFile.value);
  busy.value = true;
  resultPaths.value = [];
  notice.value = '';
  store.running = true;
  currentTaskId = `text-compare-${Date.now()}`;
  unlistenResult?.();

  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async event => {
    if (event.payload?.taskId !== currentTaskId || !event.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    resultPaths.value = (event.payload?.outputs ?? []) as string[];
    notice.value = `比较完成：生成 ${resultPaths.value.length} 份报告（失败 ${task?.failed ?? 0} 个）。`;
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });

  try {
    await submitTask({
      toolId: 'text-compare',
      inputs: [leftFile.value, rightFile.value],
      outputDir: dir,
      taskId: currentTaskId,
      options: {...settings.value},
    });
  } catch (e) {
    notice.value = '提交失败：' + String(e);
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }
}

/* ============ 渲染辅助 ============ */
function sideText(row: CompareRow, side: 'left' | 'right'): string {
  if (side === 'left') return row.left;
  return row.right || (row.kind === 'equal' ? row.left : '');
}

/** 显示空白字符用等长替换，行内高亮区间才不会错位。 */
function visible(text: string): string {
  if (!showWhitespace.value) return text;
  return text.replace(/ /g, '·').replace(/\t/g, '⇥').replace(/\u00a0/g, '⍽');
}

function segments(row: CompareRow, side: 'left' | 'right') {
  const text = sideText(row, side);
  const spans = (side === 'left' ? row.leftSpans : row.rightSpans) ?? [];
  if (!spans.length) return [{text: visible(text), mark: false}];
  const out: {text: string; mark: boolean}[] = [];
  let cursor = 0;
  for (const [start, end] of spans) {
    if (start > cursor) out.push({text: visible(text.slice(cursor, start)), mark: false});
    out.push({text: visible(text.slice(start, end)), mark: true});
    cursor = Math.max(cursor, end);
  }
  if (cursor < text.length) out.push({text: visible(text.slice(cursor)), mark: false});
  return out;
}

function rowClass(row: CompareRow) {
  return {
    'is-del': row.kind === 'del',
    'is-add': row.kind === 'add',
    'is-mod': row.kind === 'mod',
    'is-current': row.hunk > 0 && row.hunk === currentHunk.value,
  };
}

function jumpTo(hunk: number) {
  currentHunk.value = hunk;
  nextTick(() => {
    document.getElementById(`cmp-hunk-${hunk}`)?.scrollIntoView({block: 'center', behavior: 'smooth'});
  });
}

function stepHunk(delta: number) {
  const total = totalHunks.value;
  if (!total) return;
  const next = ((currentHunk.value - 1 + delta + total) % total) + 1;
  jumpTo(next);
}

/* ============ 其他动作 ============ */
function diffText(): string {
  const p = preview.value;
  if (!p) return '';
  let out = `--- ${p.leftName}\n+++ ${p.rightName}\n`;
  for (const row of p.rows) {
    if (row.kind === 'gap') continue;
    if (row.kind === 'equal') out += ` ${sideText(row, 'left')}\n`;
    else if (row.kind === 'del') out += `-${row.left}\n`;
    else if (row.kind === 'add') out += `+${row.right}\n`;
    else out += `-${row.left}\n+${row.right}\n`;
  }
  return out;
}

async function copyDiff() {
  const text = diffText();
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    copied.value = true;
    setTimeout(() => { copied.value = false; }, 1600);
  } catch (e) {
    notice.value = '复制失败：' + String(e);
  }
}

function openPath(path: string) {
  invoke('open_path', {path}).catch(e => { notice.value = '打开失败：' + String(e); });
}

function clearAll() {
  leftText.value = '';
  rightText.value = '';
  leftFile.value = '';
  rightFile.value = '';
  preview.value = null;
  resultPaths.value = [];
  notice.value = '';
  previewError.value = '';
  showAll.value = false;
  expandedGaps.value = [];
}

function lineCount(text: string): number {
  return text ? text.split('\n').length : 0;
}

function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

onBeforeUnmount(() => {
  unlistenResult?.();
  clearTimeout(previewTimer);
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文本工具</span>
          <ChevronRight :size="14"/>
          <b>文本比较</b></div>
        <h1>文本比较</h1>
        <p>左右对照两份文本，逐行标出新增、删除与修改，行内再精确到变化的字词。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="cmp-grid">
      <!-- 左侧：输入与设置 -->
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">输入与设置</span>
            <h2>两份文本</h2>
            <p>粘贴对比，或左右各选一个文件</p></div>
        </div>

        <div class="mode-tabs">
          <button :class="{active: mode === 'paste'}" @click="mode = 'paste'">粘贴对比</button>
          <button :class="{active: mode === 'files'}" @click="mode = 'files'">文件对比</button>
        </div>

        <!-- 粘贴：定位为原文，实时只读对照 -->
        <template v-if="mode === 'paste'">
          <label class="cmp-field">
            <span>左侧<em>{{ lineCount(leftText) }} 行</em></span>
            <textarea v-model="leftText" class="cmp-area" spellcheck="false" placeholder="粘贴原文，例如修改前的版本"/>
          </label>
          <label class="cmp-field">
            <span>右侧<em>{{ lineCount(rightText) }} 行</em></span>
            <textarea v-model="rightText" class="cmp-area" spellcheck="false" placeholder="粘贴对照文本，例如修改后的版本"/>
          </label>
          <button class="swap-link" @click="swapSides">
            <ArrowLeftRight :size="13"/>
            交换左右
          </button>
          <div class="paste-hint">
            <Info :size="14"/>
            内容只在本机比较；粘贴模式只做对照预览，要生成报告用下方的「保存报告」。
          </div>
        </template>

        <!-- 文件：两个槽位，报告走任务中心 -->
        <template v-else>
          <div class="pair-slots">
            <div class="pair-slot" :class="{filled: leftFile}" @click="pickFile('left')">
              <span class="slot-tag">左侧</span>
              <span class="slot-name" :title="leftFile">{{ leftFile ? baseName(leftFile) : '点击选择文件' }}</span>
              <button v-if="leftFile" title="移除" @click.stop="leftFile = ''">
                <X :size="13"/>
              </button>
              <Upload v-else :size="15"/>
            </div>
            <div class="pair-slot" :class="{filled: rightFile}" @click="pickFile('right')">
              <span class="slot-tag">右侧</span>
              <span class="slot-name" :title="rightFile">{{ rightFile ? baseName(rightFile) : '点击选择文件' }}</span>
              <button v-if="rightFile" title="移除" @click.stop="rightFile = ''">
                <X :size="13"/>
              </button>
              <Upload v-else :size="15"/>
            </div>
          </div>
          <button class="swap-link" @click="swapSides">
            <ArrowLeftRight :size="13"/>
            交换左右
          </button>
        </template>

        <div class="option-block">
          <div class="option-title">空白与大小写</div>
          <div class="opt-group three">
            <button :class="{chosen: settings.whitespace === 'none'}" @click="settings.whitespace = 'none'">不忽略空白</button>
            <button :class="{chosen: settings.whitespace === 'trailing'}" @click="settings.whitespace = 'trailing'">行尾空白</button>
            <button :class="{chosen: settings.whitespace === 'all'}" @click="settings.whitespace = 'all'">全部空白</button>
          </div>
          <label class="check-row cmp-check">
            <input type="checkbox" v-model="settings.ignoreCase">
            忽略大小写
          </label>
          <label class="check-row cmp-check">
            <input type="checkbox" v-model="settings.wordDiff">
            行内高亮变化的字词
          </label>
        </div>

        <div class="option-block">
          <div class="option-title">相同行的上下文</div>
          <div class="opt-group three">
            <button v-for="n in [1, 3, 5]" :key="n" :class="{chosen: settings.context === n}" @click="settings.context = n">
              {{ n }} 行
            </button>
          </div>
        </div>

        <div class="input-wrap" v-if="mode === 'files'">
          <label>报告输出文件夹（留空则用左侧文件所在目录）</label>
          <div class="dir-input-row">
            <input :value="outputDir" placeholder="默认：左侧文件所在目录" readonly>
            <button class="dir-pick" @click="chooseOutputDir">
              <FolderOpen :size="15"/>
            </button>
          </div>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>只读取源文件，不做修改</b><small>报告另存为新文件，自动避开同名</small></span>
        </div>
      </section>

      <!-- 右侧：对照结果 -->
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">实时对照结果</span>
            <h2>差异预览</h2>
            <p>按当前设置实时计算，改动即时反映</p></div>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin" :size="16"/> 正在处理…</span></div>
          <small>正在生成或保存报告，请稍候</small>
        </div>

        <template v-else-if="preview">
          <div class="cmp-stats">
            <div><b>{{ preview.hunks }}</b><span>差异块</span></div>
            <div class="del"><b>{{ preview.removed }}</b><span>删除行</span></div>
            <div class="add"><b>{{ preview.added }}</b><span>新增行</span></div>
            <div class="mod"><b>{{ preview.modified }}</b><span>修改行</span></div>
            <div><b>{{ preview.equal }}</b><span>相同行</span></div>
          </div>

          <div v-if="preview.identical" class="cmp-valid">
            <CheckCircle2 :size="15"/>
            <span><b>两份文本一致</b> · 左 {{ preview.totalLeft }} 行 / 右 {{ preview.totalRight }} 行 · {{ fmtBytes(preview.leftBytes) }}</span>
          </div>

          <div class="cmp-toolbar">
            <div class="hunk-nav">
              <button title="上一个差异" :disabled="!totalHunks" @click="stepHunk(-1)">
                <ChevronLeft :size="14"/>
              </button>
              <span>{{ totalHunks ? `${currentHunk} / ${totalHunks}` : '无差异' }}</span>
              <button title="下一个差异" :disabled="!totalHunks" @click="stepHunk(1)">
                <ChevronRight :size="14"/>
              </button>
            </div>
            <div class="seg-tools">
              <button class="seg-chip" :class="{chosen: showWhitespace}" title="把空格和制表符显示成可见符号"
                      @click="showWhitespace = !showWhitespace">
                空白字符
              </button>
              <button class="seg-link" @click="showAll = !showAll">{{ showAll ? '折叠相同行' : '展开全部' }}</button>
              <button class="seg-link" @click="previewOpen = !previewOpen">{{ previewOpen ? '收起' : '展开' }}</button>
            </div>
          </div>

          <template v-if="previewOpen">
            <div class="cmp-panel">
              <div class="cmp-head">
                <span class="cmp-hd-no">#</span>
                <span class="cmp-hd-name" :title="preview.leftName">{{ preview.leftName }}</span>
                <span class="cmp-hd-no">#</span>
                <span class="cmp-hd-name" :title="preview.rightName">{{ preview.rightName }}</span>
              </div>
              <div class="cmp-body">
                <template v-for="item in displayItems" :key="item.key">
                  <div v-if="item.isGap" class="cmp-gap" :class="{clickable: item.expandable}" @click="expandGap(item)">
                    <span>⋯ 相同 {{ item.count }} 行</span>
                    <em v-if="item.expandable">点击展开</em>
                  </div>
                  <div v-else class="cmp-row" :class="rowClass(item.row)"
                       :id="hunkAnchor[item.row.hunk] === item.index ? `cmp-hunk-${item.row.hunk}` : undefined">
                    <span class="cmp-no">{{ item.row.leftNo ?? '' }}</span>
                    <div class="cmp-cell">
                      <span v-for="(seg, i) in segments(item.row, 'left')" :key="i" :class="{marked: seg.mark}">{{ seg.text }}</span>
                    </div>
                    <span class="cmp-no">{{ item.row.rightNo ?? '' }}</span>
                    <div class="cmp-cell">
                      <span v-for="(seg, i) in segments(item.row, 'right')" :key="i" :class="{marked: seg.mark}">{{ seg.text }}</span>
                    </div>
                  </div>
                </template>
              </div>
            </div>

            <div v-if="preview.truncated" class="warn-line subtle">
              <Info :size="14"/>
              内容超过 {{ preview.maxRows }} 行，预览只保留差异区与上下文；保存/生成报告仍是完整内容。
            </div>
          </template>
          <div v-else class="cmp-collapsed">
            差异预览已收起，统计与保存/生成仍按完整内容计算。
          </div>

          <div v-if="resultPaths.length" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>已生成报告</b><small :title="resultPaths[0]">{{ resultPaths[0] }}</small></div>
            <button title="打开报告" @click="openPath(resultPaths[0])">
              <ExternalLink :size="14"/>
              打开
            </button>
          </div>

          <div class="preview-actions">
            <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，不上传</span>
            <div class="cmp-actions">
              <button class="ghost-button" :disabled="preview.identical" @click="copyDiff">
                <Copy :size="15"/>
                {{ copied ? '已复制' : '复制差异' }}
              </button>
              <button v-if="mode === 'paste'" class="run-button" :disabled="!canSave" @click="saveReport">
                <Save :size="16"/>
                保存报告
              </button>
              <button v-else class="run-button" :disabled="!canGenerate" @click="generate">
                <FolderDown :size="16"/>
                生成报告到文件夹
              </button>
            </div>
          </div>

          <div v-if="mode === 'files' && !hasPair" class="warn-line">
            <AlertTriangle :size="15"/>
            文件模式需要左右各选一个文件才能比较。
          </div>
          <button class="clear-link" @click="clearAll">清空</button>
        </template>

        <div v-else class="preview-empty">
          <div class="cmp-art">
            <span class="cmp-sheet"><i></i><i></i><i></i></span>
            <ArrowLeftRight :size="16"/>
            <span class="cmp-sheet alt"><i></i><i></i><i></i></span>
          </div>
          <b>{{ previewing ? '正在比较…' : '输入两份文本后查看差异' }}</b>
          <span>{{ mode === 'files' ? '左右各选一个文件即可对照' : '粘贴两段文本即可逐行对照' }}</span>
        </div>

        <div v-if="previewError && !busy" class="inline-notice">{{ previewError }}</div>
        <div v-if="notice && !busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：比较只读取文件内容，绝不修改或删除原始文件。<span>所有内容在本机处理</span></div>
  </div>
</template>

<style scoped>
.cmp-grid {
  display: grid;
  grid-template-columns: 360px minmax(460px, 1fr);
  gap: 17px;
  align-items: start
}

.mode-tabs {
  display: flex;
  gap: 4px;
  padding: 3px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--soft);
  margin: 4px 0 12px
}

.mode-tabs button {
  flex: 1;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  padding: 7px;
  border-radius: 6px;
  cursor: pointer
}

.mode-tabs button.active {
  background: var(--surface);
  color: #4179d1;
  font-weight: 700;
  box-shadow: 0 1px 4px rgba(20, 40, 80, .08)
}

.cmp-field {
  display: block;
  margin-bottom: 8px
}

.cmp-field > span {
  display: flex;
  justify-content: space-between;
  font-size: 10px;
  font-weight: 600;
  color: var(--ink);
  margin-bottom: 4px
}

.cmp-field em {
  font-style: normal;
  font-weight: 400;
  color: var(--muted)
}

.cmp-area {
  width: 100%;
  height: 108px;
  resize: vertical;
  padding: 9px 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font: 11px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace;
  tab-size: 2
}

.cmp-area:focus {
  outline: 0;
  border-color: #8fb4f1;
  box-shadow: 0 0 0 3px #3478f614
}

.swap-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 10px;
  cursor: pointer;
  padding: 2px 0;
  text-decoration: underline
}

.swap-link:hover {
  color: #4179d1
}

.pair-slots {
  display: grid;
  gap: 7px
}

.pair-slot {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 10px;
  border: 1px dashed var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--muted);
  font-size: 11px;
  cursor: pointer;
  text-align: left
}

.pair-slot:hover {
  border-color: #b9d0f6;
  color: #4179d1
}

.pair-slot.filled {
  border-style: solid;
  color: var(--ink)
}

.slot-tag {
  flex: 0 0 auto;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--soft);
  color: var(--muted);
  font-size: 9px
}

.slot-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.pair-slot button {
  border: 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px;
  border-radius: 4px;
  flex: 0 0 auto
}

.pair-slot button:hover {
  color: #e05a5a
}

.paste-hint {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 8px;
  font-size: 10px;
  color: #b9762f;
  background: rgba(224, 160, 90, .1);
  padding: 8px 10px;
  border-radius: 7px
}

.paste-hint svg {
  flex: 0 0 auto
}

.option-block {
  margin: 14px 0;
  padding-top: 12px;
  border-top: 1px solid var(--line)
}

.option-title {
  font-size: 11px;
  font-weight: 700;
  color: var(--ink);
  margin-bottom: 8px
}

.opt-group {
  display: grid;
  gap: 5px
}

.opt-group.three {
  grid-template-columns: repeat(3, 1fr)
}

.opt-group button {
  height: 30px;
  border: 1px solid var(--line);
  background: var(--soft);
  color: var(--muted);
  border-radius: 7px;
  font-size: 10px;
  cursor: pointer
}

.opt-group button:hover {
  border-color: #b9d0f6;
  color: #5285d4
}

.opt-group button.chosen {
  border-color: #8cb2f5;
  background: #edf4ff;
  color: #3977d8;
  font-weight: 600;
  box-shadow: 0 0 0 2px #3478f60c
}

html[data-theme=dark] .opt-group button.chosen {
  background: #1e3550;
  border-color: #3f6fae;
  color: #9cc4ff
}

.option-block .cmp-check {
  display: inline-flex;
  margin: 10px 14px 0 0;
  white-space: nowrap
}

.dir-input-row {
  display: flex;
  gap: 6px
}

.dir-input-row input {
  flex: 1;
  min-width: 0
}

.dir-pick {
  flex: 0 0 auto;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--surface);
  color: var(--muted);
  cursor: pointer;
  padding: 0 10px
}

.dir-pick:hover {
  color: #4179d1;
  border-color: #4179d1
}

/* ---------- 统计与工具条 ---------- */

.cmp-stats {
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  gap: 7px;
  margin: 12px 0 10px
}

.cmp-stats > div {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 9px 4px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--soft)
}

.cmp-stats b {
  font-size: 14px;
  color: #4179d1
}

.cmp-stats span {
  font-size: 9px;
  color: var(--muted)
}

.cmp-stats .del b {
  color: #c0563a
}

.cmp-stats .add b {
  color: #2f855a
}

.cmp-stats .mod b {
  color: #b7791f
}

.cmp-valid {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 8px 10px;
  border-radius: 8px;
  font-size: 10px;
  background: rgba(70, 170, 110, .12);
  color: #2f855a
}

html[data-theme=dark] .cmp-valid {
  background: rgba(70, 170, 110, .16);
  color: #7fd3a3
}

.cmp-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin: 12px 0 7px
}

.hunk-nav {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 4px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--soft)
}

.hunk-nav span {
  min-width: 46px;
  text-align: center;
  font-size: 10px;
  color: var(--ink)
}

.hunk-nav button {
  border: 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px;
  border-radius: 4px;
  display: inline-flex
}

.hunk-nav button:hover:not(:disabled) {
  color: #4179d1;
  background: var(--surface)
}

.hunk-nav button:disabled {
  opacity: .35;
  cursor: not-allowed
}

.seg-tools {
  display: flex;
  align-items: center;
  gap: 8px
}

.seg-chip {
  border: 1px solid var(--line);
  background: var(--soft);
  color: var(--muted);
  font-size: 9px;
  padding: 2px 8px;
  border-radius: 5px;
  cursor: pointer
}

.seg-chip.chosen {
  background: #edf4ff;
  border-color: #8cb2f5;
  color: #3977d8;
  font-weight: 700
}

html[data-theme=dark] .seg-chip.chosen {
  background: #1e3550;
  border-color: #3f6fae;
  color: #9cc4ff
}

.seg-link {
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 9px;
  cursor: pointer;
  padding: 0;
  text-decoration: underline
}

.seg-link:hover {
  color: #4179d1
}

/* ---------- 对照表 ---------- */

.cmp-panel {
  border: 1px solid var(--line);
  border-radius: 9px;
  overflow: hidden;
  background: var(--surface)
}

.cmp-head,
.cmp-row {
  display: grid;
  grid-template-columns: 40px minmax(0, 1fr) 40px minmax(0, 1fr)
}

.cmp-head {
  position: sticky;
  top: 0;
  z-index: 2;
  background: var(--soft);
  border-bottom: 1px solid var(--line);
  font-size: 9px;
  color: var(--muted)
}

.cmp-head > span {
  padding: 5px 7px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.cmp-hd-name {
  font-weight: 700;
  color: var(--ink)
}

.cmp-hd-no {
  text-align: right
}

.cmp-body {
  max-height: 420px;
  overflow: auto
}

.cmp-row {
  min-height: 18px;
  border-bottom: 1px solid color-mix(in srgb, var(--line) 55%, transparent)
}

.cmp-row:last-child {
  border-bottom: 0
}

.cmp-no {
  padding: 1px 6px;
  text-align: right;
  font: 10px/1.65 ui-monospace, SFMono-Regular, Menlo, monospace;
  color: var(--muted);
  background: var(--soft);
  user-select: none;
  border-right: 1px solid var(--line)
}

.cmp-cell {
  padding: 1px 7px;
  font: 10px/1.65 ui-monospace, SFMono-Regular, Menlo, monospace;
  color: var(--ink);
  white-space: pre-wrap;
  word-break: break-word;
  min-height: 18px
}

.cmp-row.is-del .cmp-cell:first-of-type,
.cmp-row.is-del .cmp-no:first-child {
  background: rgba(224, 120, 90, .1)
}

.cmp-row.is-add .cmp-cell:last-child,
.cmp-row.is-add .cmp-no:nth-child(3) {
  background: rgba(70, 170, 110, .12)
}

.cmp-row.is-mod .cmp-cell {
  background: rgba(224, 160, 90, .08)
}

.cmp-row.is-current {
  box-shadow: inset 3px 0 0 #3478f6
}

.cmp-cell .marked {
  background: #ffd9a8;
  color: #7a4a12;
  border-radius: 2px
}

html[data-theme=dark] .cmp-row.is-del .cmp-cell:first-of-type,
html[data-theme=dark] .cmp-row.is-del .cmp-no:first-child {
  background: rgba(200, 80, 70, .2)
}

html[data-theme=dark] .cmp-row.is-add .cmp-cell:last-child,
html[data-theme=dark] .cmp-row.is-add .cmp-no:nth-child(3) {
  background: rgba(60, 160, 100, .18)
}

html[data-theme=dark] .cmp-row.is-mod .cmp-cell {
  background: rgba(200, 160, 60, .12)
}

html[data-theme=dark] .cmp-cell .marked {
  background: #6d5220;
  color: #ffe0b0
}

.cmp-gap {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 3px;
  background: var(--soft);
  border-bottom: 1px solid var(--line);
  font-size: 9px;
  color: var(--muted)
}

.cmp-gap.clickable {
  cursor: pointer
}

.cmp-gap.clickable:hover {
  color: #4179d1
}

.cmp-gap em {
  font-style: normal;
  text-decoration: underline
}

.cmp-collapsed {
  padding: 12px;
  border: 1px dashed var(--line);
  border-radius: 8px;
  font-size: 10px;
  color: var(--muted);
  text-align: center
}

.warn-line {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 10px;
  padding: 8px 10px;
  border-radius: 8px;
  font-size: 10px;
  background: rgba(224, 160, 90, .1);
  color: #b9762f
}

.warn-line.subtle {
  background: var(--soft);
  color: var(--muted)
}

.cmp-actions {
  display: flex;
  gap: 7px
}

.ghost-button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 12px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font-size: 10px;
  cursor: pointer
}

.ghost-button:hover:not(:disabled) {
  border-color: #b9d0f6;
  color: #4179d1
}

.ghost-button:disabled {
  opacity: .5;
  cursor: not-allowed
}

.clear-link {
  display: block;
  margin: 12px auto 0;
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 10px;
  cursor: pointer;
  text-decoration: underline
}

.clear-link:hover {
  color: #e05a5a
}

.cmp-art {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 13px 15px;
  border-radius: 22px;
  background: linear-gradient(145deg, #f1f6ff, #e5efff);
  margin-bottom: 12px;
  color: #5488df
}

.cmp-sheet {
  display: block;
  width: 30px;
  height: 42px;
  padding: 8px 6px;
  border: 1px solid #dce7f6;
  border-radius: 5px;
  background: #fff;
  box-shadow: 0 4px 8px #476a9b14
}

.cmp-sheet i {
  display: block;
  height: 3px;
  margin-bottom: 4px;
  border-radius: 3px;
  background: #e2eaf5
}

.cmp-sheet i:nth-child(2) {
  width: 70%
}

.cmp-sheet.alt i {
  background: #d8ecdf
}

html[data-theme=dark] .cmp-art {
  background: linear-gradient(145deg, #1f2d44, #243550);
  color: #7fa9e8
}

html[data-theme=dark] .cmp-sheet {
  background: #2b3a52;
  border-color: #3a4a66;
  box-shadow: none
}

html[data-theme=dark] .cmp-sheet i {
  background: #3d4f6b
}

html[data-theme=dark] .cmp-sheet.alt i {
  background: #3c5c47
}

@media (max-width: 1080px) {
  .cmp-grid {
    grid-template-columns: 1fr
  }

  .cmp-stats {
    grid-template-columns: repeat(3, 1fr)
  }
}
</style>
