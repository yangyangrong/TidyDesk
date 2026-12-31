<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  ExternalLink,
  FolderOpen,
  Image as ImageIcon,
  Info,
  LoaderCircle,
  Play,
  Plus,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Upload,
} from 'lucide-vue-next';
import {
  type CompressErrorItem,
  type CompressEstimate,
  type CompressResult,
  type CompressSettings,
  type ImageProbe,
  type Task,
  type TaskRequest,
  type TaskResult,
  TAURI_EVENTS,
} from '../types';

const items = ref<ImageProbe[]>([]);
const selected = ref(0);
const quality = ref(82);
const maxWidth = ref<number | null>(null);
const maxHeight = ref<number | null>(null);
const outputFormat = ref<'keep' | 'webp'>('keep');
const background = ref('#ffffff');
const conflict = ref<'number' | 'skip'>('number');
const outputDir = ref('');
const busy = ref(false);
const done = ref(false);
const progress = ref({completed: 0, total: 0, current: ''});
const errors = ref<CompressErrorItem[]>([]);
const result = ref<CompressResult | null>(null);
const estimate = ref<CompressEstimate | null>(null);
const estimating = ref(false);
const estimateError = ref('');

let unlisten: (() => void) | null = null;
let currentTaskId = '';
let estimateTimer: number | undefined;

const settings = computed<CompressSettings>(() => ({
  quality: quality.value,
  maxWidth: maxWidth.value || null,
  maxHeight: maxHeight.value || null,
  outputFormat: outputFormat.value,
  background: background.value,
  conflict: conflict.value,
}));
const currentItem = computed(() => items.value[selected.value] || null);
const badCount = computed(() => items.value.filter((i) => !!i.error).length);
const readyCount = computed(() => items.value.length - badCount.value);
const totalOriginal = computed(() => items.value.reduce((s, i) => s + i.bytes, 0));
const estimatedTotal = computed(() => {
  if (!estimate.value || !currentItem.value || !currentItem.value.bytes) return null;
  const ratio = estimate.value.bytes / currentItem.value.bytes;
  return Math.round(totalOriginal.value * ratio);
});
const savedRatio = computed(() => {
  if (estimatedTotal.value === null || !totalOriginal.value) return null;
  return Math.round((1 - estimatedTotal.value / totalOriginal.value) * 100);
});
const isPng = computed(() => currentItem.value?.format === 'png');

function fmtBytes(n: number): string {
  if (!n) return '0 B';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

async function addFiles() {
  const picked = await open({
    multiple: true,
    filters: [{name: '图片', extensions: ['jpg', 'jpeg', 'png', 'webp']}],
  });
  if (!picked) return;
  const paths = (Array.isArray(picked) ? picked : [picked]).map(String);
  const unique = [...new Set([...items.value.map((i) => i.path), ...paths])];
  const probed = await invoke<ImageProbe[]>('probe_images', {req: {files: unique}});
  items.value = probed;
  selected.value = 0;
  done.value = false;
  result.value = null;
  errors.value = [];
  if (!outputDir.value && probed.length) {
    const first = probed[0].path;
    const cut = Math.max(first.lastIndexOf('/'), first.lastIndexOf('\\'));
    outputDir.value = `${first.slice(0, cut)}/TidyDesk 输出`;
  }
  refreshEstimate();
}

function removeItem(index: number) {
  if (busy.value) return;
  items.value.splice(index, 1);
  if (selected.value >= items.value.length) selected.value = Math.max(0, items.value.length - 1);
  done.value = false;
  result.value = null;
  refreshEstimate();
}

async function chooseOutput() {
  const picked = await open({directory: true});
  if (picked) outputDir.value = String(picked);
}

function refreshEstimate() {
  window.clearTimeout(estimateTimer);
  estimateTimer = window.setTimeout(async () => {
    const item = currentItem.value;
    if (!item || item.error) {
      estimate.value = null;
      return;
    }
    estimating.value = true;
    estimateError.value = '';
    try {
      estimate.value = await invoke<CompressEstimate>('estimate_compress', {
        file: item.path,
        settings: settings.value,
      });
    } catch (e) {
      estimate.value = null;
      estimateError.value = '无法预估，仍可继续处理';
    } finally {
      estimating.value = false;
    }
  }, 220);
}

watch([quality, maxWidth, maxHeight, outputFormat, background, selected], refreshEstimate);

async function run() {
  if (!items.value.length || !outputDir.value || busy.value) return;
  busy.value = true;
  done.value = false;
  result.value = null;
  errors.value = [];
  currentTaskId = `compress-${Date.now()}`;
  progress.value = {completed: 0, total: items.value.length, current: ''};
  if (unlisten) unlisten();
  unlisten = await listen<any>(TAURI_EVENTS.TASK_PROGRESS, (e) => {
    if (e.payload?.taskId !== currentTaskId) return;
    progress.value = {
      completed: e.payload.completed,
      total: e.payload.total,
      current: e.payload.current,
    };
  });
  try {
    let resolveResult!: (result: TaskResult) => void;
    const resultPromise = new Promise<TaskResult>(resolve => {
      resolveResult = resolve;
    });
    unlisten = await listen<TaskResult>(TAURI_EVENTS.TASK_RESULT, event => {
      if (event.payload.taskId === currentTaskId && (event.payload as any).managed) {
        resolveResult(event.payload);
        unlisten?.();
        unlisten = null;
      }
    });
    const req: TaskRequest = {
      toolId: 'image-compress',
      inputs: items.value.map(i => i.path),
      outputDir: outputDir.value,
      options: {...settings.value},
      taskId: currentTaskId
    };
    await invoke<Task>('submit_task', {req});
    const eventResult = await resultPromise;
    const detail = await invoke<{ task: Task } | null>('get_task', {taskId: currentTaskId});
    const failed = eventResult.failed.map(e => ({file: e.file || '', code: e.code, message: e.message}));
    result.value = {
      taskId: currentTaskId,
      outputDir: outputDir.value,
      total: detail?.task.total ?? items.value.length,
      succeeded: detail?.task.succeeded ?? 0,
      failed: detail?.task.failed ?? failed.length,
      skipped: detail?.task.skipped ?? 0,
      savedBytes: eventResult.metrics?.savedBytes ?? 0,
      errors: failed,
      outputs: eventResult.outputs
    };
    errors.value = failed;
  } catch (e) {
    errors.value = [{file: '', code: 'UNKNOWN', message: String(e)}];
  } finally {
    busy.value = false;
    done.value = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  }
}

async function cancel() {
  if (currentTaskId) await invoke('cancel_managed_task', {taskId: currentTaskId});
}

onBeforeUnmount(() => {
  window.clearTimeout(estimateTimer);
  if (unlisten) unlisten();
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>图片工具</span>
          <ChevronRight :size="14"/>
          <b>图片压缩</b></div>
        <h1>图片压缩</h1>
        <p>批量缩小图片体积，原图保持不变。支持 JPEG、PNG 与 WebP。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="compress-grid">
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">STEP 01</span>
            <h2>添加图片</h2>
            <p>选择要压缩的图片，源文件不会被修改</p></div>
          <span class="count-tag"><ImageIcon :size="14"/> {{ items.length }} 张</span>
        </div>
        <div class="drop-zone" @click="addFiles">
          <div class="upload-art">
            <Upload :size="24"/>
          </div>
          <b>点击选择图片</b>
          <span>支持多选 · JPG / PNG / WebP</span>
          <button class="select-files" @click.stop="addFiles">
            <FolderOpen :size="16"/>
            选择图片
          </button>
          <small>原文件不会被修改</small>
        </div>

        <div v-if="items.length" class="file-list">
          <div v-for="(it,i) in items" :key="it.path" class="file-row image-row"
               :class="{active:i===selected,bad:!!it.error}" @click="selected=i">
            <img v-if="it.thumbnail" :src="it.thumbnail" class="thumb" alt=""/>
            <span v-else class="file-type"><ImageIcon :size="17"/></span>
            <span class="file-name" :title="it.path">{{ it.name }}</span>
            <span class="file-size">{{ it.width }}×{{ it.height }} · {{ fmtBytes(it.bytes) }}</span>
            <AlertTriangle v-if="it.error" :size="14" class="row-warning" :title="it.error"/>
            <button class="remove-file image-remove" :disabled="busy" title="移除这张图片（不删除源文件）"
                    @click.stop="removeItem(i)">
              <Trash2 :size="14"/>
            </button>
          </div>
          <button class="add-more" :disabled="busy" @click="addFiles">
            <Plus :size="14"/>
            添加更多图片
          </button>
        </div>

        <div class="rule-divider"></div>
        <div class="card-head rule-head">
          <div><span class="card-kicker">STEP 02</span>
            <h2>压缩选项</h2></div>
        </div>

        <div class="input-wrap">
          <label>压缩质量 <b class="inline-value">{{ quality }}</b></label>
          <input v-model.number="quality" type="range" min="1" max="100" class="range"/>
          <small class="hint">JPEG / WebP 生效；PNG 为无损格式，质量不适用</small>
        </div>

        <div class="two-fields">
          <div class="input-wrap">
            <label>最大宽度（像素）</label>
            <input v-model.number="maxWidth" type="number" min="1" placeholder="保持原尺寸"/>
          </div>
          <div class="input-wrap">
            <label>最大高度（像素）</label>
            <input v-model.number="maxHeight" type="number" min="1" placeholder="保持原尺寸"/>
          </div>
        </div>

        <label class="form-label">输出格式</label>
        <div class="rule-options">
          <button :class="{chosen:outputFormat==='keep'}" @click="outputFormat='keep'">保持原格式</button>
          <button :class="{chosen:outputFormat==='webp'}" @click="outputFormat='webp'">转为 WebP</button>
        </div>

        <div class="input-wrap color-row">
          <label>透明背景填充色</label>
          <input v-model="background" type="color"/>
          <small class="hint">仅 JPEG 输出时填充透明区域；WebP 保留透明</small>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>安全输出已开启</b><small>写入独立目录，同名自动编号，绝不覆盖</small></span>
        </div>
        <div class="meta-note">EXIF：自动校正照片方向；首版不写回 EXIF 元数据。</div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>预览与输出</h2>
            <p>确认效果后再批量处理</p></div>
          <button class="refresh-button" :disabled="!currentItem || busy" @click="refreshEstimate">
            <RotateCcw :size="15"/>
            更新预览
          </button>
        </div>

        <div v-if="!items.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <ImageIcon :size="18"/>
            </div>
          </div>
          <b>添加图片后查看压缩预览</b>
          <span>这里会显示原图与压缩后样例的对比</span>
        </div>

        <template v-else>
          <div class="compare-box">
            <div class="compare-col">
              <span class="compare-label">原图</span>
              <div class="compare-image"><img v-if="currentItem?.thumbnail" :src="currentItem.thumbnail" alt=""/></div>
              <b>{{ currentItem?.width }}×{{ currentItem?.height }}</b>
              <small>{{ fmtBytes(currentItem?.bytes || 0) }}</small>
            </div>
            <ChevronRight :size="18" class="compare-arrow"/>
            <div class="compare-col">
              <span class="compare-label">压缩后（估算）</span>
              <div class="compare-image"><img v-if="estimate?.preview" :src="estimate.preview" alt=""/></div>
              <b v-if="estimate">{{ estimate.width }}×{{ estimate.height }}</b>
              <b v-else>—</b>
              <small v-if="estimate">{{ fmtBytes(estimate.bytes) }}</small>
              <small v-else>{{ estimating ? '计算中…' : '无法预估' }}</small>
            </div>
          </div>
          <div v-if="isPng" class="warning-banner soft">
            <AlertTriangle :size="15"/>
            <span>PNG 为无损格式，质量设置不适用；设置最大宽高可有效减小体积。</span></div>
          <div v-if="estimateError" class="warning-banner soft">
            <Info :size="15"/>
            <span>{{ estimateError }}</span></div>
          <div v-if="badCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ badCount }} 张图片无法读取，将跳过不处理。</span></div>

          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ readyCount }} 张可执行</span>
            <span v-if="savedRatio!==null" class="saving-label">预计节省 {{ savedRatio }}%</span>
            <span v-else
                  class="saving-label muted">{{ fmtBytes(totalOriginal) }} → {{ estimateError ? '未知' : '计算中' }}</span>
          </div>

          <div class="output-location">
            <div class="output-icon">
              <FolderOpen :size="17"/>
            </div>
            <div><small>输出目录</small><b :title="outputDir">{{ outputDir || '未选择' }}</b></div>
            <button @click="chooseOutput">更改目录</button>
          </div>

          <div class="conflict-row">
            <span class="form-label">同名文件</span>
            <div class="rule-options compact">
              <button :class="{chosen:conflict==='number'}" @click="conflict='number'">自动编号</button>
              <button :class="{chosen:conflict==='skip'}" @click="conflict='skip'">跳过</button>
            </div>
          </div>

          <div v-if="busy" class="progress-box">
            <div class="progress-head"><span><LoaderCircle :size="15"
                                                           class="spin"/> 正在压缩 {{ progress.completed }}/{{ progress.total }}</span><b>{{ progress.current }}</b>
            </div>
            <div class="progress-track"><i
                :style="{width:`${progress.total?progress.completed/progress.total*100:0}%`}"></i></div>
            <button class="cancel-run" @click="cancel">取消（已完成项保留）</button>
          </div>

          <div v-if="done && result" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>处理完成</b><small>成功 {{ result.succeeded }} · 失败 {{ result.failed }} · 跳过
              {{ result.skipped }} · {{ result.savedBytes >= 0 ? '节省' : '增加' }}
              {{ fmtBytes(Math.abs(result.savedBytes)) }}</small></div>
            <button @click="invoke('reveal_directory',{path:result.outputDir})">
              <ExternalLink :size="14"/>
              打开目录
            </button>
          </div>
          <div v-if="errors.length" class="error-list"><b>未完成项目</b><span v-for="(e,i) in errors"
                                                                              :key="i">{{ e.file }}：{{ e.message }}</span>
          </div>
        </template>

        <div class="preview-actions">
          <span class="privacy-hint"><ShieldCheck :size="14"/> 图片只在本机处理，不会上传到任何服务器</span>
          <button class="primary" :disabled="!readyCount || !outputDir || busy" @click="run">
            <template v-if="busy">
              <LoaderCircle :size="16" class="spin"/>
              压缩中…
            </template>
            <template v-else>
              <Play :size="16"/>
              开始压缩（{{ readyCount }}）
            </template>
          </button>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.compress-grid {
  display: grid;
  grid-template-columns:minmax(320px, 1fr) minmax(360px, 1.1fr);
  gap: 18px;
  align-items: start
}

.image-row {
  height: 44px;
  padding: 4px 0;
  box-sizing: border-box;
  cursor: pointer
}

.image-remove {
  margin-left: auto;
  margin-right: 8px;
  flex: 0 0 auto;
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  padding: 0;
  border: 0;
  color: var(--status-danger-fg);
  background: transparent;
  transition: all .15s
}

.image-remove:hover:not(:disabled) {
  color: var(--status-danger-fg);
  background: rgba(224, 90, 90, .1);
  border-radius: 6px
}

.image-remove:disabled {
  opacity: .4;
  cursor: not-allowed
}

.image-row.active {
  outline: none;
  background: var(--soft)
}

.image-row.bad {
  opacity: .6
}

.thumb {
  width: 34px;
  height: 34px;
  object-fit: cover;
  border-radius: 6px;
  background: var(--bg-subtle);
  flex: 0 0 auto
}

.inline-value {
  color: var(--accent);
  margin-left: 4px
}

.range {
  width: 100%;
  accent-color: var(--accent)
}

.hint {
  font-size: 11px;
  opacity: .65;
  line-height: 1.5;
  display: block;
  margin-top: 4px
}

.two-fields {
  display: grid;
  grid-template-columns:1fr 1fr;
  gap: 10px
}

.color-row input[type=color] {
  width: 46px;
  height: 32px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: transparent
}

.meta-note {
  font-size: 11px;
  opacity: .7;
  margin-top: 10px;
  line-height: 1.5
}

.compare-box {
  display: grid;
  grid-template-columns:1fr auto 1fr;
  gap: 10px;
  align-items: center;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  margin-bottom: 12px
}

.compare-col {
  text-align: center;
  min-width: 0
}

.compare-label {
  font-size: 11px;
  opacity: .7;
  display: block;
  margin-bottom: 6px
}

.compare-image {
  height: 120px;
  border-radius: 9px;
  background: repeating-conic-gradient(var(--bg-subtle) 0% 25%, var(--surface) 0% 50%) 50%/16px 16px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  margin-bottom: 8px
}

.compare-image img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain
}

.compare-col b {
  display: block;
  font-size: 12px
}

.compare-col small {
  display: block;
  font-size: 11px;
  opacity: .65
}

.compare-arrow {
  opacity: .45
}

.saving-label {
  color: var(--accent);
  font-weight: 600
}

.saving-label.muted {
  opacity: .6;
  font-weight: 400
}

.warning-banner.soft {
  background: rgba(120, 140, 190, .1);
  border-color: transparent
}

.conflict-row {
  margin: 10px 0
}

.conflict-row .form-label {
  display: block;
  margin-bottom: 6px
}

.rule-options.compact button {
  padding: 6px 12px;
  font-size: 12px
}

@media (max-width: 900px) {
  .compress-grid {
    grid-template-columns:1fr
  }
}
</style>
