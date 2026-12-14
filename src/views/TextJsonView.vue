<script setup lang="ts">
import {computed, onBeforeUnmount, ref, watch} from 'vue';
import {open, save} from '@tauri-apps/plugin-dialog';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {fetchTask, submitTask} from '../services/task';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  Copy,
  ExternalLink,
  FileJson,
  FolderDown,
  FolderOpen,
  Info,
  LoaderCircle,
  Save,
  ShieldCheck,
  Upload,
  X,
} from 'lucide-vue-next';
import {type JsonPreview, type JsonSettings, TAURI_EVENTS} from '../types';
import {useAppStore} from '../stores/app';
import JsonTree from '../components/JsonTree.vue';
import {parseJsonTree} from '../services/jsonTree';

const store = useAppStore();

/* ============ 输入：粘贴/编辑（可保存）与选择文件（走任务中心） ============ */
const mode = ref<'paste' | 'files'>('paste');
const pastedText = ref('');
const files = ref<string[]>([]);

/* ============ 选项 ============ */
const settings = ref<JsonSettings>({mode: 'pretty', indent: 2, tabs: false, trailingNewline: true});
const outputDir = ref('');

/* ============ 预览与运行态 ============ */
const preview = ref<JsonPreview | null>(null);
const previewing = ref(false);
const previewError = ref('');
const busy = ref(false);
const notice = ref('');
const copied = ref(false);
const resultPaths = ref<string[]>([]);

/* ============ 结果预览：结构树 / 文本，可折叠也可整块收起 ============ */
const viewMode = ref<'tree' | 'text'>('tree');
const previewOpen = ref(true);
/** 0 = 全部折叠，99 = 全部展开；结构树按这个深度决定初始展开层数。 */
const expandDepth = ref(2);

/** 基于格式化文本建树：保留键顺序与标量原文（不经 JSON.parse，长整数不丢精度）。 */
const treeNode = computed(() => {
  const p = preview.value;
  if (!p?.valid || p.truncated) return null;
  return parseJsonTree(p.output);
});
const effectiveView = computed<'tree' | 'text'>(() => (viewMode.value === 'tree' && treeNode.value ? 'tree' : 'text'));

function toggleExpand() {
  expandDepth.value = expandDepth.value > 1 ? 0 : 99;
}
let currentTaskId = '';
let unlistenResult: (() => void) | undefined;
let previewTimer: ReturnType<typeof setTimeout> | undefined;

const hasFiles = computed(() => files.value.length > 0);
const canSave = computed(() => mode.value === 'paste' && !!preview.value?.valid && !busy.value);
const canGenerate = computed(() => mode.value === 'files' && hasFiles.value && !busy.value);
const typeLabel = computed(() => {
  const key = preview.value?.stats.topType;
  return ({object: '对象', array: '数组', string: '字符串', number: '数字', boolean: '布尔', null: '空值'} as Record<string, string>)[key || ''] || '—';
});
const savedPercent = computed(() => {
  const stats = preview.value?.stats;
  if (!stats?.inputBytes) return 0;
  return Math.round((1 - stats.outputBytes / stats.inputBytes) * 100);
});

function pickMode(next: 'pretty' | 'minify') {
  settings.value.mode = next;
  // 压缩追求最小体积，默认不补末尾换行；切回美化恢复常用默认。
  settings.value.trailingNewline = next === 'pretty';
}

function pickIndent(indent: number, tabs: boolean) {
  settings.value.indent = indent;
  settings.value.tabs = tabs;
}

/* ============ 预览：只读，绝不写文件 ============ */
function schedulePreview() {
  clearTimeout(previewTimer);
  previewError.value = '';
  previewTimer = setTimeout(() => void refreshPreview(), 220);
}

async function refreshPreview() {
  if (!('__TAURI_INTERNALS__' in window)) {
    preview.value = null;
    previewError.value = '预览需要桌面端运行（开发浏览器模式无法读取本地文件）';
    return;
  }
  if (mode.value === 'paste') {
    if (!pastedText.value.trim()) { preview.value = null; return; }
    previewing.value = true;
    try {
      preview.value = await invoke<JsonPreview>('preview_json_text', {text: pastedText.value, options: settings.value});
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
    preview.value = await invoke<JsonPreview>('preview_json_file', {path: files.value[0], options: settings.value});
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
      title: '选择 JSON 文件（可多选）',
      multiple: true,
      filters: [{name: 'JSON 文件', extensions: ['json', 'txt', 'log']}],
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

function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

/* ============ 保存：单个结果文件（导出例外，不进任务中心） ============ */
const saveName = computed(() => settings.value.mode === 'minify' ? '压缩结果.json' : '格式化结果.json');

async function saveAsFile() {
  if (!canSave.value) return;
  busy.value = true;
  notice.value = '';
  try {
    const target = await save({
      title: '保存 JSON 文件',
      defaultPath: saveName.value,
      filters: [{name: 'JSON 文件', extensions: ['json']}],
    });
    if (!target) { busy.value = false; return; }
    const written = await invoke<string>('export_json_text', {
      path: target,
      text: pastedText.value,
      options: settings.value,
    });
    resultPaths.value = [written];
    notice.value = `已保存：${written}`;
  } catch (e) {
    notice.value = '保存失败：' + String(e);
  } finally {
    busy.value = false;
  }
}

/* ============ 生成：批量文件只走任务中心 ============ */
async function generate() {
  if (!canGenerate.value) return;
  const dir = outputDir.value.trim() || dirOf(files.value[0]);
  busy.value = true;
  resultPaths.value = [];
  notice.value = '';
  store.running = true;
  currentTaskId = `text-json-${Date.now()}`;
  unlistenResult?.();

  unlistenResult = await listen<any>(TAURI_EVENTS.TASK_RESULT, async event => {
    if (event.payload?.taskId !== currentTaskId || !event.payload?.managed) return;
    const detail = await fetchTask(currentTaskId);
    const task = detail?.task;
    resultPaths.value = (event.payload?.outputs ?? []) as string[];
    notice.value = `处理完成：成功 ${task?.succeeded ?? 0} 个，失败 ${task?.failed ?? 0} 个，输出 ${resultPaths.value.length} 个文件。`;
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  });

  try {
    await submitTask({
      toolId: 'text-json',
      inputs: [...files.value],
      outputDir: dir,
      taskId: currentTaskId,
      options: {...settings.value},
    });
  } catch (e) {
    notice.value = '提交失败：' + String(e);
    busy.value = false;
    store.running = false;
    unlistenResult?.();
    unlistenResult = undefined;
  }
}

/* ============ 其他动作 ============ */
async function copyResult() {
  const text = preview.value?.output;
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    copied.value = true;
    setTimeout(() => { copied.value = false; }, 1600);
  } catch (e) {
    notice.value = '复制失败：' + String(e);
  }
}

function openPath(path: string) {
  invoke('open_path', {path}).catch(e => { notice.value = '打开失败：' + String(e); });
}

function clearAll() {
  pastedText.value = '';
  files.value = [];
  preview.value = null;
  resultPaths.value = [];
  notice.value = '';
  previewError.value = '';
}

function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}

onBeforeUnmount(() => {
  unlistenResult?.();
  clearTimeout(previewTimer);
});
</script>

<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文本工具</span>
          <ChevronRight :size="14"/>
          <b>JSON 工具</b></div>
        <h1>JSON 工具</h1>
        <p>美化、压缩与校验 JSON；粘贴即可实时预览，结果可保存或批量写入文件夹。</p>
      </div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>

    <div class="json-grid">
      <!-- 左侧：输入与设置 -->
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">输入与设置</span>
            <h2>输入 JSON</h2>
            <p>粘贴可直接保存；选择文件可批量生成</p></div>
        </div>

        <div class="mode-tabs">
          <button :class="{active: mode === 'paste'}" @click="mode = 'paste'">粘贴 / 编辑</button>
          <button :class="{active: mode === 'files'}" @click="mode = 'files'">选择文件</button>
        </div>

        <!-- 粘贴模式：可编辑、可保存 -->
        <template v-if="mode === 'paste'">
          <textarea v-model="pastedText" class="json-area" spellcheck="false" autocomplete="off"
                    placeholder='粘贴 JSON，例如：{"name":"TidyDesk","tags":["local","safe"]}'/>
          <div class="paste-hint">
            <Info :size="14"/>
            内容只在本机处理；校验通过后可「保存为文件」。
          </div>
        </template>

        <!-- 文件模式：批量走任务中心 -->
        <template v-else>
          <div class="drop-zone compact" @click="addFiles">
            <div class="upload-art">
              <Upload :size="22"/>
            </div>
            <b>{{ hasFiles ? '继续添加 JSON 文件' : '点击选择 JSON 文件' }}</b>
            <span>支持 JSON / TXT / LOG，可多选</span>
            <button class="select-files">
              <FolderOpen :size="16"/>
              选择文件
            </button>
          </div>

          <div v-if="hasFiles" class="picked-list">
            <div v-for="path in files" :key="path" class="picked-row">
              <FileJson :size="15"/>
              <span :title="path">{{ path.split(/[\\/]/).pop() }}</span>
              <button title="移除" @click="removeFile(path)">
                <X :size="14"/>
              </button>
            </div>
          </div>
        </template>

        <div class="option-block">
          <div class="option-title">格式化方式</div>
          <div class="json-mode">
            <button :class="{chosen: settings.mode === 'pretty'}" @click="pickMode('pretty')">美化</button>
            <button :class="{chosen: settings.mode === 'minify'}" @click="pickMode('minify')">压缩</button>
          </div>

          <div v-if="settings.mode === 'pretty'" class="input-wrap">
            <label>缩进</label>
            <div class="json-indent">
              <button :class="{chosen: !settings.tabs && settings.indent === 2}" @click="pickIndent(2, false)">2 空格</button>
              <button :class="{chosen: !settings.tabs && settings.indent === 4}" @click="pickIndent(4, false)">4 空格</button>
              <button :class="{chosen: settings.tabs}" @click="pickIndent(2, true)">Tab</button>
            </div>
          </div>

          <label class="check-row json-check">
            <input type="checkbox" v-model="settings.trailingNewline">
            结果末尾补一个换行
          </label>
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
          <span><b>本地处理，不修改源文件</b><small>批量生成新文件，自动避开同名</small></span>
        </div>
      </section>

      <!-- 右侧：校验与结果 -->
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">实时校验结果</span>
            <h2>格式化预览</h2>
            <p>按当前选项实时计算，确认后再保存</p></div>
        </div>

        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin" :size="16"/> 正在处理…</span></div>
          <small>正在生成或保存文件，请稍候</small>
        </div>

        <template v-else-if="preview">
          <div class="json-stats">
            <div><b>{{ fmtBytes(preview.stats.inputBytes) }}</b><span>原始大小</span></div>
            <div><b>{{ fmtBytes(preview.stats.outputBytes) }}</b><span>输出大小</span></div>
            <div><b>{{ preview.stats.lines }}</b><span>结果行数</span></div>
            <div><b>{{ preview.stats.keys }}</b><span>对象键数</span></div>
          </div>

          <div v-if="preview.valid" class="json-valid">
            <CheckCircle2 :size="15"/>
            <span><b>JSON 有效</b> · {{ typeLabel }} · 嵌套 {{ preview.stats.depth }} 层
              <template v-if="preview.stats.inputBytes"> · 体积{{ savedPercent >= 0 ? '减少' : '增加' }} {{ Math.abs(savedPercent) }}%</template>
            </span>
          </div>
          <div v-else-if="preview.error" class="json-invalid">
            <AlertTriangle :size="15"/>
            <span><b>第 {{ preview.error.line }} 行第 {{ preview.error.column }} 列</b>：{{ preview.error.message }}</span>
          </div>

          <template v-if="preview.valid">
            <div class="seg-head">
              <span>结果预览<em v-if="preview.mode === 'minify'" class="seg-note">已压缩</em></span>
              <div class="seg-tools">
                <div class="seg-switch">
                  <button :class="{chosen: effectiveView === 'tree'}" :disabled="!treeNode"
                          :title="treeNode ? '按层级折叠查看结构' : '内容过大，仅支持文本预览'"
                          @click="viewMode = 'tree'">结构</button>
                  <button :class="{chosen: effectiveView === 'text'}" @click="viewMode = 'text'">文本</button>
                </div>
                <button v-if="effectiveView === 'tree' && previewOpen" class="seg-link" @click="toggleExpand">
                  {{ expandDepth > 1 ? '全部折叠' : '展开全部' }}
                </button>
                <button class="seg-link" @click="previewOpen = !previewOpen">{{ previewOpen ? '收起' : '展开' }}</button>
              </div>
            </div>

            <template v-if="previewOpen">
              <div v-if="effectiveView === 'tree' && treeNode" class="json-tree">
                <JsonTree :node="treeNode" :expand-depth="expandDepth"/>
              </div>
              <pre v-else class="json-output">{{ preview.output }}</pre>
              <div v-if="preview.truncated" class="warn-line subtle">
                <Info :size="14"/>
                预览只展示前 200 KB，已切换为文本视图；保存时会写入完整结果。
              </div>
            </template>
            <div v-else class="json-collapsed">
              结果预览已收起，保存/生成仍使用完整内容。
            </div>
          </template>

          <div v-if="resultPaths.length" class="done-banner">
            <CheckCircle2 :size="18"/>
            <div><b>已生成文件</b><small :title="resultPaths[0]">{{ resultPaths[0] }}</small></div>
            <button title="打开文件" @click="openPath(resultPaths[0])">
              <ExternalLink :size="14"/>
              打开
            </button>
          </div>

          <div class="preview-actions">
            <span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，不上传</span>
            <div class="json-actions">
              <button class="ghost-button" :disabled="!preview.valid" @click="copyResult">
                <Copy :size="15"/>
                {{ copied ? '已复制' : '复制' }}
              </button>
              <button v-if="mode === 'paste'" class="run-button" :disabled="!canSave" @click="saveAsFile">
                <Save :size="16"/>
                保存为文件
              </button>
              <button v-else class="run-button" :disabled="!canGenerate" @click="generate">
                <FolderDown :size="16"/>
                生成到文件夹
              </button>
            </div>
          </div>

          <div v-if="mode === 'files' && !hasFiles" class="warn-line">
            <AlertTriangle :size="15"/>
            文件模式需要先选择至少一个 JSON 文件。
          </div>
          <button class="clear-link" @click="clearAll">清空</button>
        </template>

        <div v-else class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <FileJson :size="18"/>
            </div>
          </div>
          <b>{{ previewing ? '正在校验…' : '输入 JSON 后查看预览' }}</b>
          <span>{{ mode === 'files' ? '选择 JSON 文件即可看到格式化结果' : '粘贴一段 JSON 即可校验并预览' }}</span>
        </div>

        <div v-if="previewError && !busy" class="inline-notice">{{ previewError }}</div>
        <div v-if="notice && !busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>

    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：批量处理只读取源文件并写入新文件，绝不修改或删除原始文件。<span>所有内容在本机处理</span></div>
  </div>
</template>

<style scoped>
.json-grid {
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
  color: #4179d1;
  font-weight: 700;
  box-shadow: 0 1px 4px rgba(20, 40, 80, .08)
}

.json-area {
  width: 100%;
  height: 230px;
  resize: vertical;
  padding: 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font: 11px/1.65 ui-monospace, SFMono-Regular, Menlo, monospace;
  tab-size: 2
}

.json-area:focus {
  outline: 0;
  border-color: #8fb4f1;
  box-shadow: 0 0 0 3px #3478f614
}

.paste-hint {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 8px;
  font-size: 10px;
  color: #b9762f;
  background: rgba(224, 160, 90, .1);
  padding: 8px 10px;
  border-radius: 7px
}

.paste-hint svg {
  flex: 0 0 auto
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
  color: #4179d1;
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
  color: #e05a5a;
  background: var(--soft)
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

.json-mode {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 5px
}

.json-indent {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 5px
}

.json-mode button,
.json-indent button {
  height: 30px;
  border: 1px solid var(--line);
  background: var(--soft);
  color: var(--muted);
  border-radius: 7px;
  font-size: 10px;
  cursor: pointer
}

.json-mode button:hover,
.json-indent button:hover {
  border-color: #b9d0f6;
  color: #5285d4
}

.json-mode button.chosen,
.json-indent button.chosen {
  border-color: #8cb2f5;
  background: #edf4ff;
  color: #3977d8;
  font-weight: 600;
  box-shadow: 0 0 0 2px #3478f60c
}

html[data-theme=dark] .json-mode button.chosen,
html[data-theme=dark] .json-indent button.chosen {
  background: #1e3550;
  border-color: #3f6fae;
  color: #9cc4ff
}

.option-block .check-row {
  display: inline-flex;
  margin: 10px 14px 0 0;
  white-space: nowrap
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
  color: #4179d1;
  border-color: #4179d1
}

.json-stats {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 8px;
  margin: 12px 0
}

.json-stats > div {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 9px 6px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--soft)
}

.json-stats b {
  font-size: 14px;
  color: #4179d1
}

.json-stats span {
  font-size: 9px;
  color: var(--muted)
}

.json-valid,
.json-invalid {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 8px 10px;
  border-radius: 8px;
  font-size: 10px;
  margin-bottom: 4px
}

.json-valid {
  background: rgba(70, 170, 110, .12);
  color: #2f855a
}

.json-invalid {
  background: rgba(224, 120, 90, .12);
  color: #c0563a
}

html[data-theme=dark] .json-valid {
  background: rgba(70, 170, 110, .16);
  color: #7fd3a3
}

html[data-theme=dark] .json-invalid {
  background: rgba(224, 120, 90, .16);
  color: #f0a48c
}

.json-valid svg,
.json-invalid svg {
  flex: 0 0 auto;
  margin-top: 1px
}

.seg-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11px;
  font-weight: 600;
  color: var(--ink);
  margin: 12px 0 7px
}

.seg-note {
  font-size: 9px;
  font-weight: 400;
  font-style: normal;
  color: var(--muted);
  margin-left: 6px
}

.seg-tools {
  display: flex;
  align-items: center;
  gap: 8px
}

.seg-switch {
  display: inline-flex;
  padding: 2px;
  gap: 2px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--soft)
}

.seg-switch button {
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 9px;
  padding: 2px 7px;
  border-radius: 4px;
  cursor: pointer
}

.seg-switch button.chosen {
  background: var(--surface);
  color: #4179d1;
  font-weight: 700;
  box-shadow: 0 1px 3px rgba(20, 40, 80, .1)
}

.seg-switch button:disabled {
  opacity: .4;
  cursor: not-allowed
}

.seg-link {
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 9px;
  cursor: pointer;
  padding: 0;
  text-decoration: underline
}

.seg-link:hover {
  color: #4179d1
}

.json-tree {
  max-height: 400px;
  overflow: auto;
  padding: 8px 10px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--soft)
}

.json-collapsed {
  padding: 12px;
  border: 1px dashed var(--line);
  border-radius: 8px;
  font-size: 10px;
  color: var(--muted);
  text-align: center
}

.json-output {
  margin: 0;
  max-height: 400px;
  overflow: auto;
  padding: 10px 12px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--soft);
  color: var(--ink);
  font: 10px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace;
  white-space: pre;
  tab-size: 2
}

.warn-line {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 10px;
  padding: 8px 10px;
  border-radius: 8px;
  font-size: 10px;
  background: rgba(224, 160, 90, .1);
  color: #b9762f
}

.warn-line.subtle {
  background: var(--soft);
  color: var(--muted)
}

.json-actions {
  display: flex;
  gap: 7px
}

.ghost-button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 12px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font-size: 10px;
  cursor: pointer
}

.ghost-button:hover:not(:disabled) {
  border-color: #b9d0f6;
  color: #4179d1
}

.ghost-button:disabled {
  opacity: .5;
  cursor: not-allowed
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
  color: #e05a5a
}

@media (max-width: 980px) {
  .json-grid {
    grid-template-columns: 1fr
  }

  .json-stats {
    grid-template-columns: repeat(2, 1fr)
  }
}
</style>
