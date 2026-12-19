<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {fetchTask, submitTask} from '../services/task';
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  ChevronRight,
  Columns3,
  ExternalLink,
  FilePlus2,
  FileSpreadsheet,
  FolderOpen,
  GripVertical,
  Info,
  LoaderCircle,
  ShieldCheck,
  Sheet,
  X,
} from 'lucide-vue-next';
import {type ExcelProbe, TAURI_EVENTS} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();
let unlistenResult: (() => void) | undefined;
let currentTaskId = '';
onBeforeUnmount(() => {
  unlistenResult?.();
});

type MergeMode = 'append' | 'sheets';
const files = ref<ExcelProbe[]>([]);
const mode = ref<MergeMode>('append');
const selectedSheet = ref('');
const hasHeader = ref(true);
const outputName = ref('合并工作簿.xlsx');
const outputDir = ref('');
const busy = ref(false);
const notice = ref('');
const result = ref<{ outputPath: string; outputDir: string; rows: number; cols: number; mode: string } | null>(null);
const dragIndex = ref<number | null>(null);

const validFiles = computed(() => files.value.filter(f => !f.error && f.sheets.length));
const hasError = computed(() => files.value.some(f => !!f.error));
const canMerge = computed(() => validFiles.value.length >= 2 && !busy.value);

/** 所有文件共有的 sheet 名（用于工作表下拉）；无共同项时给各文件第一个 sheet 的并集。 */
const sheetOptions = computed(() => {
  const lists = validFiles.value.map(f => f.sheets.map(s => s.name));
  if (!lists.length) return [] as string[];
  const common = lists.reduce((acc, names) => acc.filter(n => names.includes(n)));
  return common.length ? common : Array.from(new Set(lists.map(l => l[0]).filter(Boolean)));
});

watch(sheetOptions, opts => {
  if (!opts.includes(selectedSheet.value)) selectedSheet.value = opts[0] ?? '';
}, {immediate: true});

/** 取每个文件实际用于合并的 sheet 探测信息。 */
function sheetOf(f: ExcelProbe) {
  const wanted = selectedSheet.value;
  return f.sheets.find(s => s.name === wanted) ?? f.sheets[0];
}

function fmtSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** 联合表头（按文件顺序、首次出现即加入），用于列差异预览。 */
const unionHeaders = computed(() => {
  const set: string[] = [];
  for (const f of validFiles.value) {
    const s = sheetOf(f);
    if (!s || !hasHeader.value) continue;
    for (const h of s.headers) {
      if (h && !set.includes(h)) set.push(h);
    }
  }
  return set;
});

/** 各文件相对联合表头的列差异：缺少的列 / 多出的列。 */
const columnDiffs = computed(() => validFiles.value.map(f => {
  const s = sheetOf(f);
  const heads = (hasHeader.value ? (s?.headers ?? []) : []).filter(Boolean);
  const missing = unionHeaders.value.filter(h => !heads.includes(h));
  const extra = heads.filter(h => !unionHeaders.value.includes(h));
  return {name: f.name, missing, extra, cols: s?.cols ?? 0, rows: s?.rows ?? 0};
}));

const hasDiff = computed(() => columnDiffs.value.some(d => d.missing.length || d.extra.length));
const totalRows = computed(() => columnDiffs.value.reduce((n, d) => n + d.rows, 0));

async function addFiles() {
  try {
    const picked = await open({
      title: '选择要合并的 Excel（可多选）',
      multiple: true,
      filters: [{name: 'Excel 工作簿', extensions: ['xlsx', 'xlsm', 'xls', 'xlsb']}],
    });
    if (!picked) return;
    const list = Array.isArray(picked) ? picked : [picked];
    const newPaths = list.filter(p => !files.value.some(f => f.path === p));
    if (!newPaths.length) return;
    result.value = null;
    notice.value = '正在读取 Excel…';
    const probes = await invoke<ExcelProbe[]>('probe_excel', {paths: newPaths});
    probes.forEach(p => files.value.push(p));
    notice.value = '';
  } catch (e) {
    notice.value = '读取 Excel 失败：' + String(e);
  }
}

function removeFile(i: number) {
  files.value.splice(i, 1);
  result.value = null;
  notice.value = '';
}

function clear() {
  files.value = [];
  result.value = null;
  notice.value = '';
  outputName.value = '合并工作簿.xlsx';
}

function moveUp(i: number) {
  if (i <= 0) return;
  const a = files.value;
  [a[i - 1], a[i]] = [a[i], a[i - 1]];
  result.value = null;
}

function moveDown(i: number) {
  if (i >= files.value.length - 1) return;
  const a = files.value;
  [a[i + 1], a[i]] = [a[i], a[i + 1]];
  result.value = null;
}

function onDragStart(i: number) { dragIndex.value = i; }
function onDragOver(e: DragEvent) { e.preventDefault(); }
function onDrop(target: number) {
  const from = dragIndex.value;
  dragIndex.value = null;
  if (from === null || from === target) return;
  const a = files.value;
  const [moved] = a.splice(from, 1);
  a.splice(target, 0, moved);
  result.value = null;
}

async function chooseOutputDir() {
  try {
    const d = await open({title: '选择输出文件夹', directory: true});
    if (d) outputDir.value = d as string;
  } catch (e) {
    notice.value = '选择文件夹失败：' + String(e);
  }
}

function doMerge() {
  if (!canMerge.value) return;
  busy.value = true;
  result.value = null;
  notice.value = '';
  store.running = true;
  currentTaskId = `excel-merge-${Date.now()}`;
  unlistenResult?.();
  listen<any>(TAURI_EVENTS.TASK_RESULT, async (e) => {
    if (e.payload?.taskId !== currentTaskId || !e.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    const metrics = (e.payload?.metrics ?? {}) as {
      outputPath?: string; totalRows?: number; totalCols?: number; bytes?: number; mode?: string;
    };
    result.value = {
      outputPath: metrics.outputPath ?? '',
      outputDir: task?.outputDir ?? outputDir.value,
      rows: metrics.totalRows ?? 0,
      cols: metrics.totalCols ?? 0,
      mode: metrics.mode ?? mode.value,
    };
    notice.value = `合并完成：共 ${metrics.totalRows ?? 0} 行、${metrics.totalCols ?? 0} 列。`;
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }).then(fn => { unlistenResult = fn; });
  submitTask({
    toolId: 'excel-merge',
    inputs: files.value.map(f => f.path),
    outputDir: outputDir.value.trim(),
    taskId: currentTaskId,
    options: {
      outputName: outputName.value.trim(),
      mode: mode.value,
      sheet: selectedSheet.value,
      hasHeader: hasHeader.value,
    },
  }).catch(e => {
    notice.value = '合并失败：' + String(e);
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });
}

function openOutput(path: string) {
  invoke('open_path', {path}).catch(e => {
    notice.value = '打开失败：' + String(e);
  });
}
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>表格与数据</span>
          <ChevronRight :size="14"/>
          <b>Excel 合并</b></div>
        <h1>Excel 合并</h1>
        <p>把多个工作簿的表格数据合并到一个文件，合并前检查列结构。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="merge-grid">
      <!-- 左侧：输入与设置 -->
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">输入与设置</span>
            <h2>输入工作簿</h2>
            <p>按列表顺序合并，可拖动排序</p></div>
        </div>

        <div class="drop-zone compact" @click="addFiles">
          <div class="upload-art">
            <FilePlus2 :size="22"/>
          </div>
          <b>{{ files.length ? '继续添加 Excel' : '点击选择要合并的 Excel' }}</b>
          <span>支持 xlsx / xlsm / xls / xlsb · 可多选</span>
          <button class="select-files">
            <FolderOpen :size="16"/>
            选择 Excel
          </button>
        </div>

        <div v-if="files.length" class="xl-list">
          <div
              v-for="(f, i) in files"
              :key="f.path"
              class="xl-row"
              :class="{ invalid: f.error }"
              draggable="true"
              @dragstart="onDragStart(i)"
              @dragover="onDragOver"
              @drop="onDrop(i)"
          >
            <GripVertical class="drag-handle" :size="16"/>
            <span class="xl-order">{{ String(i + 1).padStart(2, '0') }}</span>
            <FileSpreadsheet class="xl-icon" :size="17"/>
            <span class="xl-info">
              <b :title="f.path">{{ f.name }}</b>
              <small v-if="f.error" class="row-error">{{ f.error }}</small>
              <small v-else>{{ f.sheets.length }} 个工作表 · {{ fmtSize(f.bytes) }}</small>
            </span>
            <span class="row-actions">
              <button :disabled="i === 0" title="上移" @click="moveUp(i)"><ArrowUp :size="14"/></button>
              <button :disabled="i === files.length - 1" title="下移" @click="moveDown(i)"><ArrowDown :size="14"/></button>
              <button title="移除" @click="removeFile(i)"><X :size="14"/></button>
            </span>
          </div>
        </div>

        <div class="output-config">
          <div class="input-wrap">
            <label>合并方式</label>
            <select v-model="mode">
              <option value="append">追加到同一工作表（按列对齐）</option>
              <option value="sheets">每个文件保留为独立工作表</option>
            </select>
          </div>

          <div v-if="mode === 'append'" class="input-wrap">
            <label>工作表</label>
            <select v-model="selectedSheet">
              <option v-for="s in sheetOptions" :key="s" :value="s">{{ s }}</option>
            </select>
            <small class="field-hint">取每个文件中同名的工作表进行合并</small>
          </div>

          <label v-if="mode === 'append'" class="check-row">
            <input type="checkbox" v-model="hasHeader">
            第一行是表头（按列名对齐，而不是按列位置）
          </label>

          <div class="input-wrap">
            <label>输出名称</label>
            <input v-model="outputName" placeholder="合并工作簿.xlsx">
          </div>
          <div class="input-wrap">
            <label>输出文件夹（留空则保存到第一个文件所在目录）</label>
            <div class="dir-input-row">
              <input :value="outputDir" placeholder="默认：第一个 Excel 所在目录" readonly>
              <button class="dir-pick" @click="chooseOutputDir">
                <FolderOpen :size="15"/>
              </button>
            </div>
          </div>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>本地处理，不修改输入文件</b><small>仅生成新文件，默认不覆盖已有文件</small></span>
        </div>
      </section>

      <!-- 右侧：数据预览 -->
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">执行前检查结果</span>
            <h2>数据预览</h2>
            <p>确认文件、工作表与列结构</p></div>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin" :size="16"/> 正在合并…</span></div>
          <small>正在处理 Excel，请稍候</small>
        </div>

        <div v-else-if="!files.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <Sheet :size="18"/>
            </div>
          </div>
          <b>选择 Excel 后查看数据预览</b>
          <span>至少添加 2 个工作簿才能合并</span>
          <div class="empty-steps"><span>① 选择文件</span><i></i><span>② 检查列结构</span><i></i><span>③ 合并</span></div>
        </div>

        <template v-else>
          <div class="organize-stats">
            <div><b>{{ validFiles.length }}</b><span>文件数</span></div>
            <div><b>{{ totalRows }}</b><span>数据行</span></div>
            <div><b>{{ unionHeaders.length || '—' }}</b><span>合并列</span></div>
          </div>

          <div class="preview-summary">
            <div class="preview-row"><span>合并方式</span><b>{{ mode === 'append' ? '追加到同一工作表' : '独立工作表' }}</b></div>
            <div v-if="mode === 'append'" class="preview-row"><span>表头对齐</span><b>{{ hasHeader ? '按列名' : '按列位置' }}</b></div>
            <div class="preview-row"><span>输出名称</span><b>{{ outputName.trim() || '合并工作簿.xlsx' }}</b></div>
            <div class="preview-row"><span>输出位置</span><b :title="outputDir || '第一个 Excel 所在目录'">{{ outputDir || '第一个 Excel 所在目录' }}</b></div>
          </div>

          <div class="seg-head"><span>各文件工作表</span></div>
          <div class="seg-list">
            <div v-for="(f, i) in files" :key="f.path" class="seg-row" :class="{ invalid: f.error }">
              <span class="seg-idx">{{ String(i + 1).padStart(2, '0') }}</span>
              <span class="seg-name" :title="f.path">{{ f.name }}</span>
              <span class="seg-range" v-if="!f.error">
                {{ sheetOf(f)?.rows ?? 0 }} 行 · {{ sheetOf(f)?.cols ?? 0 }} 列
              </span>
              <span class="seg-range err" v-else>读取失败</span>
            </div>
          </div>

          <div v-if="mode === 'append' && hasHeader && hasDiff" class="diff-block">
            <div class="diff-title"><Columns3 :size="14"/> 列名差异（合并时按列名映射）</div>
            <div v-for="d in columnDiffs.filter(x => x.missing.length || x.extra.length)" :key="d.name" class="diff-row">
              <b :title="d.name">{{ d.name }}</b>
              <span v-if="d.missing.length" class="diff-miss">缺少：{{ d.missing.join('、') }}</span>
              <span v-if="d.extra.length" class="diff-extra">多出：{{ d.extra.join('、') }}</span>
            </div>
            <small class="diff-foot">缺少的列留空，多出的列并入结果；预览仅展示前 50 列。</small>
          </div>

          <div v-if="validFiles.length < 2" class="warn-line">
            <AlertTriangle :size="15"/>
            至少需要 2 个工作簿才能合并，请继续添加。
          </div>
          <div v-if="hasError" class="warn-line">
            <AlertTriangle :size="15"/>
            部分文件无法读取，请移除后重试。
          </div>

          <div v-if="result" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>合并完成</b><small :title="result.outputPath">{{ result.outputPath }}</small></div>
            <button title="打开文件所在目录" @click="openOutput(result.outputPath)">
              <ExternalLink :size="14"/>
              打开
            </button>
          </div>

          <div class="preview-actions">
            <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
            <button class="run-button" :disabled="!canMerge" @click="doMerge">
              <FilePlus2 :size="16"/>
              合并工作簿
            </button>
          </div>
          <button v-if="files.length" class="clear-link" @click="clear">清空列表</button>
        </template>

        <div v-if="notice && !busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：合并只读取输入工作簿并生成新文件，不会修改或删除原始文件。<span>所有文件在本机处理</span>
    </div>
  </div>
</template>
<style scoped>
.merge-grid {
  display: grid;
  grid-template-columns: 380px minmax(400px, 1fr);
  gap: 17px;
  align-items: start;
}

.drop-zone.compact { padding: 18px 12px; }

.xl-list { margin: 11px 0; max-height: 240px; overflow: auto; padding-right: 3px; }

.xl-row {
  display: flex; align-items: center; gap: 6px; padding: 7px 8px;
  border: 1px solid var(--line); border-radius: 8px; margin-bottom: 6px;
  background: var(--surface); cursor: grab;
}
.xl-row:active { cursor: grabbing; }
.xl-row.invalid { border-color: #e0a05a; background: rgba(224, 160, 90, .06); }
.drag-handle { color: var(--muted); flex: 0 0 auto; cursor: grab; }
.xl-order { font-size: 10px; color: #4179d1; font-weight: 700; flex: 0 0 auto; }
.xl-icon { color: #2e9e6b; flex: 0 0 auto; }
.xl-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.xl-info b { font-size: 11px; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.xl-info small { font-size: 9px; color: var(--muted); }
.xl-info .row-error { color: #d98a3a; }
.row-actions { display: flex; gap: 1px; flex: 0 0 auto; }
.row-actions button { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; border-radius: 5px; }
.row-actions button:hover:not(:disabled) { background: var(--soft); color: #4179d1; }
.row-actions button:disabled { opacity: .3; cursor: not-allowed; }

.output-config { margin-top: 12px; }
.input-wrap { margin-bottom: 10px; }
.input-wrap select { width: 100%; }
.field-hint { display: block; font-size: 9px; color: var(--muted); margin-top: 3px; }
.dir-input-row { display: flex; gap: 6px; }
.dir-input-row input { flex: 1; min-width: 0; }
.dir-pick { flex: 0 0 auto; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--muted); cursor: pointer; padding: 0 10px; }
.dir-pick:hover { color: #4179d1; border-color: #4179d1; }
.check-row { display: flex; align-items: center; gap: 7px; font-size: 11px; color: var(--muted); margin: 10px 0; cursor: pointer; }
.check-row input { accent-color: #3478f6; }

.organize-stats { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin: 12px 0; }
.organize-stats > div { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 9px; border: 1px solid var(--line); border-radius: 9px; background: var(--soft); }
.organize-stats b { font-size: 16px; color: #4179d1; }
.organize-stats span { font-size: 9px; color: var(--muted); }

.preview-summary { margin: 6px 0 12px; }
.seg-head { font-size: 11px; font-weight: 600; color: var(--ink); margin: 6px 0 8px; }
.seg-list { max-height: 200px; overflow: auto; border: 1px solid var(--line); border-radius: 9px; }
.seg-row { display: flex; align-items: center; gap: 9px; padding: 7px 11px; border-bottom: 1px solid var(--line); font-size: 11px; }
.seg-row:last-child { border-bottom: 0; }
.seg-row.invalid { background: rgba(224, 160, 90, .06); }
.seg-idx { color: #4179d1; font-weight: 700; flex: 0 0 auto; }
.seg-name { flex: 1; min-width: 0; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.seg-range { color: var(--muted); flex: 0 0 auto; font-size: 10px; }
.seg-range.err { color: #d98a3a; }

.diff-block { margin-top: 12px; border: 1px solid var(--line); border-radius: 9px; padding: 9px 11px; background: rgba(224, 160, 90, .05); }
.diff-title { display: flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 600; color: #b9762f; margin-bottom: 6px; }
.diff-row { display: flex; flex-direction: column; gap: 2px; padding: 4px 0; border-bottom: 1px dashed var(--line); font-size: 10px; }
.diff-row:last-of-type { border-bottom: 0; }
.diff-row b { color: var(--ink); }
.diff-miss { color: #d98a3a; }
.diff-extra { color: #4179d1; }
.diff-foot { display: block; color: var(--muted); font-size: 9px; margin-top: 6px; }

.warn-line { display: flex; align-items: center; gap: 7px; margin-top: 10px; padding: 8px 10px; border-radius: 8px; background: rgba(224, 160, 90, .1); color: #b9762f; font-size: 10px; }
.clear-link { display: block; margin: 12px auto 0; border: 0; background: transparent; color: var(--muted); font-size: 10px; cursor: pointer; text-decoration: underline; }
.clear-link:hover { color: #e05a5a; }
</style>
