<script setup lang="ts">
import {computed, nextTick, onBeforeUnmount, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {cancelManagedTask, fetchTask, submitTask} from '../services/task';
import {listen} from '@tauri-apps/api/event';
import {
  AlertTriangle,
  Brush,
  CheckCircle2,
  ChevronRight,
  Eraser,
  ExternalLink,
  FolderOpen,
  Image as ImageIcon,
  Info,
  LoaderCircle,
  Maximize2,
  Plus,
  RotateCcw,
  ShieldCheck,
  Square,
  Trash2,
  Undo2,
  Upload,
  X,
} from 'lucide-vue-next';
import {
  type ImageProbe,
  type RemoveEstimate,
  type RemoveMask,
  type RemoveMaskPoint,
  type RemoveMaskRect,
  type RemoveMaskStroke,
  type RemoveResult,
  TAURI_EVENTS,
} from '../types';

const items = ref<ImageProbe[]>([]);
const selected = ref(0);

/** 选区用 0..1 归一化坐标，切换图片或批量处理时按比例复用。 */
const mask = ref<RemoveMask>({rects: [], strokes: []});
const history = ref<RemoveMask[]>([]);
const mode = ref<'rect' | 'brush'>('rect');
const brushSize = ref(2);
const draftRect = ref<RemoveMaskRect | null>(null);
let dragStart: RemoveMaskPoint | null = null;
let drawingStroke: RemoveMaskStroke | null = null;

const conflict = ref<'number' | 'skip'>('number');
const outputDir = ref('');
const quality = ref(92);

const busy = ref(false);
const done = ref(false);
const progress = ref({completed: 0, total: 0, current: ''});
const result = ref<RemoveResult | null>(null);
const estimate = ref<RemoveEstimate | null>(null);
const estimating = ref(false);
const estimateError = ref('');
const zoom = ref<{ src: string; label: string } | null>(null);

const imageEl = ref<HTMLImageElement | null>(null);
const canvasEl = ref<HTMLCanvasElement | null>(null);

let unlisten: (() => void) | null = null;
let unlistenResult: (() => void) | null = null;
let currentTaskId = '';
let estimateTimer: number | undefined;

const currentItem = computed(() => items.value[selected.value] || null);
const badCount = computed(() => items.value.filter((i) => !!i.error).length);
const readyCount = computed(() => items.value.length - badCount.value);
const shapeCount = computed(() => mask.value.rects.length + mask.value.strokes.length);
const hasMask = computed(() => shapeCount.value > 0);
const canRun = computed(() => readyCount.value > 0 && hasMask.value && !!outputDir.value && !busy.value);

function cloneMask(m: RemoveMask): RemoveMask {
  return JSON.parse(JSON.stringify(m)) as RemoveMask;
}

function fmtBytes(n: number): string {
  if (!n) return '0 B';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

function pushHistory() {
  history.value.push(cloneMask(mask.value));
  if (history.value.length > 60) history.value.shift();
}

function undo() {
  const prev = history.value.pop();
  if (!prev) return;
  mask.value = prev;
  redraw();
  refreshEstimate();
}

function clearMask() {
  if (!hasMask.value) return;
  pushHistory();
  mask.value = {rects: [], strokes: []};
  redraw();
  refreshEstimate();
}

/* ==================== 画布 ==================== */

function redraw() {
  const canvas = canvasEl.value;
  const img = imageEl.value;
  if (!canvas || !img) return;
  const rect = img.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const dpr = window.devicePixelRatio || 1;
  const w = Math.round(rect.width * dpr);
  const h = Math.round(rect.height * dpr);
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, rect.width, rect.height);

  const drawRect = (r: RemoveMaskRect, draft: boolean) => {
    const x = r.x * rect.width;
    const y = r.y * rect.height;
    const rw = r.w * rect.width;
    const rh = r.h * rect.height;
    ctx.fillStyle = draft ? 'rgba(244, 90, 90, .16)' : 'rgba(244, 90, 90, .28)';
    ctx.fillRect(x, y, rw, rh);
    ctx.strokeStyle = '#f45a5a';
    ctx.lineWidth = 1.5;
    ctx.setLineDash(draft ? [5, 4] : []);
    ctx.strokeRect(x + 0.5, y + 0.5, rw, rh);
    ctx.setLineDash([]);
  };

  const drawStroke = (s: RemoveMaskStroke, draft: boolean) => {
    if (!s.points.length) return;
    ctx.strokeStyle = draft ? 'rgba(244, 90, 90, .55)' : 'rgba(244, 90, 90, .75)';
    ctx.fillStyle = ctx.strokeStyle as string;
    ctx.lineWidth = s.radius * Math.min(rect.width, rect.height) * 2;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    const first = s.points[0];
    ctx.moveTo(first.x * rect.width, first.y * rect.height);
    for (const p of s.points.slice(1)) ctx.lineTo(p.x * rect.width, p.y * rect.height);
    if (s.points.length === 1) ctx.lineTo(first.x * rect.width + 0.01, first.y * rect.height);
    ctx.stroke();
  };

  for (const r of mask.value.rects) drawRect(r, false);
  for (const s of mask.value.strokes) drawStroke(s, false);
  if (draftRect.value) drawRect(draftRect.value, true);
  if (drawingStroke) drawStroke(drawingStroke, true);
}

function toPoint(e: MouseEvent): RemoveMaskPoint {
  const rect = imageEl.value!.getBoundingClientRect();
  return {
    x: Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width)),
    y: Math.min(1, Math.max(0, (e.clientY - rect.top) / rect.height)),
  };
}

function onDown(e: MouseEvent) {
  if (!currentItem.value || busy.value) return;
  e.preventDefault();
  const p = toPoint(e);
  if (mode.value === 'rect') {
    dragStart = p;
    draftRect.value = {x: p.x, y: p.y, w: 0, h: 0};
  } else {
    drawingStroke = {points: [p], radius: brushSize.value / 100};
  }
  redraw();
}

function onMove(e: MouseEvent) {
  if (dragStart) {
    const p = toPoint(e);
    draftRect.value = {
      x: Math.min(dragStart.x, p.x),
      y: Math.min(dragStart.y, p.y),
      w: Math.abs(p.x - dragStart.x),
      h: Math.abs(p.y - dragStart.y),
    };
    redraw();
  } else if (drawingStroke) {
    const p = toPoint(e);
    const last = drawingStroke.points[drawingStroke.points.length - 1];
    if (Math.hypot(p.x - last.x, p.y - last.y) > 0.003) {
      drawingStroke.points.push(p);
      redraw();
    }
  }
}

function onUp() {
  if (dragStart) {
    const r = draftRect.value;
    if (r && r.w > 0.005 && r.h > 0.005) {
      pushHistory();
      mask.value.rects.push({...r});
      refreshEstimate();
    }
    dragStart = null;
    draftRect.value = null;
    redraw();
  } else if (drawingStroke) {
    const s = drawingStroke;
    drawingStroke = null;
    if (s.points.length) {
      pushHistory();
      mask.value.strokes.push(s);
      refreshEstimate();
    }
    redraw();
  }
}

/* ==================== 文件与预览 ==================== */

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
  if (!outputDir.value && probed.length) {
    const first = probed[0].path;
    const cut = Math.max(first.lastIndexOf('/'), first.lastIndexOf('\\'));
    outputDir.value = `${first.slice(0, cut)}/TidyDesk 输出`;
  }
  await nextTick();
  redraw();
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
  estimate.value = null;
  if (!currentItem.value || currentItem.value.error || !hasMask.value) {
    estimateError.value = '';
    return;
  }
  estimateTimer = window.setTimeout(async () => {
    estimating.value = true;
    estimateError.value = '';
    try {
      estimate.value = await invoke<RemoveEstimate>('estimate_remove_watermark', {
        file: currentItem.value!.path,
        mask: mask.value,
      });
    } catch (e) {
      estimate.value = null;
      estimateError.value = '无法预览，但仍可继续处理';
    } finally {
      estimating.value = false;
    }
  }, 350);
}

watch([selected, mask, mode, brushSize], () => {
  void nextTick(redraw);
}, {deep: true});

/** 切换图片时用同一选区重新出预览。 */
watch(selected, refreshEstimate);

async function run() {
  if (!canRun.value) return;
  busy.value = true;
  done.value = false;
  result.value = null;
  currentTaskId = `remove-watermark-${Date.now()}`;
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
    };
    busy.value = false;
    done.value = true;
    if (unlisten) { unlisten(); unlisten = null; }
    if (unlistenResult) { unlistenResult(); unlistenResult = null; }
  });
  try {
    await submitTask({
      toolId: 'image-watermark-remove',
      inputs: items.value.map((i) => i.path),
      outputDir: outputDir.value,
      taskId: currentTaskId,
      options: {
        mask: mask.value,
        quality: quality.value,
        conflict: conflict.value,
      },
    });
  } catch (e) {
    result.value = {
      taskId: currentTaskId,
      outputDir: outputDir.value,
      total: 0,
      succeeded: 0,
      failed: 1,
      skipped: 0,
      errors: [{file: '', code: 'UNKNOWN', message: String(e)}],
      outputs: [],
    };
    busy.value = false;
    done.value = true;
    if (unlisten) { unlisten(); unlisten = null; }
    if (unlistenResult) { unlistenResult(); unlistenResult = null; }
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
          <b>图片去水印</b></div>
        <h1>图片去水印</h1>
        <p>在图片上框选或涂抹水印区域，本地修复背景并批量输出。原图保持不变。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="remove-grid">
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">STEP 01</span>
            <h2>添加图片</h2>
            <p>选择要处理的图片，源文件不会被修改</p></div>
          <span class="count-tag"><ImageIcon :size="14"/> {{ items.length }} 张</span>
        </div>
        <div class="drop-zone" @click="addFiles">
          <div class="upload-art"><Upload :size="24"/></div>
          <b>点击选择图片</b>
          <span>支持多选 · JPG / PNG / WebP</span>
          <button class="select-files" @click.stop="addFiles">
            <FolderOpen :size="16"/>
            选择图片
          </button>
          <small>原文件不会被修改</small>
        </div>

        <div v-if="items.length" class="file-list">
          <div v-for="(it, i) in items" :key="it.path" class="file-row image-row"
               :class="{active: i === selected, bad: !!it.error}" @click="selected = i">
            <img v-if="it.thumbnail" :src="it.thumbnail" class="thumb" alt=""/>
            <span v-else class="file-type"><ImageIcon :size="17"/></span>
            <span class="file-name" :title="it.path">{{ it.name }}</span>
            <span class="file-size">{{ it.width }}×{{ it.height }}</span>
            <AlertTriangle v-if="it.error" :size="14" class="row-warning" :title="it.error"/>
            <button class="remove-file image-remove" :disabled="busy" title="移除（不删除源文件）"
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
            <h2>标出水印位置</h2></div>
        </div>

        <label class="form-label">选区工具</label>
        <div class="rule-options two">
          <button :class="{chosen: mode === 'rect'}" :disabled="!currentItem || busy" @click="mode = 'rect'">
            <Square :size="14"/>
            矩形框选
          </button>
          <button :class="{chosen: mode === 'brush'}" :disabled="!currentItem || busy" @click="mode = 'brush'">
            <Brush :size="14"/>
            画笔涂抹
          </button>
        </div>

        <div v-if="mode === 'brush'" class="input-wrap">
          <label>画笔大小 <b class="inline-value">{{ brushSize }}%</b></label>
          <input v-model.number="brushSize" type="range" min="0.5" max="8" step="0.5" class="range"/>
          <small class="hint">相对图片短边，涂出水印笔画即可</small>
        </div>

        <div class="mask-actions">
          <button :disabled="!history.length || busy" @click="undo">
            <Undo2 :size="14"/>
            撤销
          </button>
          <button :disabled="!hasMask || busy" @click="clearMask">
            <Eraser :size="14"/>
            清空选区
          </button>
          <span class="shape-count">{{ shapeCount }} 处选区</span>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>安全输出已开启</b><small>写入独立目录，同名自动编号，绝不覆盖原图</small></span>
        </div>
        <div class="meta-note">仅处理你有权处理的图片。修复是“基于周围像素推测背景”，小面积水印效果更好；复杂纹理可能留有色块或拖影。</div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>预览与输出</h2>
            <p>确认修复效果后再批量处理</p></div>
          <button class="refresh-button" :disabled="!currentItem || !hasMask || busy" @click="refreshEstimate">
            <RotateCcw :size="15"/>
            更新预览
          </button>
        </div>

        <div v-if="!items.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <Eraser :size="18"/>
            </div>
          </div>
          <b>添加图片后在这里框选水印</b>
          <span>红色半透明区域是会被修复的范围</span>
        </div>

        <template v-else>
          <div class="stage-card">
            <div class="stage-head">
              <b>{{ currentItem?.name }}</b>
              <small>同一选区会按比例套用到所有图片</small>
            </div>
            <div class="stage">
              <img ref="imageEl" :src="currentItem?.thumbnail" alt="选区画布" @load="redraw"/>
              <canvas ref="canvasEl" :class="mode === 'brush' ? 'brush-cursor' : 'rect-cursor'"
                      @mousedown="onDown" @mousemove="onMove" @mouseup="onUp" @mouseleave="onUp"></canvas>
            </div>
            <small class="stage-tip">按住鼠标拖出矩形，或用画笔涂住水印笔画</small>
          </div>

          <div v-if="!hasMask" class="warning-banner">
            <Info :size="16"/>
            <span>请先在图片上框选或涂抹要去除的区域。</span>
          </div>
          <div v-if="estimateError" class="warning-banner soft">
            <Info :size="15"/>
            <span>{{ estimateError }}</span>
          </div>
          <div v-if="badCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ badCount }} 张图片无法读取，将跳过不处理。</span>
          </div>

          <div class="compare-box">
            <div class="compare-col">
              <span class="compare-label">原图</span>
              <div class="compare-image zoomable">
                <img v-if="currentItem?.thumbnail" :src="currentItem.thumbnail" alt=""
                     @click="zoom = { src: currentItem?.thumbnail || '', label: '原图' }"/>
              </div>
            </div>
            <ChevronRight :size="18" class="compare-arrow"/>
            <div class="compare-col">
              <span class="compare-label">修复后（样例）</span>
              <div class="compare-image zoomable">
                <img v-if="estimate?.preview" :src="estimate.preview" alt=""
                     @click="zoom = { src: estimate?.preview || '', label: '修复后预览' }"/>
              </div>
              <small v-if="estimate">已选区域约占 {{ (estimate.maskRatio * 100).toFixed(1) }}%</small>
              <small v-else>{{ estimating ? '计算中…' : '框选后显示预览' }}</small>
            </div>
          </div>

          <small class="zoom-tip"><Maximize2 :size="12"/> 点击预览图可放大</small>

          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ readyCount }} 张将去水印</span>
            <span v-if="badCount" class="muted-count">{{ badCount }} 张错误</span>
          </div>

          <div class="output-location">
            <div class="output-icon"><FolderOpen :size="17"/></div>
            <div><small>输出目录</small><b :title="outputDir">{{ outputDir || '未选择' }}</b></div>
            <button @click="chooseOutput">更改目录</button>
          </div>

          <div class="conflict-row">
            <span class="form-label">同名文件</span>
            <div class="rule-options compact">
              <button :class="{chosen: conflict === 'number'}" @click="conflict = 'number'">自动编号</button>
              <button :class="{chosen: conflict === 'skip'}" @click="conflict = 'skip'">跳过</button>
            </div>
          </div>

          <div class="input-wrap">
            <label>输出质量 <b class="inline-value">{{ quality }}</b></label>
            <input v-model.number="quality" type="range" min="60" max="100" class="range"/>
            <small class="hint">仅影响 JPEG / WebP 重新编码质量，PNG 无损</small>
          </div>

          <div v-if="busy" class="progress-box">
            <div class="progress-head">
              <span><LoaderCircle :size="15" class="spin"/> 正在修复 {{ progress.completed }}/{{ progress.total }}</span>
              <b>{{ progress.current }}</b>
            </div>
            <div class="progress-track"><i :style="{width: `${progress.total ? progress.completed / progress.total * 100 : 0}%`}"></i></div>
            <button class="cancel-run" @click="cancel">取消（已完成项保留）</button>
          </div>

          <div v-if="done && result" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>处理完成</b><small>成功 {{ result.succeeded }} · 失败 {{ result.failed }} · 跳过 {{ result.skipped }}</small></div>
            <button @click="invoke('reveal_directory', {path: result.outputDir})">
              <ExternalLink :size="14"/>
              打开目录
            </button>
          </div>
          <div v-if="result?.errors.length" class="error-list">
            <b>未完成项目</b>
            <span v-for="(e, i) in result.errors" :key="i">{{ e.file }}：{{ e.message }}</span>
          </div>
        </template>

        <div class="preview-actions">
          <span class="privacy-hint"><ShieldCheck :size="14"/> 图片只在本机处理，不会上传</span>
          <button class="primary" :disabled="!canRun" @click="run">
            <template v-if="busy">
              <LoaderCircle :size="16" class="spin"/>
              处理中…
            </template>
            <template v-else>
              <Eraser :size="16"/>
              开始去水印（{{ readyCount }}）
            </template>
          </button>
        </div>
      </section>
    </div>

    <div v-if="zoom" class="zoom-shade" @click.self="zoom = null">
      <div class="zoom-panel">
        <div class="zoom-head">
          <b>{{ zoom.label }}</b>
          <button title="关闭" @click="zoom = null"><X :size="18"/></button>
        </div>
        <img :src="zoom.src" alt=""/>
        <small>点击空白处或右上角 × 关闭</small>
      </div>
    </div>
  </div>
</template>

<style scoped>
.remove-grid {
  display: grid;
  grid-template-columns: minmax(320px, 1fr) minmax(380px, 1.15fr);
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
  background: transparent
}

.rule-divider {
  height: 1px;
  background: var(--border, #dde3ef);
  margin: 16px 0
}

.rule-head {
  margin-bottom: 12px
}

.rule-options.two {
  grid-template-columns: repeat(2, 1fr)
}

.rule-options button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px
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

.mask-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 14px 0
}

.mask-actions button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  padding: 6px 10px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 8px;
  background: var(--surface, #fff);
  color: var(--ink, #23304a);
  cursor: pointer
}

.mask-actions button:hover:not(:disabled) {
  border-color: var(--accent, #6d8cff)
}

.mask-actions button:disabled {
  opacity: .45;
  cursor: not-allowed
}

.shape-count {
  margin-left: auto;
  font-size: 11px;
  opacity: .7
}

.meta-note {
  font-size: 11px;
  opacity: .72;
  margin-top: 10px;
  line-height: 1.6
}

.stage-card {
  padding: 12px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 12px;
  margin-bottom: 12px
}

.stage-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 8px
}

.stage-head b {
  font-size: 12px
}

.stage-head small,
.stage-tip {
  font-size: 11px;
  opacity: .65
}

.stage {
  position: relative;
  display: inline-block;
  max-width: 100%;
  line-height: 0;
  border-radius: 9px;
  overflow: hidden;
  background: repeating-conic-gradient(#edf0f6 0% 25%, #fff 0% 50%) 50% / 16px 16px
}

.stage img {
  display: block;
  max-width: 100%;
  max-height: 330px;
  object-fit: contain
}

.stage canvas {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  touch-action: none
}

.stage canvas.rect-cursor {
  cursor: crosshair
}

.stage canvas.brush-cursor {
  cursor: cell
}

.stage-tip {
  display: block;
  margin-top: 8px
}

.compare-box {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  gap: 10px;
  align-items: center;
  padding: 14px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 12px;
  margin-bottom: 8px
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
  height: 150px;
  border-radius: 9px;
  background: repeating-conic-gradient(#edf0f6 0% 25%, #fff 0% 50%) 50% / 16px 16px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  margin-bottom: 6px
}

.compare-image img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain
}

.compare-image.zoomable img {
  cursor: zoom-in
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
  margin-bottom: 10px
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
  overflow: hidden
}

.zoom-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 16px;
  border-bottom: 1px solid var(--border, #dde3ef)
}

.zoom-head button {
  border: 0;
  background: transparent;
  cursor: pointer;
  color: var(--muted, #889);
  padding: 4px
}

.zoom-panel img {
  max-width: 100%;
  max-height: calc(90vh - 92px);
  object-fit: contain;
  display: block;
  margin: 0 auto
}

.zoom-panel small {
  text-align: center;
  padding: 8px;
  font-size: 11px;
  opacity: .6
}

.preview-summary {
  display: flex;
  gap: 14px;
  font-size: 12px;
  margin: 10px 0
}

.green-dot {
  display: inline-block;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: #38b96f;
  margin-right: 5px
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
  cursor: pointer
}

.primary:disabled {
  opacity: .5;
  cursor: not-allowed
}

@media (max-width: 900px) {
  .remove-grid {
    grid-template-columns: 1fr
  }
}
</style>
