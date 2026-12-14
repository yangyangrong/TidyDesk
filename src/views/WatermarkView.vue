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
  Plus,
  RotateCcw,
  ShieldCheck,
  Stamp,
  Trash2,
  Type,
  Upload,
  X,
} from 'lucide-vue-next';
import {
  type ImageProbe,
  TAURI_EVENTS,
  type WatermarkErrorItem,
  type WatermarkEstimate,
  type WatermarkPosition,
  type WatermarkResult,
  type WatermarkSettings,
} from '../types';

const items = ref<ImageProbe[]>([]);
const selected = ref(0);

const text = ref('TidyDesk');
const fontScale = ref(10);
const color = ref('#ff0000');
const opacity = ref(35);
const position = ref<WatermarkPosition>('tile');
const rotation = ref(-30);
// 每张图片各自的旋转角度（path -> 角度），互不影响。
const rotations = ref<Record<string, number>>({});
const gapScale = ref(2);
const marginScale = ref(5);
const quality = ref(92);
const conflict = ref<'number' | 'skip'>('number');
const outputDir = ref('');

const busy = ref(false);
const done = ref(false);
const progress = ref({completed: 0, total: 0, current: ''});
const errors = ref<WatermarkErrorItem[]>([]);
const result = ref<WatermarkResult | null>(null);
const estimate = ref<WatermarkEstimate | null>(null);
const estimating = ref(false);
const estimateError = ref('');
// 点击预览弹出的放大图。
const zoom = ref<{ src: string; label: string } | null>(null);

let unlisten: (() => void) | null = null;
let unlistenResult: (() => void) | null = null;
let currentTaskId = '';
let estimateTimer: number | undefined;

const settings = computed<WatermarkSettings>(() => ({
  text: text.value,
  fontScale: fontScale.value,
  color: color.value,
  opacity: opacity.value,
  position: position.value,
  rotation: rotation.value,
  imageRotation: currentRotation.value,
  gapScale: gapScale.value,
  marginScale: marginScale.value,
  quality: quality.value,
  conflict: conflict.value,
}));
const currentItem = computed(() => items.value[selected.value] || null);
const currentRotation = computed(() => (currentItem.value ? rotations.value[currentItem.value.path] ?? 0 : 0));

function rotationOf(path: string): number {
  return rotations.value[path] ?? 0;
}

function setRotation(v: number) {
  const it = currentItem.value;
  if (!it) return;
  rotations.value = {...rotations.value, [it.path]: v};
  refreshEstimate();
}

const badCount = computed(() => items.value.filter((i) => !!i.error).length);
const readyCount = computed(() => items.value.length - badCount.value);
const isTile = computed(() => position.value === 'tile');
const canRun = computed(() => readyCount.value > 0 && !!outputDir.value && !!text.value.trim() && !busy.value);

/** 九宫格位置按钮。 */
const gridPositions: { key: WatermarkPosition; label: string }[] = [
  {key: 'top-left', label: '左上'},
  {key: 'top', label: '上'},
  {key: 'top-right', label: '右上'},
  {key: 'left', label: '左'},
  {key: 'center', label: '中'},
  {key: 'right', label: '右'},
  {key: 'bottom-left', label: '左下'},
  {key: 'bottom', label: '下'},
  {key: 'bottom-right', label: '右下'},
];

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
  const removed = items.value[index];
  items.value.splice(index, 1);
  if (removed) {
    const next = {...rotations.value};
    delete next[removed.path];
    rotations.value = next;
  }
  if (selected.value >= items.value.length) selected.value = Math.max(0, items.value.length - 1);
  done.value = false;
  result.value = null;
  refreshEstimate();
}

async function chooseOutput() {
  const picked = await open({directory: true});
  if (picked) outputDir.value = String(picked);
}

function pickPosition(p: WatermarkPosition) {
  position.value = p;
  // 平铺默认给一个斜角，增强水印观感
  if (p === 'tile' && rotation.value === 0) rotation.value = -30;
}

function resetSettings() {
  fontScale.value = 10;
  opacity.value = 35;
  position.value = 'tile';
  rotation.value = -30;
  setRotation(0);
  gapScale.value = 2;
  marginScale.value = 5;
  color.value = '#ff0000';
}

function refreshEstimate() {
  window.clearTimeout(estimateTimer);
  estimateTimer = window.setTimeout(async () => {
    const item = currentItem.value;
    if (!item || item.error || !text.value.trim()) {
      estimate.value = null;
      return;
    }
    estimating.value = true;
    estimateError.value = '';
    try {
      estimate.value = await invoke<WatermarkEstimate>('estimate_watermark', {
        file: item.path,
        settings: settings.value,
      });
    } catch (e) {
      estimate.value = null;
      estimateError.value = '无法预估，仍可继续处理';
    } finally {
      estimating.value = false;
    }
  }, 260);
}

watch(
    [text, fontScale, color, opacity, position, rotation, currentRotation, gapScale, marginScale, quality, selected],
    refreshEstimate
);

async function run() {
  if (!canRun.value) return;
  busy.value = true;
  done.value = false;
  result.value = null;
  errors.value = [];
  currentTaskId = `watermark-${Date.now()}`;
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
    } as WatermarkResult;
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
      toolId: 'image-watermark',
      inputs: items.value.map((i) => i.path),
      outputDir: outputDir.value,
      taskId: currentTaskId,
      options: {
        ...settings.value,
        rotations: items.value.map((i) => ({path: i.path, rotation: rotations.value[i.path] ?? 0})),
      },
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
          <b>图片加水印</b></div>
        <h1>图片加水印</h1>
        <p>给图片批量添加文字水印，可设置字号、颜色、透明度、位置与平铺。原图保持不变。</p>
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
            <p>选择要加水印的图片，源文件不会被修改</p></div>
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
            <span v-if="rotationOf(it.path)" class="rot-tag"
                  :title="`已旋转 ${rotationOf(it.path)}°`">{{ rotationOf(it.path) }}°</span>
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
            <h2>水印设置</h2></div>
        </div>

        <label class="form-label">图片旋转（当前选中图片）</label>
        <div class="rule-options four">
          <button :class="{chosen:currentRotation===0}" :disabled="!currentItem" @click="setRotation(0)">0°</button>
          <button :class="{chosen:currentRotation===90}" :disabled="!currentItem" @click="setRotation(90)">90°</button>
          <button :class="{chosen:currentRotation===180}" :disabled="!currentItem" @click="setRotation(180)">180°
          </button>
          <button :class="{chosen:currentRotation===270}" :disabled="!currentItem" @click="setRotation(270)">270°
          </button>
        </div>
        <small class="hint">仅旋转当前选中的图片，每张图可单独设置；在左侧列表点选切换</small>

        <div class="input-wrap">
          <label>水印文字</label>
          <input v-model="text" type="text" placeholder="输入水印文字" maxlength="60">
          <small class="hint">支持中英文；文字过长会自动按字号缩放</small>
        </div>

        <div class="input-wrap">
          <label>字号 <b class="inline-value">{{ fontScale }}%</b></label>
          <input v-model.number="fontScale" type="range" min="1" max="20" class="range"/>
          <small class="hint">相对图片短边的百分比，越大越醒目</small>
        </div>

        <div class="input-wrap color-row">
          <label>颜色与透明度</label>
          <div class="color-opacity">
            <input v-model="color" type="color"/>
            <input v-model.number="opacity" type="range" min="0" max="100" class="range"/>
            <b class="inline-value">{{ opacity }}%</b>
          </div>
          <small class="hint">透明度越低越不容易遮挡原图内容</small>
        </div>

        <label class="form-label">水印位置</label>
        <div class="position-grid">
          <button
              v-for="p in gridPositions"
              :key="p.key"
              class="pos-dot"
              :class="{chosen:position===p.key}"
              :title="p.label"
              @click="pickPosition(p.key)"
          ></button>
        </div>
        <button class="tile-toggle" :class="{chosen:isTile}" @click="pickPosition('tile')">
          <Type :size="15"/>
          平铺整张图片（防裁剪）
        </button>

        <div class="input-wrap">
          <label>旋转角度 <b class="inline-value">{{ rotation }}°</b></label>
          <input v-model.number="rotation" type="range" min="-90" max="90" class="range"/>
        </div>

        <div v-if="isTile" class="input-wrap">
          <label>平铺间距 <b class="inline-value">{{ gapScale }}×</b></label>
          <input v-model.number="gapScale" type="range" min="1" max="6" step="0.5" class="range"/>
          <small class="hint">间距相对字号倍数</small>
        </div>

        <div class="input-wrap">
          <label>边距 <b class="inline-value">{{ marginScale }}%</b></label>
          <input v-model.number="marginScale" type="range" min="0" max="20" class="range"/>
          <small class="hint">九宫格定位时距图片边缘的距离</small>
        </div>

        <button class="reset-adjust" @click="resetSettings">
          <RotateCcw :size="14"/>
          重置水印参数
        </button>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>安全输出已开启</b><small>写入独立目录，同名自动编号，绝不覆盖原图</small></span>
        </div>
        <div class="meta-note">水印直接绘制在像素上；会重新编码，JPEG 建议质量 ≥ 90 以减少损失。</div>
      </section>

      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>预览与输出</h2>
            <p>确认水印效果后再批量处理</p></div>
          <button class="refresh-button" :disabled="!currentItem || busy" @click="refreshEstimate">
            <RotateCcw :size="15"/>
            更新预览
          </button>
        </div>

        <div v-if="!items.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <Stamp :size="18"/>
            </div>
          </div>
          <b>添加图片后查看水印预览</b>
          <span>这里会显示原图与加水印后的对比</span>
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
              <span class="compare-label">加水印后（样例）</span>
              <div class="compare-image zoomable">
                <img v-if="estimate?.preview" :src="estimate.preview" alt="" title="点击放大"
                     @click="zoom = { src: estimate?.preview || '', label: '加水印后预览' }"/>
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
          <div v-if="estimateError" class="warning-banner soft">
            <Info :size="15"/>
            <span>{{ estimateError }}</span></div>
          <div v-if="!text.trim()" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>请输入水印文字后才能预览与处理。</span></div>
          <div v-if="badCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>{{ badCount }} 张图片无法读取，将跳过不处理。</span></div>

          <div class="preview-summary">
            <span><i class="green-dot"></i>{{ readyCount }} 张将加水印</span>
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
                                                           class="spin"/> 正在加水印 {{ progress.completed }}/{{ progress.total }}</span><b>{{ progress.current }}</b>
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
              <Stamp :size="16"/>
              开始加水印（{{ readyCount }}）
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

.rot-tag {
  font-size: 9px;
  color: #ff5a5a;
  background: rgba(255, 90, 90, .12);
  padding: 1px 5px;
  border-radius: 5px;
  flex: 0 0 auto;
  font-weight: 600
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

.color-opacity {
  display: flex;
  align-items: center;
  gap: 10px
}

.color-opacity input[type=color] {
  width: 42px;
  height: 30px;
  padding: 2px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 8px;
  background: transparent;
  flex: 0 0 auto
}

.color-opacity input[type=range] {
  flex: 1
}

.rule-options.four {
  grid-template-columns:repeat(4, 1fr)
}

.color-opacity .inline-value {
  flex: 0 0 auto;
  min-width: 34px;
  text-align: right
}

/* 九宫格位置选择：3x3 小方块 */
.position-grid {
  display: grid;
  grid-template-columns:repeat(3, 1fr);
  gap: 6px;
  max-width: 132px;
  padding: 6px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 10px;
  background: var(--soft, #eaf2ff)
}

.pos-dot {
  aspect-ratio: 1;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 6px;
  background: var(--surface, #fff);
  cursor: pointer;
  transition: all .12s;
  padding: 0
}

.pos-dot:hover {
  border-color: var(--accent, #6d8cff)
}

.pos-dot.chosen {
  background: var(--accent, #6d8cff);
  border-color: var(--accent, #6d8cff)
}

.tile-toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-top: 10px;
  padding: 8px 12px;
  border: 1px solid var(--border, #dde3ef);
  border-radius: 8px;
  background: var(--surface, #fff);
  color: var(--ink, #23304a);
  font-size: 12px;
  cursor: pointer
}

.tile-toggle:hover {
  border-color: var(--accent, #6d8cff)
}

.tile-toggle.chosen {
  background: var(--soft, #eaf2ff);
  border-color: var(--accent, #6d8cff);
  color: var(--accent, #6d8cff)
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

.zoom-tip {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  font-size: 11px;
  opacity: .6;
  margin: -4px 0 10px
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

@media (max-width: 900px) {
  .compress-grid {
    grid-template-columns:1fr
  }
}
</style>
