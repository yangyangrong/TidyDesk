<script setup lang="ts">
import {computed, onBeforeUnmount, ref} from 'vue';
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
  ExternalLink,
  FilePlus2,
  FileText,
  FolderOpen,
  GripVertical,
  Info,
  ListOrdered,
  LoaderCircle,
  LockKeyhole,
  ShieldCheck,
  X,
} from 'lucide-vue-next';
import {type MergePdfResult, type PdfProbe, TAURI_EVENTS} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();
let unlistenResult: (() => void) | undefined;
let currentTaskId = '';
onBeforeUnmount(() => {
  unlistenResult?.();
});
const files = ref<PdfProbe[]>([]);
const outputName = ref('合并文档.pdf');
const outputDir = ref('');
const keepBookmarks = ref(true);
const busy = ref(false);
const notice = ref('');
const result = ref<MergePdfResult | null>(null);
const dragIndex = ref<number | null>(null);

const totalPages = computed(() => files.value.reduce((n, f) => n + f.pages, 0));
const hasEncrypted = computed(() => files.value.some(f => f.encrypted));
const hasError = computed(() => files.value.some(f => !!f.error));
const canMerge = computed(() => files.value.length >= 2 && !hasEncrypted.value && !hasError.value && !busy.value);

function fmtSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

async function addFiles() {
  try {
    const picked = await open({
      title: '选择要合并的 PDF（可多选）',
      multiple: true,
      filters: [{name: 'PDF 文件', extensions: ['pdf']}],
    });
    if (!picked) return;
    const list = Array.isArray(picked) ? picked : [picked];
    // 去重
    const newPaths = list.filter(p => !files.value.some(f => f.path === p));
    if (!newPaths.length) return;
    result.value = null;
    notice.value = '正在读取 PDF…';
    const probes = await invoke<PdfProbe[]>('probe_pdfs', {paths: newPaths});
    probes.forEach(p => files.value.push(p));
    notice.value = '';
  } catch (e) {
    notice.value = '读取 PDF 失败：' + String(e);
  }
}

function removeFile(i: number) {
  files.value.splice(i, 1);
  result.value = null;
  notice.value = '';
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

function onDragStart(i: number) {
  dragIndex.value = i;
}

function onDragOver(e: DragEvent) {
  e.preventDefault();
}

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

async function doMerge() {
  if (!canMerge.value) return;
  busy.value = true;
  result.value = null;
  notice.value = '';
  store.running = true;
  currentTaskId = `pdf-merge-${Date.now()}`;
  unlistenResult?.();
  // 只认任务中心发的 managed 结果；页数等细节从 metrics 取
  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async (e) => {
    if (e.payload?.taskId !== currentTaskId || !e.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    const metrics = (e.payload?.metrics ?? {}) as { outputPath?: string; totalPages?: number; bytes?: number };
    result.value = {
      taskId: currentTaskId,
      outputPath: metrics.outputPath ?? '',
      outputDir: task?.outputDir ?? outputDir.value,
      filesCount: task?.succeeded ?? 0,
      totalPages: metrics.totalPages ?? 0,
      bytes: metrics.bytes ?? 0,
      segments: [],
    } as MergePdfResult;
    notice.value = `合并完成：${task?.succeeded ?? 0} 个文件，共 ${metrics.totalPages ?? 0} 页。`;
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });
  try {
    await submitTask({
      toolId: 'pdf-merge',
      inputs: files.value.map(f => f.path),
      outputDir: outputDir.value.trim(),
      taskId: currentTaskId,
      options: {outputName: outputName.value.trim(), keepBookmarks: keepBookmarks.value},
    });
  } catch (e) {
    notice.value = '合并失败：' + String(e);
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }
}

function openOutput(path: string) {
  invoke('open_path', {path}).catch(e => {
    notice.value = '打开失败：' + String(e);
  });
}

function clear() {
  files.value = [];
  result.value = null;
  notice.value = '';
}

function pageStart(i: number): number {
  let n = 1;
  for (let k = 0; k < i; k++) n += files.value[k]?.pages || 0;
  return n;
}
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>PDF 工具</span>
          <ChevronRight :size="14"/>
          <b>PDF 合并</b></div>
        <h1>PDF 合并</h1>
        <p>拖动调整文件顺序，合并前确认页数和输出文件名。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="merge-grid">
      <!-- 左侧：待合并文件 -->
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">输入与设置</span>
            <h2>待合并文件</h2>
            <p>按列表顺序合并，可拖动排序</p></div>
        </div>

        <div class="drop-zone compact" @click="addFiles">
          <div class="upload-art">
            <FilePlus2 :size="22"/>
          </div>
          <b>{{ files.length ? '继续添加 PDF' : '点击选择要合并的 PDF' }}</b>
          <span>支持多选 · 可一次选择多个文件</span>
          <button class="select-files">
            <FolderOpen :size="16"/>
            选择 PDF
          </button>
        </div>

        <div v-if="files.length" class="pdf-list">
          <div
              v-for="(f, i) in files"
              :key="f.path"
              class="pdf-row"
              :class="{ invalid: f.encrypted || !!f.error }"
              draggable="true"
              @dragstart="onDragStart(i)"
              @dragover="onDragOver"
              @drop="onDrop(i)"
          >
            <GripVertical class="drag-handle" :size="16"/>
            <span class="pdf-order">{{ String(i + 1).padStart(2, '0') }}</span>
            <FileText class="pdf-icon" :size="17"/>
            <span class="pdf-info">
            <b :title="f.path">{{ f.name }}</b>
            <small v-if="f.error" class="row-error">{{ f.error }}</small>
            <small v-else>{{ f.pages }} 页 · {{ fmtSize(f.bytes) }}</small>
          </span>
            <span v-if="f.encrypted" class="lock-badge" title="需要密码"><LockKeyhole :size="13"/></span>
            <span class="row-actions">
            <button :disabled="i === 0" title="上移" @click="moveUp(i)"><ArrowUp :size="14"/></button>
            <button :disabled="i === files.length - 1" title="下移" @click="moveDown(i)"><ArrowDown
                :size="14"/></button>
            <button title="移除" @click="removeFile(i)"><X :size="14"/></button>
          </span>
          </div>
        </div>

        <div class="output-config">
          <div class="input-wrap">
            <label>输出名称</label>
            <input v-model="outputName" placeholder="合并文档.pdf">
          </div>
          <div class="input-wrap">
            <label>输出文件夹（留空则保存到第一个文件所在目录）</label>
            <div class="dir-input-row">
              <input :value="outputDir" placeholder="默认：第一个 PDF 所在目录" readonly>
              <button class="dir-pick" @click="chooseOutputDir">
                <FolderOpen :size="15"/>
              </button>
            </div>
          </div>
          <label class="check-row"><input type="checkbox" v-model="keepBookmarks">
            保留书签（每个文件首页生成一个书签）</label>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>本地处理，不修改输入文件</b><small>仅生成新文件，默认不覆盖已有文件</small></span>
        </div>
      </section>

      <!-- 右侧：合并预览 -->
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">执行前检查结果</span>
            <h2>合并预览</h2>
            <p>确认顺序、页数与输出名称</p></div>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin" :size="16"/> 正在合并…</span></div>
          <small>正在处理 PDF，请稍候</small>
        </div>

        <div v-else-if="!files.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <ListOrdered :size="18"/>
            </div>
          </div>
          <b>选择 PDF 后查看合并预览</b>
          <span>至少添加 2 个 PDF 才能合并</span>
          <div class="empty-steps"><span>① 选择文件</span><i></i><span>② 调整顺序</span><i></i><span>③ 合并 PDF</span>
          </div>
        </div>

        <template v-else>
          <div class="organize-stats">
            <div><b>{{ files.length }}</b><span>文件数</span></div>
            <div><b>{{ totalPages }}</b><span>总页数</span></div>
            <div><b>{{ keepBookmarks ? '保留' : '不保留' }}</b><span>书签</span></div>
          </div>

          <div class="preview-summary">
            <div class="preview-row"><span>输出名称</span><b>{{ outputName.trim() || '合并文档.pdf' }}</b></div>
            <div class="preview-row"><span>输出位置</span><b
                :title="outputDir || '第一个 PDF 所在目录'">{{ outputDir || '第一个 PDF 所在目录' }}</b></div>
            <div class="preview-row"><span>总页数</span><b>{{ totalPages }} 页</b></div>
          </div>

          <div class="seg-head"><span>合并顺序与页段</span></div>
          <div class="seg-list">
            <div v-for="(f, i) in files" :key="f.path" class="seg-row" :class="{ invalid: f.encrypted || !!f.error }">
              <span class="seg-idx">{{ String(i + 1).padStart(2, '0') }}</span>
              <span class="seg-name" :title="f.path">{{ f.name }}</span>
              <span class="seg-range">{{ f.error ? '—' : `第 ${pageStart(i)}-${pageStart(i) + f.pages - 1} 页` }}</span>
            </div>
          </div>

          <div v-if="files.length < 2" class="warn-line">
            <AlertTriangle :size="15"/>
            至少需要 2 个 PDF 才能合并，请继续添加。
          </div>
          <div v-if="hasEncrypted" class="warn-line">
            <LockKeyhole :size="15"/>
            有文件需要密码，V1 暂不支持加密 PDF，请先移除。
          </div>
          <div v-if="hasError && !hasEncrypted" class="warn-line">
            <AlertTriangle :size="15"/>
            部分文件无法读取，请移除后重试。
          </div>

          <div v-if="result" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>合并完成</b><small :title="result.outputPath">{{ result.outputPath }}</small></div>
            <button title="打开文件" @click="openOutput(result.outputPath)">
              <ExternalLink :size="14"/>
              打开文件
            </button>
            <button title="打开所在目录" @click="openOutput(result.outputDir)">
              <FolderOpen :size="14"/>
              目录
            </button>
          </div>

          <div class="preview-actions">
            <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
            <button class="run-button" :disabled="!canMerge" @click="doMerge">
              <FilePlus2 :size="16"/>
              合并 PDF
            </button>
          </div>
          <button v-if="files.length" class="clear-link" @click="clear">清空列表</button>
        </template>

        <div v-if="notice && !busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：合并只读取输入 PDF 并生成新文件，不会修改或删除原始文件。<span>所有文件在本机处理</span></div>
  </div>
</template>
<style scoped>
.merge-grid {
  display: grid;
  grid-template-columns:380px minmax(400px, 1fr);
  gap: 17px;
  align-items: start
}

.drop-zone.compact {
  padding: 18px 12px
}

.pdf-list {
  margin: 11px 0;
  max-height: 280px;
  overflow: auto;
  padding-right: 3px
}

.pdf-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 8px;
  border: 1px solid var(--line);
  border-radius: 8px;
  margin-bottom: 6px;
  background: var(--surface);
  cursor: grab
}

.pdf-row:active {
  cursor: grabbing
}

.pdf-row.invalid {
  border-color: var(--status-warning-border);
  background: rgba(224, 160, 90, .06)
}

.drag-handle {
  color: var(--muted);
  flex: 0 0 auto;
  cursor: grab
}

.pdf-order {
  font-size: 10px;
  color: var(--accent);
  font-weight: 700;
  flex: 0 0 auto
}

.pdf-icon {
  color: var(--status-danger-fg);
  flex: 0 0 auto
}

.pdf-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px
}

.pdf-info b {
  font-size: 11px;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.pdf-info small {
  font-size: 9px;
  color: var(--muted)
}

.pdf-info .row-error {
  color: var(--status-warning-fg)
}

.lock-badge {
  color: var(--status-warning-fg);
  flex: 0 0 auto
}

.row-actions {
  display: flex;
  gap: 1px;
  flex: 0 0 auto
}

.row-actions button {
  border: 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 3px;
  border-radius: 5px
}

.row-actions button:hover:not(:disabled) {
  background: var(--soft);
  color: var(--accent)
}

.row-actions button:disabled {
  opacity: .3;
  cursor: not-allowed
}

.output-config {
  margin-top: 12px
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
  color: var(--accent);
  border-color: var(--accent)
}

.check-row {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 11px;
  color: var(--muted);
  margin-top: 12px;
  cursor: pointer
}

.check-row input {
  accent-color: var(--brand)
}

.organize-stats {
  display: grid;
  grid-template-columns:repeat(3, 1fr);
  gap: 8px;
  margin: 12px 0
}

.organize-stats > div {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 9px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--soft)
}

.organize-stats b {
  font-size: 16px;
  color: var(--accent)
}

.organize-stats span {
  font-size: 9px;
  color: var(--muted)
}

.preview-summary {
  margin: 6px 0 12px
}

.seg-head {
  font-size: 11px;
  font-weight: 600;
  color: var(--ink);
  margin: 6px 0 8px
}

.seg-list {
  max-height: 220px;
  overflow: auto;
  border: 1px solid var(--line);
  border-radius: 9px
}

.seg-row {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 11px;
  border-bottom: 1px solid var(--line);
  font-size: 11px
}

.seg-row:last-child {
  border-bottom: 0
}

.seg-row.invalid {
  background: rgba(224, 160, 90, .06)
}

.seg-idx {
  color: var(--accent);
  font-weight: 700;
  flex: 0 0 auto
}

.seg-name {
  flex: 1;
  min-width: 0;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.seg-range {
  color: var(--muted);
  flex: 0 0 auto;
  font-size: 10px
}

.warn-line {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 10px;
  padding: 8px 10px;
  border-radius: 8px;
  background: rgba(224, 160, 90, .1);
  color: var(--status-warning-fg);
  font-size: 10px
}

.done-banner .run-button {
  margin-left: auto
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
  color: var(--status-danger-fg)
}
</style>
