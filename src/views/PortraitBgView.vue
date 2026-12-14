<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {cancelManagedTask, fetchTask, submitTask} from '../services/task';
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
  Maximize2,
  Palette,
  Plus,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Upload,
  UserRound,
  X,
} from 'lucide-vue-next';
import {
  type ImageProbe,
  type PortraitErrorItem,
  type PortraitEstimate,
  type PortraitResult,
  type PortraitSettings,
  TAURI_EVENTS,
} from '../types';

const items = ref<ImageProbe[]>([]);
const selected = ref(0);

const bgColor = ref('#ffffff');
const tolerance = ref(40);
const feather = ref(2);
const quality = ref(92);
const conflict = ref<'number' | 'skip'>('number');
const outputDir = ref('');

const busy = ref(false);
const done = ref(false);
const progress = ref({completed: 0, total: 0, current: ''});
const errors = ref<PortraitErrorItem[]>([]);
const result = ref<PortraitResult | null>(null);
const estimate = ref<PortraitEstimate | null>(null);
const estimating = ref(false);
const estimateError = ref('');
const zoom = ref<{ src: string; label: string } | null>(null);

let unlisten: (() => void) | null = null;
let unlistenResult: (() => void) | null = null;
let currentTaskId = '';
let estimateTimer: number | undefined;

const presets = [
  {label: '白底', value: '#ffffff'},
  {label: '蓝底', value: '#438edb'},
  {label: '红底', value: '#d8262c'},
];

const settings = computed<PortraitSettings>(() => ({
  background: bgColor.value,
  tolerance: tolerance.value,
  feather: feather.value,
  quality: quality.value,
  conflict: conflict.value,
}));
const currentItem = computed(() => items.value[selected.value] || null);
const badCount = computed(() => items.value.filter((i) => !!i.error).length);
const readyCount = computed(() => items.value.length - badCount.value);
const canRun = computed(() => readyCount.value > 0 && !!outputDir.value && !busy.value);
const ratioPct = computed(() => Math.round((estimate.value?.backgroundRatio ?? 0) * 100));
const bgWarn = computed(() => {
  const r = estimate.value?.backgroundRatio ?? -1;
  if (r < 0) return '';
  if (r < 0.05) return '未检测到明显的纯色背景，抠图效果可能不理想（可尝试调低容差或更换背景更纯净的照片）。';
  if (r > 0.95) return '背景占比过高，容差可能太大导致人物被误抠，建议调低容差。';
  return '';
});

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

function resetSettings() {
  bgColor.value = '#ffffff';
  tolerance.value = 40;
  feather.value = 2;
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
      estimate.value = await invoke<PortraitEstimate>('estimate_portrait', {
        file: item.path,
        settings: settings.value,
      });
    } catch (e) {
      estimate.value = null;
      estimateError.value = '无法预估，仍可继续处理';
    } finally {
      estimating.value = false;
    }
  }, 500);
}

watch([bgColor, tolerance, feather, quality, selected], refreshEstimate);

async function run() {
  if (!canRun.value) return;
  busy.value = true;
  done.value = false;
  result.value = null;
  errors.value = [];
  currentTaskId = `portrait-${Date.now()}`;
  progress.value = {completed: 0, total: items.value.length, current: ''};
  if (unlisten) unlisten();
  if (unlistenResult) unlistenResult();
  unlisten = await listen<any>(TAURI_EVENTS.TASK_PROGRESS, (e) => {
    if (e.payload?.taskId !== currentTaskId) return;
    progress.value = {
      completed: e.payload.completed,
      total: e.payload.total,
      current: e.payload.current,
    };
  });
  // 只认任务中心发的 managed 结果
  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async (e) => {
    if (e.payload?.taskId !== currentTaskId || !e.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    result.value = {
      taskId: currentTaskId,
      outputDir: task?.outputDir ?? outputDir.value,
      total: task?.total ?? 0,
      succeeded: task?.succeeded ?? 0,
      failed: task?.failed ?? 0,
      skipped: task?.skipped ?? 0,
      errors: [],
      outputs: [],
    } as PortraitResult;
    busy.value = false;
    done.value = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
    if (unlistenResult) {
      unlistenResult();
      unlistenResult = null;
    }
  });
  try {
    await submitTask({
      toolId: 'image-portrait-bg',
      inputs: items.value.map((i) => i.path),
      outputDir: outputDir.value,
      taskId: currentTaskId,
      options: {...settings.value},
    });
  } catch (e) {
    errors.value = [{file: '', code: 'UNKNOWN', message: String(e)}];
    busy.value = false;
    done.value = true;
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
    if (unlistenResult) {
      unlistenResult();
      unlistenResult = null;
    }
  }
}

async function cancel() {
  if (currentTaskId) await cancelManagedTask(currentTaskId);
}

onBeforeUnmount(() => {
  window.clearTimeout(estimateTimer);
  if (unlisten) unlisten();
  if (unlistenResult) unlistenResult();
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>图片工具</span>
          <ChevronRight :size="14"/>
          <b>证件照换背景</b></div>
        <h1>证件照换背景</h1>
        <p>AI 自动抠出人像并换成白/蓝/红底，纯本地离线运行。</p>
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
            <p>选择证件照，源文件不会被修改</p></div>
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
            <span class="file-size">{{ it.format.toUpperCase() }} · {{ it.width }}×{{ it.height }}</span>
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
            <h2>换背景设置</h2></div>
        </div>

        <label class="form-label">背景颜色</label>
        <div class="bg-presets">
          <button v-for="p in presets" :key="p.value" class="bg-preset"
                  :class="{chosen:bgColor.toLowerCase()===p.value}" @click="bgColor=p.value">
            <span class="swatch" :style="{background:p.value}"></span>{{ p.label }}
          </button>
          <label class="bg-custom" :class="{chosen:!presets.some(p=>p.value===bgColor.toLowerCase())}">
            <input type="color" v-model="bgColor"/>
            <Palette :size="14"/>
            自定义
          </label>
        </div>

        <button class="reset-adjust" @click="resetSettings">
          <RotateCcw :size="14"/>
          恢复默认参数
        </button>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>本地 AI 抠图</b><small>MODNet 人像分割，离线运行、不上传；可保留发丝边缘</small></span>
        </div>
        <div class="meta-note">采用 MODNet 人像分割模型本地推理；模型已随安装包提供，首次使用加载模型需稍等几秒。</div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>预览与输出</h2>
            <p>确认换背景效果后再批量处理</p></div>
          <button class="refresh-button" :disabled="!currentItem || busy" @click="refreshEstimate">
            <RotateCcw :size="15"/>
            更新预览
          </button>
        </div>

        <div v-if="!items.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <UserRound :size="18"/>
            </div>
          </div>
          <b>添加证件照后查看换背景预览</b>
          <span>这里会显示原图与换背景后的对比</span>
        </div>

        <template v-else>
          <div class="compare-box">
            <div class="compare-col">
              <span class="compare-label">原图</span>
              <div class="compare-image zoomable">
                <img v-if="currentItem?.thumbnail" :src="currentItem.thumbnail" alt="" title="点击放大"
                     @click="zoom = { src: currentItem?.thumbnail || '', label: '原图' }"/>
              </div>
              <b>{{ currentItem?.width }}×{{ currentItem?.height }}</b>
              <small>{{ currentItem?.format.toUpperCase() }} · {{ fmtBytes(currentItem?.bytes || 0) }}</small>
            </div>
            <ChevronRight :size="18" class="compare-arrow"/>
            <div class="compare-col">
              <span class="compare-label">换背景后（样例）</span>
              <div class="compare-image zoomable">
                <img v-if="estimate?.preview" :src="estimate.preview" alt="" title="点击放大"
                     @click="zoom = { src: estimate?.preview || '', label: '换背景后预览' }"/>
              </div>
              <b v-if="estimate">{{ estimate.width }}×{{ estimate.height }}</b>
              <b v-else>—</b>
              <small v-if="estimate">{{ fmtBytes(estimate.bytes) }}</small>
              <small v-else>{{ estimating ? '计算中…' : '无法预估' }}</small>
            </div>
          </div>
          <small class="zoom-tip">
            <Maximize2 :size="12"/>
            点击预览图可放大查看完整效果</small>

          <div v-if="estimate" class="detect-row">
            <span class="detect-item"><span class="swatch" :style="{background:estimate.detectedBg}"></span>检测背景色 {{ estimate.detectedBg }}</span>
            <span class="detect-item">背景占比 {{ ratioPct }}%</span>
          </div>

          <div v-if="bgWarn" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ bgWarn }}</span></div>
          <div v-if="estimateError" class="warning-banner soft">
            <Info :size="15"/>
            <span>{{ estimateError }}</span></div>
          <div v-if="badCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ badCount }} 张图片无法读取，将跳过不处理。</span></div>

          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ readyCount }} 张将换背景</span>
            <span v-if="badCount" class="muted-count">{{ badCount }} 张错误</span>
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

          <div class="input-wrap">
            <label>输出质量 <b class="inline-value">{{ quality }}</b></label>
            <input v-model.number="quality" type="range" min="60" max="100" class="range"/>
            <small class="hint">仅影响 JPEG / WebP 重新编码质量，PNG 无损</small>
          </div>

          <div v-if="busy" class="progress-box">
            <div class="progress-head"><span><LoaderCircle :size="15"
                                                           class="spin"/> 正在处理 {{ progress.completed }}/{{ progress.total }}</span><b>{{ progress.current }}</b>
            </div>
            <div class="progress-track"><i
                :style="{width:`${progress.total?progress.completed/progress.total*100:0}%`}"></i></div>
            <button class="cancel-run" @click="cancel">取消（已完成项保留）</button>
          </div>

          <div v-if="done && result" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>处理完成</b><small>成功 {{ result.succeeded }} · 失败 {{ result.failed }} · 跳过
              {{ result.skipped }}</small></div>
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
          <button class="primary" :disabled="!canRun" @click="run">
            <template v-if="busy">
              <LoaderCircle :size="16" class="spin"/>
              处理中…
            </template>
            <template v-else>
              <UserRound :size="16"/>
              开始换背景（{{ readyCount }}）
            </template>
          </button>
        </div>
      </section>
    </div>

    <div v-if="zoom" class="zoom-shade" @click.self="zoom = null">
      <div class="zoom-panel">
        <div class="zoom-head">
          <b>{{ zoom.label }}</b>
          <button title="关闭" @click="zoom = null">
            <X :size="18"/>
          </button>
        </div>
        <img :src="zoom.src" alt=""/>
        <small>点击空白处或右上角 × 关闭</small>
      </div>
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

.image-row.active {
  outline: none;
  background: var(--soft, #eaf2ff)
}

.image-row.bad {
  opacity: .6
}

.thumb {
  width: 34px;
  height: 34px;
  object-fit: cover;
  border-radius: 6px;
  background: #e8ecf5;
  flex: 0 0 auto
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
  color: #e05a5a;
  background: transparent;
  transition: all .15s
}

.image-remove:hover:not(:disabled) {
  color: #c53535;
  background: rgba(224, 90, 90, .1);
  border-radius: 6px
}

.image-remove:disabled {
  opacity: .4;
  cursor: not-allowed
}

.inline-value {
  color: var(--accent, #6d8cff);
  margin-left: 4px
}

.range {
  width: 100%;
  accent-color: var(--accent, #6d8cff)
}

.hint {
  font-size: 11px;
  opacity: .65;
  line-height: 1.5;
  display: block;
  margin-top: 4px
}

/* 背景色预设 */
.bg-presets {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 6px
}

.bg-preset {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 12px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 8px;
  background: var(--surface, #fff);
  color: var(--ink, #23304a);
  font-size: 12px;
  cursor: pointer
}

.bg-preset:hover {
  border-color: var(--accent, #6d8cff)
}

.bg-preset.chosen {
  border-color: var(--accent, #6d8cff);
  background: var(--soft, #eaf2ff);
  color: var(--accent, #6d8cff)
}

.bg-custom {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 8px;
  background: var(--surface, #fff);
  color: var(--ink, #23304a);
  font-size: 12px;
  cursor: pointer
}

.bg-custom.chosen {
  border-color: var(--accent, #6d8cff);
  background: var(--soft, #eaf2ff)
}

.bg-custom input[type=color] {
  width: 30px;
  height: 24px;
  padding: 1px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 6px;
  background: transparent
}

.swatch {
  display: inline-block;
  width: 16px;
  height: 16px;
  border-radius: 4px;
  border: 1px solid rgba(0, 0, 0, .15);
  flex: 0 0 auto
}

.reset-adjust {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11px;
  padding: 5px 10px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 7px;
  background: transparent;
  cursor: pointer;
  margin-top: 12px
}

.meta-note {
  font-size: 11px;
  opacity: .7;
  margin-top: 10px;
  line-height: 1.5
}

.detect-row {
  display: flex;
  gap: 16px;
  flex-wrap: wrap;
  font-size: 11px;
  color: var(--muted, #889);
  margin: -2px 0 10px
}

.detect-item {
  display: inline-flex;
  align-items: center;
  gap: 6px
}

.compare-box {
  display: grid;
  grid-template-columns:1fr auto 1fr;
  gap: 10px;
  align-items: center;
  padding: 14px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 12px;
  margin-bottom: 10px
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
  height: 170px;
  border-radius: 9px;
  background: repeating-conic-gradient(#edf0f6 0% 25%, #fff 0% 50%) 50%/16px 16px;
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

.compare-image.zoomable img {
  cursor: zoom-in;
  transition: transform .15s
}

.compare-image.zoomable:hover img {
  transform: scale(1.03)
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

.zoom-tip {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  font-size: 11px;
  opacity: .6;
  margin: -2px 0 10px
}

.muted-count {
  opacity: .6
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

.cancel-run {
  margin-top: 8px;
  font-size: 11px;
  padding: 5px 10px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 7px;
  background: transparent;
  cursor: pointer
}

.primary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 9px 16px;
  border: 0;
  border-radius: 9px;
  background: var(--accent, #3478f6);
  color: #fff;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  transition: all .15s
}

.primary:hover:not(:disabled) {
  filter: brightness(1.05)
}

.primary:disabled {
  opacity: .5;
  cursor: not-allowed
}

.zoom-shade {
  position: fixed;
  inset: 0;
  background: rgba(20, 26, 38, .72);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 200;
  padding: 24px
}

.zoom-panel {
  background: var(--surface, #fff);
  border-radius: 14px;
  max-width: min(92vw, 1100px);
  max-height: 90vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  box-shadow: 0 24px 60px rgba(0, 0, 0, .35)
}

.zoom-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 16px;
  border-bottom: 1px solid var(--border, #dde3ef)
}

.zoom-head b {
  font-size: 14px
}

.zoom-head button {
  border: 0;
  background: transparent;
  cursor: pointer;
  color: var(--muted, #889);
  padding: 4px;
  border-radius: 6px;
  display: grid;
  place-items: center
}

.zoom-head button:hover {
  background: var(--soft, #eaf2ff)
}

.zoom-panel img {
  max-width: 100%;
  max-height: calc(90vh - 92px);
  object-fit: contain;
  display: block;
  margin: 0 auto;
  background: repeating-conic-gradient(#edf0f6 0% 25%, #fff 0% 50%) 50%/16px 16px
}

.zoom-panel small {
  text-align: center;
  padding: 8px;
  font-size: 11px;
  opacity: .6
}

@media (max-width: 900px) {
  .compress-grid {
    grid-template-columns:1fr
  }
}
</style>
