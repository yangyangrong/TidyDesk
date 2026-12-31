<script setup lang="ts">
import {computed, onBeforeUnmount, ref} from 'vue';
import {open, save} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {fetchTask, submitTask} from '../services/task';
import {listen} from '@tauri-apps/api/event';
import {
  Check,
  CheckCircle2,
  ChevronRight,
  Download,
  ExternalLink,
  Files,
  FolderOpen,
  Info,
  LoaderCircle,
  RotateCcw,
  Search,
  ShieldCheck,
  Trash2,
} from 'lucide-vue-next';
import {
  type DuplicateGroup,
  type DuplicateScanResult,
  type QuarantineResult,
  type RestoreResult,
  TAURI_EVENTS
} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();
const dirs = ref<string[]>([]);
const recursive = ref(true);
const excludeDirs = ref('node_modules, .git, target, TidyDesk 整理输出, TidyDesk 隔离文件夹');
const minSizeKB = ref(1);
const result = ref<DuplicateScanResult | null>(null);
const keep = ref<Record<number, number>>({}); // groupIndex -> fileIndex 用户指定保留
const checked = ref<Record<string, boolean>>({}); // `${g}-${f}` -> 是否勾选隔离
const busy = ref(false);
const notice = ref('');
const progress = ref({completed: 0, total: 0, current: ''});
const lastManifest = ref('');
const quarantineDone = ref<QuarantineResult | null>(null);
let unlisten: (() => void) | undefined;
let unlistenResult: (() => void) | undefined;
let currentTaskId = '';

const totalFiles = computed(() => result.value?.totalFiles ?? 0);
const duplicateGroups = computed(() => result.value?.duplicateGroups ?? 0);
const wasted = computed(() => result.value?.wastedBytes ?? 0);
const selectedCount = computed(() => Object.values(checked.value).filter(Boolean).length);
const canScan = computed(() => dirs.value.length > 0 && !busy.value);

function keepIndex(g: number): number {
  return keep.value[g] ?? result.value?.groups[g]?.keepIndex ?? 0;
}

function isChecked(g: number, f: number) {
  return !!checked.value[`${g}-${f}`];
}

function toggleCheck(g: number, f: number) {
  const key = `${g}-${f}`;
  checked.value[key] = !checked.value[key];
}

function setKeep(g: number, f: number) {
  keep.value[g] = f;
  // 切换保留项时，自动取消新保留项的隔离勾选，并把原保留项设为勾选
  checked.value[`${g}-${f}`] = false;
}

function fmtSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

function fmtTime(ms: number) {
  if (!ms) return '-';
  return new Date(ms).toLocaleString('zh-CN', {hour12: false});
}

async function chooseDirs() {
  try {
    const d = await open({title: '选择扫描文件夹（可多选）', directory: true, multiple: true});
    if (!d) return;
    const list = Array.isArray(d) ? d : [d];
    list.forEach(x => {
      if (!dirs.value.includes(x)) dirs.value.push(x);
    });
    notice.value = `已选择 ${dirs.value.length} 个扫描位置。`;
  } catch (e) {
    notice.value = '无法选择文件夹：' + String(e);
  }
}

function removeDir(i: number) {
  dirs.value.splice(i, 1);
}

async function startScan() {
  if (!canScan.value) return;
  busy.value = true;
  result.value = null;
  keep.value = {};
  checked.value = {};
  quarantineDone.value = null;
  progress.value = {completed: 0, total: dirs.value.length, current: ''};
  store.running = true;
  store.progress = {completed: 0, total: dirs.value.length, current: ''};
  try {
    unlisten = await listen<any>(TAURI_EVENTS.TASK_PROGRESS, e => {
      progress.value = {completed: e.payload.completed, total: e.payload.total, current: e.payload.current};
      store.progress = {...progress.value};
    });
    const res = await invoke<DuplicateScanResult>('scan_duplicates', {
      req: {
        dirs: dirs.value,
        recursive: recursive.value,
        excludeDirs: excludeDirs.value.split(',').map(s => s.trim()).filter(Boolean),
        minSize: Math.max(0, Math.floor(minSizeKB.value * 1024)),
      },
    });
    result.value = res;
    notice.value = `扫描完成：${res.totalFiles} 个文件，发现 ${res.duplicateGroups} 组重复，可释放约 ${fmtSize(res.wastedBytes)}。`;
  } catch (e) {
    notice.value = '扫描失败：' + String(e);
  } finally {
    busy.value = false;
    store.running = false;
    unlisten?.();
  }
}

async function quarantine() {
  if (!selectedCount.value) return;
  const files: string[] = [];
  result.value?.groups.forEach((g, gi) => {
    g.files.forEach((f, fi) => {
      if (isChecked(gi, fi) && fi !== keepIndex(gi)) files.push(f.path);
    });
  });
  if (!files.length) return;
  if (!confirm(`将把 ${files.length} 个重复文件移动到「TidyDesk 隔离文件夹」。\n\n不会永久删除，之后可从隔离记录撤回。继续吗？`)) return;
  busy.value = true;
  currentTaskId = `quarantine-${Date.now()}`;
  // 隔离根目录：优先用扫描位置，模块会在其下建「TidyDesk 隔离文件夹」
  const base = dirs.value[0] || files[0].replace(/[\\/][^\\/]+$/, '');
  unlistenResult?.();
  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async (e) => {
    if (e.payload?.taskId !== currentTaskId || !e.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    const manifestPath = String((e.payload?.metrics as any)?.manifestPath ?? '');
    quarantineDone.value = {
      taskId: currentTaskId,
      moved: task?.succeeded ?? 0,
      failed: task?.failed ?? 0,
      manifestPath,
      errors: [],
    } as QuarantineResult;
    if (manifestPath) lastManifest.value = manifestPath;
    notice.value = `已隔离 ${task?.succeeded ?? 0} 个文件${task?.failed ? `，失败 ${task.failed} 个` : ''}。可通过「撤回」恢复。`;
    // 从结果里移除已隔离项
    removeMovedFromResult(files);
    busy.value = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });
  try {
    await submitTask({
      toolId: 'duplicates',
      inputs: files,
      outputDir: base,
      taskId: currentTaskId,
      options: {},
    });
  } catch (e) {
    notice.value = '隔离失败：' + String(e);
    busy.value = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }
}

function removeMovedFromResult(movedPaths: string[]) {
  if (!result.value) return;
  const set = new Set(movedPaths);
  const groups: DuplicateGroup[] = [];
  result.value.groups.forEach((g, gi) => {
    const files = g.files.filter(f => !set.has(f.path));
    if (files.length >= 2) {
      groups.push({...g, files, keepIndex: Math.min(keepIndex(gi), files.length - 1)});
    }
  });
  result.value = {...result.value, groups, duplicateGroups: groups.length};
  checked.value = {};
  keep.value = {};
}

async function restore() {
  if (!lastManifest.value) {
    notice.value = '本次没有可撤回的隔离记录。';
    return;
  }
  if (!confirm('将把最近一次隔离的文件恢复到原位置。继续吗？')) return;
  try {
    const res = await invoke<RestoreResult>('restore_files', {req: {manifestPath: lastManifest.value}});
    notice.value = `已恢复 ${res.restored} 个文件${res.failed ? `，失败 ${res.failed} 个` : ''}。`;
    if (res.restored > 0) lastManifest.value = '';
  } catch (e) {
    notice.value = '撤回失败：' + String(e);
  }
}

async function exportCsv() {
  if (!result.value?.groups.length) return;
  try {
    const path = await save({
      title: '导出重复文件清单',
      defaultPath: '重复文件清单.csv',
      filters: [{name: 'CSV', extensions: ['csv']}],
    });
    if (!path) return;
    await invoke('export_duplicates_csv', {path, groups: result.value.groups});
    notice.value = '清单已导出。';
  } catch (e) {
    notice.value = '导出失败：' + String(e);
  }
}

function clear() {
  dirs.value = [];
  result.value = null;
  keep.value = {};
  checked.value = {};
  notice.value = '';
  lastManifest.value = '';
  quarantineDone.value = null;
}

onBeforeUnmount(() => {
  unlisten?.();
  unlistenResult?.();
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文件处理</span>
          <ChevronRight :size="14"/>
          <b>重复文件查找</b></div>
        <h1>重复文件查找</h1>
        <p>扫描目录并按内容识别重复文件，先查看分组，再决定怎么处理。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="dup-grid">
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">扫描设置</span>
            <h2>扫描位置</h2>
            <p>按内容 SHA-256 精确比对，只报告不删除</p></div>
        </div>
        <div class="drop-zone compact" @click="chooseDirs">
          <div class="upload-art">
            <FolderOpen :size="22"/>
          </div>
          <b>{{ dirs.length ? `已选择 ${dirs.length} 个文件夹` : '点击选择扫描文件夹（可多选）' }}</b>
          <span>可同时扫描多个位置</span>
          <button class="select-files">
            <FolderOpen :size="16"/>
            选择文件夹
          </button>
        </div>
        <div v-if="dirs.length" class="dir-list">
          <div v-for="(d,i) in dirs" :key="d" class="dir-row">
            <FolderOpen :size="15"/>
            <span :title="d">{{ d }}</span>
            <button :disabled="busy" @click="removeDir(i)">
              <RotateCcw :size="13" style="transform:rotate(45deg)"/>
            </button>
          </div>
        </div>
        <div class="scan-options">
          <label><input type="checkbox" v-model="recursive"> 包含子文件夹</label>
        </div>
        <div class="input-wrap">
          <label>排除目录名（逗号分隔）</label>
          <input v-model="excludeDirs" placeholder="node_modules, .git">
        </div>
        <div class="input-wrap">
          <label>最小文件大小（KB）</label>
          <input v-model.number="minSizeKB" type="number" min="0" step="1">
        </div>
        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>只报告，不自动删除</b><small>重复项仅移动到隔离文件夹，可随时撤回</small></span>
          <span class="toggle on"><i></i></span>
        </div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">扫描结果</span>
            <h2>重复文件组</h2>
            <p>勾选要隔离的文件，保留项不会被移动</p></div>
          <button class="refresh-button" :disabled="!canScan" @click="startScan">
            <Search :size="15"/>
            开始扫描
          </button>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin"
                                                         :size="16"/> 正在扫描…</span><b>{{ progress.completed }} /
            {{ progress.total }}</b></div>
          <div class="progress-track"><i
              :style="{width:`${progress.total?progress.completed/progress.total*100:0}%`}"></i></div>
          <small>{{ progress.current }}</small>
        </div>

        <div v-else-if="!result" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <Search :size="18"/>
            </div>
          </div>
          <b>选择文件夹后开始扫描</b>
          <span>相同内容才会归为一组，同名不同内容不会误判</span>
          <div class="empty-steps"><span>① 选择位置</span><i></i><span>② 开始扫描</span><i></i><span>③ 处理重复项</span>
          </div>
        </div>

        <template v-else>
          <div class="organize-stats">
            <div><b>{{ totalFiles }}</b><span>扫描文件</span></div>
            <div><b>{{ duplicateGroups }}</b><span>重复组</span></div>
            <div><b>{{ fmtSize(wasted) }}</b><span>可释放</span></div>
            <div><b>{{ selectedCount }}</b><span>已选隔离</span></div>
          </div>
          <div v-if="!result.groups.length" class="no-dups">
            <CheckCircle2 :size="22"/>
            <b>没有发现重复文件</b><span>所选范围内所有文件内容都是唯一的。</span></div>
          <div v-else class="dup-groups">
            <div v-for="(g,gi) in result.groups" :key="g.hash" class="dup-group">
              <div class="group-head">
                <b>重复组 {{ String(gi + 1).padStart(2, '0') }}</b>
                <span>{{ g.files.length }} 个文件 · {{ fmtSize(g.size) }} · 可省 {{ fmtSize(g.size * (g.files.length - 1)) }}</span>
              </div>
              <div v-for="(f,fi) in g.files" :key="f.path" class="dup-file" :class="{keeper:fi===keepIndex(gi)}">
                <input type="checkbox" :checked="isChecked(gi,fi)" :disabled="fi===keepIndex(gi)"
                       @change="toggleCheck(gi,fi)">
                <span class="dup-icon"><Files :size="15"/></span>
                <span class="dup-info">
                <b :title="f.path">{{ f.name }}</b>
                <small :title="f.path">{{ f.path }}</small>
              </span>
                <span class="dup-meta">{{ fmtSize(f.size) }}<br><i>{{ fmtTime(f.modified) }}</i></span>
                <button v-if="fi===keepIndex(gi)" class="keep-badge" title="建议保留">
                  <Check :size="13"/>
                  保留
                </button>
                <button v-else class="set-keep" title="设为保留项" @click="setKeep(gi,fi)">保留此项</button>
              </div>
            </div>
            <div v-if="result.groups.length>60" class="more-files">仅展示前 60 组</div>
          </div>
          <div v-if="result.errors.length" class="error-list"><b>扫描提示</b><span
              v-for="(e,i) in result.errors.slice(0,8)" :key="i">{{ e }}</span></div>

          <div class="dup-actions">
            <button class="ghost-button" @click="exportCsv">
              <Download :size="15"/>
              导出 CSV
            </button>
            <button class="ghost-button" :disabled="!lastManifest" @click="restore">
              <RotateCcw :size="15"/>
              撤回隔离
            </button>
            <button class="run-button danger" :disabled="!selectedCount||busy" @click="quarantine">
              <Trash2 :size="15"/>
              移动到隔离（{{ selectedCount }}）
            </button>
          </div>
          <div v-if="quarantineDone" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>隔离完成</b><small>已移动 {{ quarantineDone.moved }} 个文件，可随时撤回</small></div>
            <button @click="invoke('reveal_directory',{path:quarantineDone!.manifestPath})">
              <ExternalLink :size="14"/>
              查看位置
            </button>
          </div>
        </template>

        <div class="preview-actions">
          <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
          <button v-if="dirs.length||result" class="clear-button" @click="clear">清空</button>
        </div>
        <div v-if="notice&&!busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：重复文件只移动到隔离文件夹，不会永久删除，可随时撤回。<span>遇到问题？<a>查看帮助</a></span></div>
  </div>
</template>
<style scoped>
.dup-grid {
  display: grid;
  grid-template-columns:360px minmax(400px, 1fr);
  gap: 17px;
  align-items: start
}

.drop-zone.compact {
  padding: 18px 12px
}

.dir-list {
  margin: 10px 0
}

.dir-row {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 8px;
  border: 1px solid var(--line);
  border-radius: 7px;
  margin-bottom: 5px;
  font-size: 10px;
  color: var(--muted)
}

.dir-row span {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.dir-row button {
  border: 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 2px
}

.scan-options {
  margin: 12px 0
}

.no-dups {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 40px 0;
  color: var(--status-success-fg)
}

.no-dups b {
  font-size: 13px;
  color: var(--ink)
}

.no-dups span {
  font-size: 10px;
  color: var(--muted)
}

.dup-groups {
  max-height: 440px;
  overflow: auto;
  padding-right: 3px
}

.dup-group {
  border: 1px solid var(--line);
  border-radius: 10px;
  margin-bottom: 10px;
  overflow: hidden
}

.group-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 8px 11px;
  background: var(--soft)
}

.group-head b {
  font-size: 11px;
  color: var(--accent)
}

.group-head span {
  font-size: 10px;
  color: var(--muted)
}

.dup-file {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 11px;
  border-top: 1px solid var(--line)
}

.dup-file.keeper {
  background: rgba(103, 160, 126, .06)
}

.dup-file > input[type=checkbox] {
  accent-color: var(--brand);
  flex: 0 0 auto
}

.dup-icon {
  color: var(--muted)
}

.dup-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column
}

.dup-info b {
  font-size: 11px;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.dup-info small {
  font-size: 9px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.dup-meta {
  font-size: 9px;
  color: var(--muted);
  text-align: right;
  line-height: 1.5;
  flex: 0 0 auto
}

.dup-meta i {
  font-style: normal;
  opacity: .7
}

.keep-badge {
  display: flex;
  align-items: center;
  gap: 3px;
  border: 0;
  border-radius: 6px;
  padding: 4px 7px;
  background: var(--status-success-solid);
  color: var(--on-brand);
  font-size: 9px;
  flex: 0 0 auto
}

.set-keep {
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 4px 7px;
  background: var(--surface);
  color: var(--muted);
  font-size: 9px;
  cursor: pointer;
  flex: 0 0 auto
}

.set-keep:hover {
  color: var(--accent);
  border-color: var(--accent)
}

.dup-actions {
  display: flex;
  gap: 8px;
  margin-top: 13px;
  flex-wrap: wrap
}

.ghost-button {
  display: flex;
  align-items: center;
  gap: 6px;
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 8px 12px;
  background: var(--surface);
  color: var(--ink);
  font-size: 11px;
  cursor: pointer
}

.ghost-button:disabled {
  opacity: .45;
  cursor: not-allowed
}

.run-button.danger {
  background: var(--status-danger-fg);
  border-color: var(--status-danger-fg)
}
</style>
