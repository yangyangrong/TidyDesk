<script setup lang="ts">
import {computed, onBeforeUnmount, ref} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {
  AlertTriangle,
  ArrowRight,
  Check,
  CheckCircle2,
  ChevronRight,
  ExternalLink,
  Files,
  FileText,
  FolderOpen,
  Info,
  LoaderCircle,
  Minus,
  Play,
  Plus,
  RotateCcw,
  ShieldCheck,
} from 'lucide-vue-next';
import {
  type OrganizeCustomRule,
  type OrganizePreview,
  type OrganizeResult,
  type OrganizeSettings,
  type ScannedFile,
  type ScanResult,
  type Task,
  type TaskRequest,
  type TaskResult,
  TAURI_EVENTS
} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();
const files = ref<ScannedFile[]>([]);
const scanErrors = ref<string[]>([]);
const scanSkipped = ref(0);
const sourceDir = ref('');
const recursive = ref(false);
const ignoreHidden = ref(true);
const rule = ref<OrganizeSettings['rule']>('type');
const dateStyle = ref<OrganizeSettings['dateStyle']>('year-month');
const customRules = ref<OrganizeCustomRule[]>([
  {contains: '发票', folder: '票据'},
  {contains: '合同', folder: '合同'},
]);
const conflict = ref<OrganizeSettings['conflict']>('number');
const outputDir = ref('');
const preview = ref<OrganizePreview | null>(null);
const busy = ref(false);
const done = ref(false);
const notice = ref('');
const result = ref<OrganizeResult | null>(null);
let unlisten: (() => void) | undefined;

const steps = ['选择来源', '设置规则', '生成预览', '开始整理'];
const currentStep = computed(() => busy.value ? 3 : preview.value ? 3 : files.value.length ? 2 : 0);
const outputLabel = computed(() => outputDir.value || '选择来源后自动创建「TidyDesk 整理输出」文件夹');
const conflictCount = computed(() => preview.value?.conflicts ?? 0);
const ready = computed(() => !!preview.value && preview.value.total > 0 && conflictCount.value === 0 && !busy.value && (rule.value !== 'custom' || customRules.value.some(r => r.contains.trim())));

function settings(): OrganizeSettings {
  return {
    rule: rule.value,
    dateStyle: dateStyle.value,
    customRules: customRules.value.map(r => ({contains: r.contains.trim(), folder: r.folder.trim()})),
    conflict: conflict.value,
  };
}

function defaultOutput(dir: string) {
  return dir.replace(/[\\/]+$/, '') + '/TidyDesk 整理输出';
}

async function chooseSource() {
  try {
    const d = await open({title: '选择要整理的文件夹', directory: true, multiple: false});
    if (typeof d !== 'string') return;
    sourceDir.value = d;
    if (!outputDir.value) outputDir.value = defaultOutput(d);
    notice.value = '正在扫描文件夹…';
    const res = await invoke<ScanResult>('scan_organize', {
      req: {
        dir: d,
        recursive: recursive.value,
        ignoreHidden: ignoreHidden.value
      }
    });
    files.value = res.files;
    scanErrors.value = res.errors;
    scanSkipped.value = res.skipped;
    preview.value = null;
    done.value = false;
    result.value = null;
    notice.value = res.files.length
        ? `已扫描 ${res.files.length} 个文件${res.skipped ? `，跳过 ${res.skipped} 项` : ''}。设置规则后生成预览。`
        : '该文件夹中没有可整理的文件。';
  } catch (e) {
    notice.value = '扫描失败：' + String(e);
  }
}

async function rescan() {
  if (!sourceDir.value) return;
  try {
    const res = await invoke<ScanResult>('scan_organize', {
      req: {
        dir: sourceDir.value,
        recursive: recursive.value,
        ignoreHidden: ignoreHidden.value
      }
    });
    files.value = res.files;
    scanErrors.value = res.errors;
    scanSkipped.value = res.skipped;
    preview.value = null;
    done.value = false;
    notice.value = `已重新扫描 ${res.files.length} 个文件。`;
  } catch (e) {
    notice.value = '扫描失败：' + String(e);
  }
}

async function chooseOutput() {
  try {
    const d = await open({title: '选择输出文件夹', directory: true, multiple: false});
    if (typeof d === 'string') {
      outputDir.value = d;
      preview.value = null;
    }
  } catch (e) {
    notice.value = '无法选择输出目录：' + String(e);
  }
}

async function generatePreview() {
  if (!files.value.length) return;
  if (rule.value === 'custom' && !customRules.value.some(r => r.contains.trim())) {
    notice.value = '请至少填写一条自定义规则。';
    return;
  }
  try {
    const res = await invoke<OrganizePreview>('preview_organize', {req: {files: files.value, settings: settings()}});
    preview.value = res;
    done.value = false;
    result.value = null;
    notice.value = `预览已生成：共 ${res.total} 个文件，${res.folders} 个分类${res.conflicts ? `，${res.conflicts} 项冲突` : ''}${res.unclassified ? `，${res.unclassified} 项无法归类` : ''}。`;
  } catch (e) {
    notice.value = '生成预览失败：' + String(e);
  }
}

function addRule() {
  customRules.value.push({contains: '', folder: ''});
}

function removeRule(i: number) {
  customRules.value.splice(i, 1);
}

function fmtSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

async function startTask() {
  if (!ready.value || !outputDir.value) return;
  if (!confirm(`将把 ${preview.value!.total} 个文件按分类复制到：\n${outputDir.value}\n\n源文件保持不变。继续吗？`)) return;
  busy.value = true;
  done.value = false;
  store.running = true;
  store.progress = {completed: 0, total: preview.value!.total, current: ''};
  try {
    const req: TaskRequest = {
      toolId: 'organize',
      inputs: files.value.map(file => file.path),
      outputDir: outputDir.value,
      options: {settings: settings()}
    };
    const accepted = await invoke<Task>('submit_task', {req});
    unlisten = await listen<TaskResult>(TAURI_EVENTS.TASK_RESULT, event => {
      if (event.payload.taskId !== accepted.id || !(event.payload as any).managed) return;
      void invoke<{ task: Task } | null>('get_task', {taskId: accepted.id}).then(detail => {
        const task = detail?.task;
        result.value = {
          taskId: accepted.id,
          outputDir: outputDir.value,
          total: task?.total ?? accepted.total,
          succeeded: task?.succeeded ?? 0,
          failed: task?.failed ?? event.payload.failed.length,
          skipped: task?.skipped ?? 0,
          errors: event.payload.failed.map(e => ({code: e.code, file: e.file || '', message: e.message})),
          reportPath: ''
        };
      });
      done.value = true;
      busy.value = false;
      store.running = false;
      notice.value = `整理任务已结束：${event.payload.status}`;
      void store.refreshTasks();
      unlisten?.();
      unlisten = undefined;
    });
    await store.refreshTasks();
    notice.value = '任务已提交，正在执行。';
  } catch (e) {
    notice.value = '任务未能完成：' + String(e);
    busy.value = false;
    store.running = false;
  }
}

function clear() {
  files.value = [];
  scanErrors.value = [];
  scanSkipped.value = 0;
  sourceDir.value = '';
  preview.value = null;
  done.value = false;
  result.value = null;
  notice.value = '';
}

onBeforeUnmount(() => unlisten?.());
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文件处理</span>
          <ChevronRight :size="14"/>
          <b>文件分类整理</b></div>
        <h1>文件分类整理</h1>
        <p>按类型、日期或自定义规则，把文件整理到不同子文件夹。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="stepper">
      <div v-for="(s,i) in steps" :key="s" class="step" :class="{complete:i<currentStep,active:i===currentStep}">
        <span class="step-number"><Check v-if="i<currentStep"
                                         :size="14"/>{{ i >= currentStep ? `0${i + 1}` : '' }}</span>
        <b>{{ s }}</b>
        <span v-if="i<steps.length-1" class="step-line"></span>
      </div>
    </div>

    <div class="rename-grid">
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">STEP 01</span>
            <h2>整理来源</h2>
            <p>选择文件夹，源文件会被安全保留</p></div>
          <span class="count-tag"><Files :size="14"/> {{ files.length }} 个文件</span>
        </div>
        <div class="drop-zone" @click="chooseSource">
          <div class="upload-art">
            <FolderOpen :size="24"/>
          </div>
          <b>{{ sourceDir || '点击选择要整理的文件夹' }}</b>
          <span>扫描后仅列出文件，不会立刻移动</span>
          <button class="select-files">
            <FolderOpen :size="16"/>
            选择文件夹
          </button>
          <small>默认不递归 · 忽略隐藏文件</small>
        </div>
        <div class="scan-options">
          <label><input type="checkbox" v-model="recursive" @change="rescan"> 包含子文件夹</label>
          <label><input type="checkbox" v-model="ignoreHidden" @change="rescan"> 忽略隐藏文件</label>
        </div>
        <div v-if="files.length" class="file-list">
          <div v-for="it in files.slice(0,6)" :key="it.path" class="file-row">
            <span class="file-type"><FileText :size="17"/></span>
            <span class="file-name" :title="it.path">{{ it.name }}</span>
            <span class="file-size">{{ fmtSize(it.size) }}</span>
            <CheckCircle2 class="row-check" :size="14"/>
          </div>
          <div v-if="files.length>6" class="more-files">还有 {{ files.length - 6 }} 个文件</div>
        </div>

        <div class="rule-divider"></div>
        <div class="card-head rule-head">
          <div><span class="card-kicker">STEP 02</span>
            <h2>整理规则</h2></div>
        </div>
        <label class="form-label">分类方式</label>
        <div class="rule-options">
          <button
              v-for="opt in [{id:'type',label:'按文件类型'},{id:'date',label:'按修改日期'},{id:'custom',label:'自定义规则'}]"
              :key="opt.id" :class="{chosen:rule===opt.id}"
              @click="rule=opt.id as OrganizeSettings['rule'];preview=null">{{ opt.label }}
          </button>
        </div>
        <div v-if="rule==='type'" class="type-legend">
          <span v-for="c in ['图片','文档','表格','音视频','压缩包','其他']" :key="c" class="legend-chip">{{ c }}</span>
        </div>
        <div v-if="rule==='date'" class="input-wrap">
          <label>日期分组</label>
          <div class="rule-options compact">
            <button :class="{chosen:dateStyle==='year-month'}" @click="dateStyle='year-month';preview=null">年 / 月
            </button>
            <button :class="{chosen:dateStyle==='year-quarter'}" @click="dateStyle='year-quarter';preview=null">年 /
              季度
            </button>
          </div>
        </div>
        <div v-if="rule==='custom'" class="custom-rules">
          <div v-for="(r,i) in customRules" :key="i" class="custom-rule-row">
            <input v-model="r.contains" placeholder="文件名包含" @input="preview=null">
            <ArrowRight :size="15"/>
            <input v-model="r.folder" placeholder="归入文件夹" @input="preview=null">
            <button class="remove-rule" :disabled="busy" @click="removeRule(i)">
              <Minus :size="14"/>
            </button>
          </div>
          <button class="add-more" @click="addRule">
            <Plus :size="14"/>
            添加规则
          </button>
        </div>

        <label class="form-label">冲突策略</label>
        <div class="rule-options compact">
          <button v-for="opt in [{id:'number',label:'保留并编号'},{id:'skip',label:'跳过'},{id:'stop',label:'停止'}]"
                  :key="opt.id" :class="{chosen:conflict===opt.id}"
                  @click="conflict=opt.id as OrganizeSettings['conflict'];preview=null">{{ opt.label }}
          </button>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>安全模式已开启</b><small>默认复制到新目录，不覆盖原文件</small></span>
          <span class="toggle on"><i></i></span>
        </div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>整理预览</h2>
            <p>确认归类结果后再开始整理</p></div>
          <button class="refresh-button" :disabled="!files.length||busy" @click="generatePreview">
            <RotateCcw :size="15"/>
            生成预览
          </button>
        </div>

        <div v-if="!preview" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <ArrowRight :size="18"/>
            </div>
          </div>
          <b>设置规则后生成预览</b>
          <span>每个文件的归类结果都会在这里逐项展示</span>
          <div class="empty-steps"><span>① 选择文件夹</span><i></i><span>② 设置规则</span><i></i><span>③ 查看归类</span>
          </div>
        </div>
        <template v-else>
          <div class="organize-stats">
            <div><b>{{ preview.total }}</b><span>文件总数</span></div>
            <div><b>{{ preview.folders }}</b><span>分类数</span></div>
            <div :class="{warn:preview.conflicts}"><b>{{ preview.conflicts }}</b><span>冲突数</span></div>
            <div :class="{warn:preview.unclassified}"><b>{{ preview.unclassified }}</b><span>未归类</span></div>
          </div>
          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ preview.total - conflictCount }} 项可执行</span>
            <span v-if="conflictCount" class="collision-label"><AlertTriangle
                :size="14"/> {{ conflictCount }} 项冲突</span>
            <span class="preview-columns"><span>原文件</span><ArrowRight :size="14"/><span>目标位置</span></span>
          </div>
          <div class="preview-list">
            <div v-for="(it,i) in preview.items.slice(0,80)" :key="i" class="preview-row"
                 :class="{conflict:it.status==='conflict'}">
              <span class="preview-original" :title="it.name">{{ it.name }}</span>
              <ArrowRight :size="14" class="preview-arrow"/>
              <span class="preview-new" :title="it.targetRel">{{ it.targetRel }}</span>
              <AlertTriangle v-if="it.status==='conflict'" class="row-warning" :size="15"/>
              <CheckCircle2 v-else class="row-check" :size="15"/>
            </div>
            <div v-if="preview.items.length>80" class="more-files">当前展示前 80 个文件</div>
          </div>
          <div class="output-location">
            <div class="output-icon">
              <FolderOpen :size="17"/>
            </div>
            <div><small>输出位置</small><b :title="outputLabel">{{ outputLabel }}</b></div>
            <button @click="chooseOutput">更改目录</button>
          </div>
          <div v-if="conflictCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>检测到目标名称冲突，已按「{{ conflict === 'number' ? '保留并编号' : conflict === 'skip' ? '跳过' : '停止' }}」策略处理。</span>
          </div>
        </template>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin"
                                                         :size="16"/> 正在整理文件…</span><b>{{ store.progress.completed }}
            / {{ store.progress.total }}</b></div>
          <div class="progress-track"><i
              :style="{width:`${store.progress.total?store.progress.completed/store.progress.total*100:0}%`}"></i></div>
          <small>当前文件：{{ store.progress.current }}</small>
        </div>
        <div v-if="done&&result" class="done-banner">
          <CheckCircle2 :size="18"/>
          <div><b>整理已完成</b><small>{{ notice }}</small></div>
          <button @click="invoke('reveal_directory',{path:outputDir})">
            <ExternalLink :size="14"/>
            打开目录
          </button>
        </div>
        <div v-if="result&&result.reportPath" class="report-link">
          <FileText :size="14"/>
          已生成整理报告：{{ result.reportPath.split(/[\\/]/).pop() }}
        </div>
        <div v-if="scanErrors.length" class="error-list"><b>扫描提示</b><span v-for="(e,i) in scanErrors.slice(0,8)"
                                                                              :key="i">{{ e }}</span></div>

        <div class="preview-actions">
          <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
          <button v-if="files.length&&!busy" class="clear-button" @click="clear">清空</button>
          <button class="run-button" :disabled="!ready" @click="startTask">
            <LoaderCircle v-if="busy" class="spin" :size="16"/>
            <Play v-else :size="15" fill="currentColor"/>
            {{ busy ? '正在整理…' : '开始整理' }}<span
              v-if="!busy">{{ preview ? ` · ${preview.total} 个文件` : '' }}</span>
          </button>
        </div>
        <div v-if="notice&&!done&&!busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：处理结果会保存到单独目录，源文件保持不变。<span>遇到问题？<a>查看帮助</a></span></div>
  </div>
</template>
<style scoped>
.scan-options {
  display: flex;
  gap: 18px;
  margin: 12px 2px 4px
}

.scan-options label {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  color: var(--muted);
  cursor: pointer
}

.scan-options input {
  accent-color: var(--brand)
}

.type-legend {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 9px
}

.legend-chip {
  padding: 4px 9px;
  border-radius: 6px;
  background: var(--soft);
  color: var(--accent);
  font-size: 10px
}

.rule-options.compact button {
  flex: 1
}

.custom-rules {
  margin: 9px 0
}

.custom-rule-row {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: 7px
}

.custom-rule-row input {
  flex: 1;
  min-width: 0;
  height: 32px;
  padding: 0 9px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--surface);
  color: var(--ink);
  font-size: 11px
}

.custom-rule-row input:focus {
  outline: none;
  border-color: var(--accent)
}

.remove-rule {
  border: 0;
  background: transparent;
  color: var(--status-danger-fg);
  cursor: pointer;
  padding: 5px;
  display: grid;
  place-items: center
}

.organize-stats {
  display: grid;
  grid-template-columns:repeat(4, 1fr);
  gap: 9px;
  margin-bottom: 13px
}

.organize-stats > div {
  border: 1px solid var(--line);
  border-radius: 9px;
  padding: 10px;
  text-align: center
}

.organize-stats b {
  display: block;
  font-size: 18px;
  color: var(--ink)
}

.organize-stats span {
  font-size: 10px;
  color: var(--muted)
}

.organize-stats .warn b {
  color: var(--status-warning-fg)
}

.report-link {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 9px;
  font-size: 10px;
  color: var(--muted)
}
</style>
