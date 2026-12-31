<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {open} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {fetchTask, submitTask} from '../services/task';
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileText,
  FolderOpen,
  Info,
  LoaderCircle,
  ShieldCheck,
  Trash2,
  Upload,
  X,
} from 'lucide-vue-next';
import {type DedupePreview, type DedupeSettings, TAURI_EVENTS} from '../types';
import {useAppStore} from '../stores/app';

const store = useAppStore();

/* ============ 输入：文件（唯一可生成输出的方式）与粘贴（仅预览） ============ */
const files = ref<string[]>([]);
const pastedText = ref('');
const mode = ref<'files' | 'paste'>('files');

/* ============ 选项 ============ */
const settings = ref<DedupeSettings>({trim: true, ignoreCase: false, keepEmpty: true, strategy: 'first'});
const outputDir = ref('');

/* 重复策略用自绘下拉：原生 select 的弹层由系统绘制，无法跟随应用主题 */
const strategyOpen = ref(false);
const strategyOptions: {value: DedupeSettings['strategy']; label: string; hint: string}[] = [
  {value: 'first', label: '保留第一次出现', hint: '相同内容只留最前面那一行'},
  {value: 'last', label: '保留最后一次出现', hint: '相同内容只留最后面那一行'},
];
const strategyLabel = computed(() =>
  strategyOptions.find(o => o.value === settings.value.strategy)?.label ?? strategyOptions[0].label);

function pickStrategy(option: {value: DedupeSettings['strategy']}) {
  settings.value.strategy = option.value;
  strategyOpen.value = false;
}

function onDocClick() {
  strategyOpen.value = false;
}

onMounted(() => document.addEventListener('click', onDocClick));

/* ============ 预览与运行态 ============ */
const preview = ref<DedupePreview | null>(null);
const previewing = ref(false);
const previewError = ref('');
const busy = ref(false);
const notice = ref('');
const resultPaths = ref<string[]>([]);
let currentTaskId = '';
let unlistenResult: (() => void) | undefined;
let previewTimer: ReturnType<typeof setTimeout> | undefined;

const hasFiles = computed(() => files.value.length > 0);
const canGenerate = computed(() => mode.value === 'files' && hasFiles.value && !busy.value);
const removedPercent = computed(() => {
  if (!preview.value?.originalLines) return 0;
  return Math.round((preview.value.removedLines / preview.value.originalLines) * 100);
});

/* ============ 预览：只读，绝不写文件 ============ */
function schedulePreview() {
  clearTimeout(previewTimer);
  previewError.value = '';
  previewTimer = setTimeout(() => void refreshPreview(), 220);
}

async function refreshPreview() {
  if (!('__TAURI_INTERNALS__' in window)) {
    preview.value = null;
    previewError.value = '预览需要桌面端运行（开发浏览器模式无本地文件读取）';
    return;
  }
  if (mode.value === 'paste') {
    if (!pastedText.value.length) { preview.value = null; return; }
    previewing.value = true;
    try {
      preview.value = await invoke<DedupePreview>('preview_dedupe_text', {text: pastedText.value, options: settings.value});
    } catch (e) {
      preview.value = null;
      previewError.value = '预览失败：' + String(e);
    } finally {
      previewing.value = false;
    }
    return;
  }
  if (!files.value.length) { preview.value = null; return; }
  previewing.value = true;
  try {
    preview.value = await invoke<DedupePreview>('preview_dedupe_file', {path: files.value[0], options: settings.value});
  } catch (e) {
    preview.value = null;
    previewError.value = '预览失败：' + String(e);
  } finally {
    previewing.value = false;
  }
}

watch([mode, files, pastedText, settings], schedulePreview, {deep: true});

/* ============ 文件与目录选择 ============ */
async function addFiles() {
  try {
    const picked = await open({
      title: '选择要去重的文本文件（可多选）',
      multiple: true,
      filters: [{name: '文本文件', extensions: ['txt', 'md', 'log', 'csv', 'json', 'text']}],
    });
    if (!picked) return;
    const list = Array.isArray(picked) ? picked : [picked];
    const added = list.filter(p => !files.value.includes(p));
    files.value.push(...added);
    if (added.length) {
      mode.value = 'files';
      resultPaths.value = [];
      notice.value = '';
    }
  } catch (e) {
    notice.value = '选择文件失败：' + String(e);
  }
}

function removeFile(path: string) {
  files.value = files.value.filter(p => p !== path);
  resultPaths.value = [];
}

async function chooseOutputDir() {
  try {
    const picked = await open({title: '选择输出文件夹', directory: true});
    if (picked) outputDir.value = picked as string;
  } catch (e) {
    notice.value = '选择文件夹失败：' + String(e);
  }
}

/* ============ 生成：只走任务中心，输入必须是文件 ============ */
async function generate() {
  if (!canGenerate.value) return;
  busy.value = true;
  resultPaths.value = [];
  notice.value = '';
  store.running = true;
  currentTaskId = `text-dedupe-${Date.now()}`;
  unlistenResult?.();

  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async event => {
    if (event.payload?.taskId !== currentTaskId || !event.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    resultPaths.value = (event.payload?.outputs ?? []) as string[];
    notice.value = `去重完成：处理 ${task?.succeeded ?? 0} 个文件，输出 ${resultPaths.value.length} 个结果文件。`;
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });

  try {
    await submitTask({
      toolId: 'text-dedupe',
      inputs: [...files.value],
      outputDir: outputDir.value.trim(),
      taskId: currentTaskId,
      options: {...settings.value},
    });
  } catch (e) {
    notice.value = '去重失败：' + String(e);
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }
}

function openPath(path: string) {
  invoke('open_path', {path}).catch(e => { notice.value = '打开失败：' + String(e); });
}

function clearAll() {
  files.value = [];
  pastedText.value = '';
  preview.value = null;
  resultPaths.value = [];
  notice.value = '';
  previewError.value = '';
}

onBeforeUnmount(() => {
  unlistenResult?.();
  clearTimeout(previewTimer);
  document.removeEventListener('click', onDocClick);
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文本工具</span>
          <ChevronRight :size="14"/>
          <b>文本去重</b></div>
        <h1>文本去重</h1>
        <p>删除文本中的重复行；保留首条出现顺序，并可控制空格和大小写规则。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="dedupe-grid">
      <!-- 左侧：输入与设置 -->
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">输入与设置</span>
            <h2>输入文本</h2>
            <p>选文件可生成结果；粘贴仅用于预览</p></div>
        </div>

        <div class="mode-tabs">
          <button :class="{active: mode === 'files'}" @click="mode = 'files'">选择文件</button>
          <button :class="{active: mode === 'paste'}" @click="mode = 'paste'">粘贴文本</button>
        </div>

        <!-- 文件模式 -->
        <template v-if="mode === 'files'">
          <div class="drop-zone compact" @click="addFiles">
            <div class="upload-art">
              <Upload :size="22"/>
            </div>
            <b>{{ hasFiles ? '继续添加文本文件' : '点击选择文本文件' }}</b>
            <span>支持 TXT / MD / LOG / CSV / JSON，可多选</span>
            <button class="select-files">
              <FolderOpen :size="16"/>
              选择文件
            </button>
          </div>

          <div v-if="hasFiles" class="picked-list">
            <div v-for="path in files" :key="path" class="picked-row">
              <FileText :size="15"/>
              <span :title="path">{{ path.split(/[\\/]/).pop() }}</span>
              <button title="移除" @click="removeFile(path)">
                <X :size="14"/>
              </button>
            </div>
          </div>
        </template>

        <!-- 粘贴模式：只预览，不生成 -->
        <template v-else>
          <textarea v-model="pastedText" class="paste-area" spellcheck="false"
                    placeholder="将文本粘贴到这里，右侧会实时预览去重结果（不会写入任何文件）"/>
          <div class="paste-hint">
            <Info :size="14"/>
            粘贴内容仅用于预览；如需导出去重结果，请切换到「选择文件」。
          </div>
        </template>

        <div class="option-block">
          <div class="option-title">去重选项</div>
          <label class="check-row"><input type="checkbox" v-model="settings.trim">
            比较前去除首尾空格</label>
          <label class="check-row"><input type="checkbox" v-model="settings.ignoreCase">
            忽略大小写</label>
          <label class="check-row"><input type="checkbox" v-model="settings.keepEmpty">
            保留空行</label>
          <div class="input-wrap select-wrap" @click.stop>
            <label>重复策略</label>
            <div class="strategy-select">
              <button class="strategy-trigger" :class="{open: strategyOpen}"
                      :aria-expanded="strategyOpen" aria-haspopup="listbox" aria-label="重复策略"
                      @click="strategyOpen = !strategyOpen">
                <span>{{ strategyLabel }}</span>
                <ChevronDown :size="14" class="strategy-caret"/>
              </button>
              <div v-if="strategyOpen" class="strategy-menu" role="listbox">
                <button v-for="o in strategyOptions" :key="o.value" role="option"
                        :aria-selected="settings.strategy === o.value"
                        :class="{chosen: settings.strategy === o.value}"
                        @click="pickStrategy(o)">
                  <span><b>{{ o.label }}</b><small>{{ o.hint }}</small></span>
                  <Check v-if="settings.strategy === o.value" :size="14" class="strategy-check"/>
                </button>
              </div>
            </div>
          </div>
        </div>

        <div class="input-wrap" v-if="mode === 'files'">
          <label>输出文件夹（留空则使用第一个文件所在目录）</label>
          <div class="dir-input-row">
            <input :value="outputDir" placeholder="默认：第一个文件所在目录" readonly>
            <button class="dir-pick" @click="chooseOutputDir">
              <FolderOpen :size="15"/>
            </button>
          </div>
        </div>

        <div class="safe-option">
          <span class="safe-option-icon"><ShieldCheck :size="17"/></span>
          <span><b>本地处理，不修改源文件</b><small>只生成新文件，自动避开同名</small></span>
        </div>
      </section>

      <!-- 右侧：去重预览 -->
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">执行前检查结果</span>
            <h2>去重预览</h2>
            <p>按当前选项实时计算，确认后再生成</p></div>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin" :size="16"/> 正在去重…</span></div>
          <small>正在处理文本文件，请稍候</small>
        </div>

        <template v-else-if="preview">
          <div class="organize-stats">
            <div><b>{{ preview.originalLines }}</b><span>原始行数</span></div>
            <div><b>{{ preview.resultLines }}</b><span>去重后</span></div>
            <div><b>{{ preview.removedLines }}</b><span>删除行数</span></div>
          </div>

          <div class="preview-summary">
            <div class="preview-row"><span>预览来源</span><b :title="preview.sourceName">{{ preview.sourceName }}</b></div>
            <div class="preview-row"><span>重复策略</span><b>{{ strategyLabel }}</b></div>
            <div class="preview-row"><span>删除占比</span><b>{{ removedPercent }}%</b></div>
          </div>

          <div class="seg-head">
            <span>去重结果（前 {{ preview.kept.length }} 行）</span>
            <span v-if="hasFiles && files.length > 1" class="seg-note">多文件时仅预览第一个</span>
          </div>
          <div class="line-list">
            <div v-for="row in preview.kept" :key="'k' + row.line" class="line-row">
              <span class="line-no">{{ row.line }}</span>
              <span class="line-text">{{ row.text || '（空行）' }}</span>
            </div>
            <div v-if="!preview.kept.length" class="line-empty">没有可保留的行</div>
          </div>

          <div class="seg-head removed-head">
            <span>删除的行（前 {{ preview.removed.length }} 行）</span>
          </div>
          <div class="line-list removed">
            <div v-for="row in preview.removed" :key="'r' + row.line" class="line-row">
              <span class="line-no">{{ row.line }}</span>
              <span class="line-text">{{ row.text || '（空行）' }}</span>
            </div>
            <div v-if="!preview.removed.length" class="line-empty">没有重复行，文件本身无冗余</div>
          </div>

          <div v-if="preview.truncated" class="warn-line subtle">
            <Info :size="14"/>
            预览只展示前 40 行，完整结果会写入输出文件。
          </div>

          <div v-if="resultPaths.length" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>去重完成</b><small :title="resultPaths[0]">{{ resultPaths[0] }}</small></div>
            <button title="打开文件" @click="openPath(resultPaths[0])">
              <ExternalLink :size="14"/>
              打开文件
            </button>
          </div>

          <div class="preview-actions">
            <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
            <button class="run-button" :disabled="!canGenerate" @click="generate">
              <Trash2 :size="16"/>
              生成去重结果
            </button>
          </div>
          <div v-if="mode === 'paste'" class="warn-line paste-warn">
            <AlertTriangle :size="15"/>
            粘贴内容只预览、不生成文件。要导出结果，请选择文本文件。
          </div>
          <button class="clear-link" @click="clearAll">清空</button>
        </template>

        <div v-else class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <FileText :size="18"/>
            </div>
          </div>
          <b>{{ previewing ? '正在计算预览…' : '输入文本后查看去重预览' }}</b>
          <span>{{ mode === 'files' ? '选择文本文件即可看到行数变化' : '粘贴一段文本即可看到行数变化' }}</span>
        </div>

        <div v-if="previewError && !busy" class="inline-notice">{{ previewError }}</div>
        <div v-if="notice && !busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：只读取文本文件并生成新文件，不会修改或删除原始文件。<span>所有文件在本机处理</span></div>
  </div>
</template>

<style scoped>
.dedupe-grid {
  display: grid;
  grid-template-columns: 380px minmax(400px, 1fr);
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
  color: var(--accent);
  font-weight: 700;
  box-shadow: 0 1px 4px rgba(20, 40, 80, .08)
}

.picked-list {
  margin: 10px 0;
  max-height: 190px;
  overflow: auto
}

.picked-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 9px;
  border: 1px solid var(--line);
  border-radius: 8px;
  margin-bottom: 6px;
  background: var(--surface);
  font-size: 11px;
  color: var(--ink)
}

.picked-row svg {
  color: var(--accent);
  flex: 0 0 auto
}

.picked-row span {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.picked-row button {
  border: 0;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 3px;
  border-radius: 5px
}

.picked-row button:hover {
  color: var(--status-danger-fg);
  background: var(--soft)
}

.paste-area {
  width: 100%;
  height: 150px;
  resize: vertical;
  padding: 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font: 11px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace
}

.paste-hint {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 8px;
  font-size: 10px;
  color: var(--status-warning-fg);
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

.option-block .check-row {
  display: inline-flex;
  margin: 0 14px 8px 0;
  white-space: nowrap
}

.select-wrap {
  margin-top: 10px
}

/* 自绘下拉：与设置页语言选择同款，弹层完全跟随主题变量 */
.strategy-select {
  position: relative
}

.strategy-trigger {
  width: 100%;
  height: 31px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 9px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--surface);
  color: var(--ink);
  font-size: 10px;
  cursor: pointer
}

.strategy-trigger:hover {
  border-color: var(--line-brand)
}

.strategy-trigger.open {
  border-color: var(--accent);
  box-shadow: var(--shadow-ring)
}

.strategy-caret {
  flex: 0 0 auto;
  color: var(--muted);
  transition: transform .15s
}

.strategy-trigger.open .strategy-caret {
  transform: rotate(180deg)
}

.strategy-menu {
  position: absolute;
  top: calc(100% + 5px);
  left: 0;
  right: 0;
  z-index: 30;
  padding: 4px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: var(--shadow-card)
}

.strategy-menu button {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  width: 100%;
  padding: 7px 8px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--ink);
  text-align: left;
  cursor: pointer
}

.strategy-menu button:hover {
  background: var(--soft)
}

.strategy-menu button.chosen {
  color: var(--accent)
}

.strategy-menu button > span {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0
}

.strategy-menu button b {
  font-size: 10px;
  font-weight: 600
}

.strategy-menu button small {
  font-size: 9px;
  color: var(--muted)
}

.strategy-check {
  flex: 0 0 auto;
  color: var(--accent)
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

.organize-stats {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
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

/* 全局 .preview-row 是重命名页的 4 列网格，这里覆盖成简单的「标签 + 值」两列 */
.preview-summary .preview-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  min-height: 30px;
  padding: 0 4px
}

.preview-summary .preview-row > span {
  flex: 0 0 auto;
  font-size: 10px;
  color: var(--muted)
}

.preview-summary .preview-row > b {
  flex: 1;
  min-width: 0;
  text-align: right;
  font-size: 10px;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap
}

.seg-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11px;
  font-weight: 600;
  color: var(--ink);
  margin: 10px 0 7px
}

.seg-note {
  font-size: 9px;
  font-weight: 400;
  color: var(--muted)
}

.removed-head {
  color: var(--status-warning-fg)
}

.line-list {
  max-height: 180px;
  overflow: auto;
  border: 1px solid var(--line);
  border-radius: 9px
}

.line-list.removed {
  background: rgba(224, 160, 90, .05)
}

.line-row {
  display: flex;
  align-items: baseline;
  gap: 9px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--line);
  font: 10px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace
}

.line-row:last-child {
  border-bottom: 0
}

.line-no {
  color: var(--accent);
  font-weight: 700;
  flex: 0 0 30px;
  text-align: right
}

.line-list.removed .line-no {
  color: var(--status-warning-fg)
}

.line-text {
  flex: 1;
  min-width: 0;
  color: var(--ink);
  white-space: pre-wrap;
  word-break: break-all
}

.line-empty {
  padding: 12px;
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
  font-size: 10px
}

.warn-line.subtle {
  background: var(--soft);
  color: var(--muted)
}

.warn-line.paste-warn {
  background: rgba(224, 160, 90, .1);
  color: var(--status-warning-fg)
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
