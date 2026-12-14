<script setup lang="ts">import {computed, onBeforeUnmount, ref} from 'vue';
import {useAppStore} from '../stores/app';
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
  Upload
} from 'lucide-vue-next';
import type {RenameItem, Task, TaskRequest} from '../types';

const store = useAppStore();
const items = ref<RenameItem[]>([]), rule = ref('prefix'), value = ref('整理_'), find = ref(''), replacement = ref(''),
    start = ref(1), digits = ref(2), busy = ref(false), done = ref(false), outputDir = ref(''),
    errors = ref<string[]>([]), dragging = ref(false);
const notice = ref('');
let unlisten: (() => void) | undefined;
let submittedId = '';
const steps = ['选择文件', '设置规则', '预览结果', '开始处理'];
const currentStep = computed(() => busy.value ? 3 : items.value.length ? 2 : 0);
const collisionCount = computed(() => items.value.filter(i => i.status === 'conflict').length);
const ready = computed(() => items.value.length > 0 && collisionCount.value === 0 && !busy.value && (rule.value !== 'replace' || find.value.length > 0));
const outputLabel = computed(() => outputDir.value || '选择文件后自动创建「TidyDesk 输出」文件夹');

function transformed(name: string, index: number) {
  const dot = name.lastIndexOf('.'), stem = dot > 0 ? name.slice(0, dot) : name, ext = dot > 0 ? name.slice(dot) : '';
  let base = rule.value === 'prefix' ? value.value + stem : rule.value === 'suffix' ? stem + value.value : rule.value === 'replace' ? stem.split(find.value || '\0').join(replacement.value) : value.value + String(start.value + index).padStart(digits.value, '0');
  return base + ext
}

function validate() {
  const names = new Set<string>();
  items.value.forEach((it, i) => {
    it.proposed = transformed(it.original, i);
    const key = it.proposed.toLocaleLowerCase();
    it.status = names.has(key) ? 'conflict' : 'ready';
    names.add(key)
  });
}

async function addFiles() {
  try {
    const selected = await open({multiple: true, directory: false, title: '选择要重命名的文件'});
    if (selected) {
      for (const path of Array.isArray(selected) ? selected : [selected]) {
        const original = path.split(/[\\/]/).pop() || path;
        if (!items.value.some(x => x.source === path)) items.value.push({
          source: path,
          original,
          proposed: original,
          status: 'ready'
        })
      }
      if (!outputDir.value && items.value[0]) {
        const p = items.value[0].source;
        outputDir.value = p.slice(0, Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\')) + 1) + 'TidyDesk 输出'
      }
      validate();
      done.value = false;
      notice.value = '已添加文件，设置命名规则后可预览结果。'
    }
  } catch (e) {
    notice.value = '无法打开文件选择器：' + String(e)
  }
}

function handleDrop(e: DragEvent) {
  dragging.value = false;
  const fs = Array.from(e.dataTransfer?.files || []);
  fs.forEach(f => {
    const path = (f as any).path || f.name;
    if (!items.value.some(x => x.source === path)) items.value.push({
      source: path,
      original: f.name,
      proposed: f.name,
      status: 'ready'
    })
  });
  validate();
  notice.value = fs.length ? '文件已添加。若在浏览器预览，文件路径需在桌面应用中重新选择。' : ''
}

async function chooseOutput() {
  try {
    const d = await open({title: '选择输出文件夹', directory: true, multiple: false});
    if (typeof d === 'string') outputDir.value = d
  } catch (e) {
    notice.value = '无法选择输出目录：' + String(e)
  }
}

async function startTask() {
  if (!ready.value) return;
  try {
    if (!outputDir.value) {
      await chooseOutput();
      if (!outputDir.value) return;
    }
    if (!confirm(`将在「${outputDir.value}」中创建重命名后的副本。原文件不会更改。继续吗？`)) return;
    busy.value = true;
    done.value = false;
    errors.value = [];
    store.running = true;
    store.progress = {completed: 0, total: items.value.length, current: ''};
    unlisten = await listen<any>('task-progress', e => {
      if (e.payload?.taskId !== submittedId) return;
      store.progress = {completed: e.payload.completed, total: e.payload.total, current: e.payload.current}
    });
    submittedId = crypto.randomUUID();
    const req: TaskRequest = {
      taskId: submittedId,
      toolId: 'rename',
      inputs: items.value.map(x => x.source),
      outputDir: outputDir.value,
      options: {
        rule: rule.value,
        value: value.value,
        find: find.value || null,
        replacement: replacement.value || null,
        start: start.value,
        digits: digits.value,
        conflict: 'fail'
      }
    };
    let stopResult: (() => void) | undefined;
    stopResult = await listen<any>('task-result', e => {
      if (e.payload?.taskId !== submittedId || !e.payload?.managed) return;
      stopResult?.();
      errors.value = (e.payload.failed || []).map((x: any) => x.message);
      done.value = true;
      busy.value = false;
      store.running = false;
      items.value.forEach(i => i.status = 'done');
      notice.value = `处理完成：${e.payload.status}`;
      void store.refreshTasks()
    });
    const accepted = await invoke<Task>('submit_task', {req});
    submittedId = accepted.id;
    await store.refreshTasks();
    notice.value = '任务已提交，正在执行。'
  } catch (e) {
    notice.value = '任务未能完成：' + String(e);
    errors.value = [String(e)];
    busy.value = false;
    store.running = false;
    unlisten?.()
  }
}

function removeItem(i: number) {
  items.value.splice(i, 1);
  validate()
}

function clear() {
  items.value = [];
  done.value = false;
  notice.value = '';
  errors.value = []
}

const native = (window as any).__TAURI_INTERNALS__ !== undefined;
onBeforeUnmount(() => unlisten?.());
</script>
<template>
  <div class="page-content tool-page">
    <div class="tool-page-title">
      <div>
        <div class="crumb-line"><span>文件处理</span>
          <ChevronRight :size="14"/>
          <b>批量重命名</b></div>
        <h1>批量重命名</h1>
        <p>快速批量修改文件名，支持多种命名规则。</p></div>
      <button class="help-button">
        <Info :size="16"/>
        使用帮助
      </button>
    </div>
    <div class="stepper">
      <div v-for="(s,i) in steps" :key="s" class="step" :class="{complete:i<currentStep,active:i===currentStep}"><span
          class="step-number"><Check v-if="i<currentStep"
                                     :size="14"/>{{ i >= currentStep ? `0${i + 1}` : '' }}</span><b>{{ s }}</b><span
          v-if="i<steps.length-1" class="step-line"></span></div>
    </div>
    <div class="rename-grid">
      <section class="config-card">
        <div class="card-head">
          <div><span class="card-kicker">STEP 01</span>
            <h2>添加文件</h2>
            <p>选择文件，原始文件会安全保留</p></div>
          <span class="count-tag"><Files :size="14"/> {{ items.length }} 个文件</span></div>
        <div class="drop-zone" :class="{dragging}" @dragover.prevent="dragging=true" @dragleave.prevent="dragging=false"
             @drop.prevent="handleDrop">
          <div class="upload-art">
            <Upload :size="24"/>
          </div>
          <b>拖放文件到这里</b><span>或点击下方按钮选择本地文件</span>
          <button class="select-files" @click="addFiles">
            <FolderOpen :size="16"/>
            选择文件
          </button>
          <small>支持多选 · 原文件不会被修改</small></div>
        <div v-if="items.length" class="file-list">
          <div v-for="(it,i) in items.slice(0,5)" :key="it.source" class="file-row"><span class="file-type"><FileText
              :size="17"/></span><span class="file-name" :title="it.original">{{ it.original }}</span><span
              class="file-size">就绪</span><span class="file-status" :class="it.status"><AlertTriangle
              v-if="it.status==='conflict'" :size="14"/><CheckCircle2 v-else :size="14"/></span>
            <button class="remove-file" :disabled="busy" @click="removeItem(i)">
              <Minus :size="14"/>
            </button>
          </div>
          <div v-if="items.length>5" class="more-files">还有 {{ items.length - 5 }} 个文件</div>
          <button class="add-more" @click="addFiles">
            <Plus :size="14"/>
            添加更多文件
          </button>
        </div>
        <div class="rule-divider"></div>
        <div class="card-head rule-head">
          <div><span class="card-kicker">STEP 02</span>
            <h2>设置命名规则</h2></div>
        </div>
        <label class="form-label">命名方式</label>
        <div class="rule-options">
          <button
              v-for="opt in [{id:'prefix',label:'添加前缀'},{id:'suffix',label:'添加后缀'},{id:'replace',label:'替换文本'},{id:'sequence',label:'序号命名'}]"
              :key="opt.id" :class="{chosen:rule===opt.id}" @click="rule=opt.id;validate()">{{ opt.label }}
          </button>
        </div>
        <div v-if="rule==='prefix'||rule==='suffix'" class="input-wrap">
          <label>{{ rule === 'prefix' ? '前缀内容' : '后缀内容' }}</label><input v-model="value"
                                                                                 :placeholder="rule==='prefix'?'例如：项目资料_':'例如：_已整理'"
                                                                                 @input="validate"></div>
        <div v-if="rule==='replace'" class="replace-fields">
          <div class="input-wrap"><label>查找内容</label><input v-model="find" placeholder="要替换的文本"
                                                                @input="validate"></div>
          <ArrowRight :size="16"/>
          <div class="input-wrap"><label>替换为</label><input v-model="replacement" placeholder="替换后的文本"
                                                              @input="validate"></div>
        </div>
        <div v-if="rule==='sequence'" class="sequence-fields">
          <div class="input-wrap"><label>名称前缀</label><input v-model="value" placeholder="文件_" @input="validate">
          </div>
          <div class="input-wrap narrow"><label>起始编号</label><input v-model.number="start" type="number" min="0"
                                                                       @input="validate"></div>
          <div class="input-wrap narrow"><label>位数</label><input v-model.number="digits" type="number" min="1" max="6"
                                                                   @input="validate"></div>
        </div>
        <div class="safe-option"><span class="safe-option-icon"><ShieldCheck
            :size="17"/></span><span><b>安全模式已开启</b><small>默认输出到新目录，不覆盖原文件</small></span><span
            class="toggle on"><i></i></span></div>
      </section>
      <section class="preview-card">
        <div class="preview-top">
          <div><span class="card-kicker">STEP 03</span>
            <h2>预览新文件名</h2>
            <p>确认每一项变更后再开始处理</p></div>
          <button class="refresh-button" :disabled="!items.length" @click="validate">
            <RotateCcw :size="15"/>
            更新预览
          </button>
        </div>
        <div v-if="!items.length" class="preview-empty">
          <div class="preview-illustration">
            <div class="preview-sheet"><i></i><i></i><i></i>
              <ArrowRight :size="18"/>
            </div>
          </div>
          <b>添加文件后查看预览</b><span>所有名称变更都会在这里逐项展示</span>
          <div class="empty-steps"><span>① 选择文件</span><i></i><span>② 设置规则</span><i></i><span>③ 确认结果</span>
          </div>
        </div>
        <template v-else>
          <div class="preview-summary"><span><i
              class="green-dot"></i>{{ items.length - collisionCount }} 项可执行</span><span v-if="collisionCount"
                                                                                             class="collision-label"><AlertTriangle
              :size="14"/> {{ collisionCount }} 项名称冲突</span><span class="preview-columns"><span>原文件名</span><ArrowRight
              :size="14"/><span>新文件名</span></span></div>
          <div class="preview-list">
            <div v-for="it in items.slice(0,80)" :key="it.source" class="preview-row"
                 :class="{conflict:it.status==='conflict'}"><span class="preview-original"
                                                                  :title="it.original">{{ it.original }}</span>
              <ArrowRight :size="14" class="preview-arrow"/>
              <span class="preview-new" :title="it.proposed">{{ it.proposed }}</span>
              <AlertTriangle v-if="it.status==='conflict'" class="row-warning" :size="15"/>
              <CheckCircle2 v-else class="row-check" :size="15"/>
            </div>
            <div v-if="items.length>80" class="more-files">当前展示前 80 个文件</div>
          </div>
          <div class="output-location">
            <div class="output-icon">
              <FolderOpen :size="17"/>
            </div>
            <div><small>输出位置</small><b :title="outputLabel">{{ outputLabel }}</b></div>
            <button @click="chooseOutput">更改目录</button>
          </div>
          <div v-if="collisionCount" class="warning-banner">
            <AlertTriangle :size="16"/>
            <span>检测到目标名称冲突，请调整规则后重新预览。</span></div>
        </template>
        <div v-if="busy" class="progress-box">
          <div class="progress-head"><span><LoaderCircle class="spin"
                                                         :size="16"/> 正在处理文件…</span><b>{{ store.progress.completed }}
            / {{ store.progress.total }}</b></div>
          <div class="progress-track"><i
              :style="{width:`${store.progress.total?store.progress.completed/store.progress.total*100:0}%`}"></i></div>
          <small>当前文件：{{ store.progress.current }}</small></div>
        <div v-if="done" class="done-banner">
          <CheckCircle2 :size="18"/>
          <div><b>处理已完成</b><small>{{ notice }}</small></div>
          <button @click="invoke('reveal_directory',{path:outputDir})">
            <ExternalLink :size="14"/>
            打开目录
          </button>
        </div>
        <div v-if="errors.length" class="error-list"><b>未完成项目</b><span v-for="e in errors" :key="e">{{ e }}</span>
        </div>
        <div class="preview-actions"><span class="privacy-hint"><ShieldCheck :size="15"/> 本地处理，文件不上传</span>
          <button v-if="items.length&&!busy" class="clear-button" @click="clear">清空</button>
          <button class="run-button" :disabled="!ready" @click="startTask">
            <LoaderCircle v-if="busy" class="spin" :size="16"/>
            <Play v-else :size="15" fill="currentColor"/>
            {{ busy ? '正在处理…' : '开始处理' }}<span
              v-if="!busy">{{ items.length ? ` · ${items.length} 个文件` : '' }}</span></button>
        </div>
        <div v-if="notice&&!done&&!busy" class="inline-notice">{{ notice }}</div>
      </section>
    </div>
    <div class="rename-footnote">
      <ShieldCheck :size="15"/>
      安全提示：处理结果会保存到单独目录，源文件保持不变。 <span>遇到问题？<a>查看帮助</a></span></div>
  </div>
</template>
