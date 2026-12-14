<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {cancelManagedTask, fetchTask, submitTask} from '../services/task';
import {listen} from '@tauri-apps/api/event';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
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
  SlidersHorizontal,
  Trash2,
  Upload,
} from 'lucide-vue-next';
import {
  type ConvertErrorItem,
  type ConvertEstimate,
  type ConvertResult,
  type ConvertSettings,
  type ImageProbe,
  TAURI_EVENTS,
} from '../types';

const items = ref<ImageProbe[]>([]);
const selected = ref(0);
const targetFormat = ref<'png' | 'jpeg' | 'webp'>('png');
const quality = ref(82);
const background = ref('#ffffff');
const naming = ref<'keep' | 'suffix'>('keep');
const conflict = ref<'number' | 'skip'>('number');
const outputDir = ref('');
const showAdjust = ref(false);
const brightness = ref(0);
const contrast = ref(1);
const saturation = ref(1);

const busy = ref(false);
const done = ref(false);
const progress = ref({completed: 0, total: 0, current: ''});
const errors = ref<ConvertErrorItem[]>([]);
const result = ref<ConvertResult | null>(null);
const estimate = ref<ConvertEstimate | null>(null);
const estimating = ref(false);
const estimateError = ref('');

let unlisten: (() => void) | null = null;
let unlistenResult: (() => void) | null = null;
let currentTaskId = '';
let estimateTimer: number | undefined;

const settings = computed<ConvertSettings>(() => ({
  targetFormat: targetFormat.value,
  quality: quality.value,
  background: background.value,
  naming: naming.value,
  conflict: conflict.value,
  adjust: showAdjust.value,
  brightness: brightness.value,
  contrast: contrast.value,
  saturation: saturation.value,
}));
const currentItem = computed(() => items.value[selected.value] || null);
const badCount = computed(() => items.value.filter((i) => !!i.error).length);
const readyCount = computed(() => items.value.length - badCount.value);
const qualityApplies = computed(() => targetFormat.value !== 'png');
const needBackground = computed(
    () => targetFormat.value === 'jpeg' && !!estimate.value?.hasAlpha
);
const sameFormatCount = computed(
    () => items.value.filter((i) => !i.error && i.format === targetFormat.value && !showAdjust.value).length
);
const willConvertCount = computed(() => Math.max(0, readyCount.value - sameFormatCount.value));
const adjustActive = computed(
    () => showAdjust.value && (brightness.value !== 0 || contrast.value !== 1 || saturation.value !== 1)
);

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

function resetAdjust() {
  brightness.value = 0;
  contrast.value = 1;
  saturation.value = 1;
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
      estimate.value = await invoke<ConvertEstimate>('estimate_convert', {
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

watch(
    [targetFormat, quality, background, naming, showAdjust, brightness, contrast, saturation, selected],
    refreshEstimate
);

async function run() {
  if (!willConvertCount.value || !outputDir.value || busy.value) return;
  busy.value = true;
  done.value = false;
  result.value = null;
  errors.value = [];
  currentTaskId = `convert-${Date.now()}`;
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
  // 只认任务中心发的 managed 结果，避免工具自身事件与入库状态竞态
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
    } as ConvertResult;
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
      toolId: 'image-convert',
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
          <b>图片格式转换</b></div>
        <h1>图片格式转换</h1>
        <p>批量转换为 PNG、JPEG 或 WebP，可选颜色调整。原图保持不变。</p>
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
            <p>选择要转换的图片，源文件不会被修改</p></div>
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
            <span class="fmt-tag">{{ it.format }}</span>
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
            <h2>转换选项</h2></div>
        </div>

        <label class="form-label">目标格式</label>
        <div class="rule-options three">
          <button :class="{chosen:targetFormat==='png'}" @click="targetFormat='png'">PNG</button>
          <button :class="{chosen:targetFormat==='jpeg'}" @click="targetFormat='jpeg'">JPEG</button>
          <button :class="{chosen:targetFormat==='webp'}" @click="targetFormat='webp'">WebP</button>
        </div>

        <div v-if="qualityApplies" class="input-wrap">
          <label>转换质量 <b class="inline-value">{{ quality }}</b></label>
          <input v-model.number="quality" type="range" min="1" max="100" class="range"/>
          <small class="hint">{{ targetFormat === 'jpeg' ? 'JPEG' : 'WebP' }} 质量；数值越高体积越大</small>
        </div>

        <div v-if="needBackground" class="input-wrap color-row">
          <label>透明背景填充色</label>
          <input v-model="background" type="color"/>
          <small class="hint warn-hint">JPEG 不支持透明，透明区域将填充此颜色</small>
        </div>

        <div class="adjust-block">
          <button class="adjust-toggle" @click="showAdjust=!showAdjust">
            <SlidersHorizontal :size="15"/>
            <span>颜色调整</span>
            <span v-if="adjustActive" class="adjust-on">已调整</span>
            <ChevronDown :size="15" class="adjust-chevron" :class="{open:showAdjust}"/>
          </button>
          <div v-if="showAdjust" class="adjust-body">
            <div class="input-wrap">
              <label>亮度 <b class="inline-value">{{ brightness }}</b></label>
              <input v-model.number="brightness" type="range" min="-100" max="100" class="range"/>
            </div>
            <div class="input-wrap">
              <label>对比度 <b class="inline-value">{{ contrast.toFixed(2) }}</b></label>
              <input v-model.number="contrast" type="range" min="0.5" max="2" step="0.01" class="range"/>
            </div>
            <div class="input-wrap">
              <label>饱和度 <b class="inline-value">{{ saturation.toFixed(2) }}</b></label>
              <input v-model.number="saturation" type="range" min="0" max="2" step="0.01" class="range"/>
            </div>
            <button class="reset-adjust" @click="resetAdjust">
              <RotateCcw :size="14"/>
              重置为默认值
            </button>
            <small class="hint">默认不改变原图；调整后右侧实时预览效果</small>
          </div>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>安全输出已开启</b><small>写入独立目录，同名自动编号，绝不覆盖</small></span>
        </div>
        <div class="meta-note">仅重新编码像素，不写回 EXIF / 方向元数据；扩展名统一小写。</div>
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
          <b>添加图片后查看转换预览</b>
          <span>这里会显示原图与转换后样例的对比</span>
        </div>

        <template v-else>
          <div class="compare-box">
            <div class="compare-col">
              <span class="compare-label">原图</span>
              <div class="compare-image"><img v-if="currentItem?.thumbnail" :src="currentItem.thumbnail" alt=""/></div>
              <b>{{ currentItem?.width }}×{{ currentItem?.height }}</b>
              <small>{{ currentItem?.format.toUpperCase() }} · {{ fmtBytes(currentItem?.bytes || 0) }}</small>
            </div>
            <ChevronRight :size="18" class="compare-arrow"/>
            <div class="compare-col">
              <span class="compare-label">转换后（样例）</span>
              <div class="compare-image"><img v-if="estimate?.preview" :src="estimate.preview" alt=""/></div>
              <b v-if="estimate">{{ estimate.width }}×{{ estimate.height }}</b>
              <b v-else>—</b>
              <small v-if="estimate">{{ targetFormat.toUpperCase() }} · {{ fmtBytes(estimate.bytes) }}</small>
              <small v-else>{{ estimating ? '计算中…' : '无法预估' }}</small>
            </div>
          </div>

          <div v-if="estimate?.sameFormat" class="warning-banner soft">
            <Info :size="15"/>
            <span>此图目标格式与原格式相同，将标记「无需转换」并不重复输出（启用颜色调整后仍会输出）。</span></div>
          <div v-if="estimateError" class="warning-banner soft">
            <Info :size="15"/>
            <span>{{ estimateError }}</span></div>
          <div v-if="badCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ badCount }} 张图片无法读取，将跳过不处理。</span></div>

          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ willConvertCount }} 张将转换</span>
            <span v-if="sameFormatCount" class="muted-count">{{ sameFormatCount }} 张无需转换</span>
            <span v-if="badCount" class="muted-count">{{ badCount }} 张错误</span>
          </div>

          <label class="form-label">输出命名</label>
          <div class="rule-options">
            <button :class="{chosen:naming==='keep'}" @click="naming='keep'">保持原名</button>
            <button :class="{chosen:naming==='suffix'}" @click="naming='suffix'">追加格式后缀</button>
          </div>
          <small
              class="hint">{{ naming === 'keep' ? '同名文件仅更换扩展名' : '在主文件名后追加 -' + targetFormat }}</small>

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
                                                           class="spin"/> 正在转换 {{ progress.completed }}/{{ progress.total }}</span><b>{{ progress.current }}</b>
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
          <button class="primary" :disabled="!willConvertCount || !outputDir || busy" @click="run">
            <template v-if="busy">
              <LoaderCircle :size="16" class="spin"/>
              转换中…
            </template>
            <template v-else>
              <Play :size="16"/>
              开始转换（{{ willConvertCount }}）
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

.fmt-tag {
  font-size: 10px;
  text-transform: uppercase;
  padding: 2px 6px;
  border-radius: 5px;
  background: var(--soft, #eaf2ff);
  color: var(--accent, #6d8cff);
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

.warn-hint {
  color: #d08a2a;
  opacity: 1
}

.rule-options.three {
  grid-template-columns:repeat(3, 1fr)
}

.adjust-block {
  margin-top: 14px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 10px;
  overflow: hidden
}

.adjust-toggle {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 11px 12px;
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: 13px;
  color: var(--ink, #23304a)
}

.adjust-toggle > span:nth-child(2) {
  font-weight: 600
}

.adjust-on {
  margin-left: 6px;
  font-size: 10px;
  color: var(--accent, #6d8cff);
  background: var(--soft, #eaf2ff);
  padding: 2px 7px;
  border-radius: 10px
}

.adjust-chevron {
  margin-left: auto;
  transition: transform .18s
}

.adjust-chevron.open {
  transform: rotate(180deg)
}

.adjust-body {
  padding: 6px 12px 14px;
  border-top: 1px solid var(--border, #dde3ef)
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
  margin-top: 2px
}

.color-row input[type=color] {
  width: 46px;
  height: 32px;
  padding: 2px;
  border: 1px solid var(--border, #dde3ef);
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
  border: 1px solid var(--border, #dde3ef);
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

@media (max-width: 900px) {
  .compress-grid {
    grid-template-columns:1fr
  }
}
</style>
