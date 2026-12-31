<script setup lang="ts">
import {computed, ref, watch} from 'vue';
import {AlertTriangle, CheckCircle2, Code2, Copy, LoaderCircle, Search} from 'lucide-vue-next';
import type {ApiExecutionResult} from '../../types/apiStudio';
import JsonTree from '../JsonTree.vue';
import {parseJsonTree} from '../../services/jsonTree';

const props = defineProps<{
    result: ApiExecutionResult | null;
    sending: boolean;
    error: string;
    cancelled: boolean;
}>();
const emit = defineEmits<{(e: 'copy'): void}>();

const respTab = ref<'body' | 'headers' | 'cookies'>('body');
const bodyMode = ref<'pretty' | 'raw'>('pretty');
const searchQuery = ref('');
const showHeaders = ref(true);
const copied = ref(false);

const statusTone = computed(() => {
    const s = props.result?.status ?? 0;
    if (s >= 200 && s < 300) return 'ok';
    if (s >= 300 && s < 400) return 'redirect';
    if (s >= 400 && s < 500) return 'client';
    if (s >= 500) return 'server';
    return 'none';
});

const treeNode = computed(() => {
    const r = props.result;
    if (!r || r.binary || !r.body) return null;
    const t = r.body.trimStart();
    if (!t.startsWith('{') && !t.startsWith('[')) return null;
    return parseJsonTree(r.body);
});

const displayBody = computed(() => {
    let body = props.result?.body ?? '';
    if (searchQuery.value.trim() && bodyMode.value === 'raw') {
        // raw 模式下按行过滤作为简易搜索高亮
        const q = searchQuery.value.toLowerCase();
        body = body.split('\n').filter(line => line.toLowerCase().includes(q)).join('\n');
    }
    return body;
});

watch(() => props.result, () => { respTab.value = 'body'; copied.value = false; searchQuery.value = ''; });

async function copyBody() {
    if (!props.result?.body) return;
    try {
        await navigator.clipboard.writeText(props.result.body);
        copied.value = true;
        setTimeout(() => { copied.value = false; }, 1600);
    } catch { /* 剪贴板不可用时静默 */ }
}

function fmtSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / 1024 / 1024).toFixed(2)} MB`;
}
function fmtTime(ms: number): string {
    const d = new Date(ms);
    return d.toLocaleTimeString('zh-CN', {hour12: false});
}
</script>

<template>
  <div class="response-viewer">
    <div v-if="sending" class="state-box">
      <LoaderCircle class="spin" :size="20"/>
      <b>请求发送中…</b>
      <span>可点击顶部「取消」中止本次请求</span>
    </div>

    <div v-else-if="error" class="state-box error">
      <AlertTriangle :size="20"/>
      <b>请求失败</b>
      <span class="err-detail">{{ error }}</span>
    </div>

    <div v-else-if="cancelled" class="state-box">
      <AlertTriangle :size="20"/>
      <b>请求已取消</b>
      <span>本次请求已被手动中止，配置仍保留，可重新发送</span>
    </div>

    <template v-else-if="result">
      <div class="status-bar">
        <span class="status-badge" :class="statusTone">{{ result.status }} {{ result.statusText }}</span>
        <span class="metric"><b>{{ result.elapsedMs }} ms</b><small>耗时</small></span>
        <span class="metric"><b>{{ fmtSize(result.sizeBytes) }}</b><small>大小</small></span>
        <span class="metric"><b>{{ fmtTime(result.startedAt) }}</b><small>开始时间</small></span>
        <span class="metric"><b>{{ result.success ? '成功' : '失败' }}</b><small>执行状态</small></span>
      </div>
      <div v-if="result.redirected" class="final-url"><span>重定向至</span><code>{{ result.finalUrl }}</code></div>

      <div class="resp-tabs">
        <button v-for="t in (['body','headers','cookies'] as const)" :key="t" :class="{active: respTab === t}" @click="respTab = t">
          {{ t === 'body' ? 'Body' : t === 'headers' ? `Headers (${result.headers.length})` : `Cookies (${result.cookies.length})` }}
        </button>
      </div>

      <div class="resp-content">
        <!-- Body -->
        <template v-if="respTab === 'body'">
          <div class="body-toolbar">
            <div class="seg-switch">
              <button :class="{chosen: bodyMode === 'pretty'}" @click="bodyMode = 'pretty'">Pretty</button>
              <button :class="{chosen: bodyMode === 'raw'}" @click="bodyMode = 'raw'">Raw</button>
            </div>
            <div class="toolbar-right">
              <div class="search-box" v-if="bodyMode === 'raw'"><Search :size="12"/><input v-model="searchQuery" placeholder="过滤行"></div>
              <button class="ghost-btn" @click="copyBody">
                <CheckCircle2 v-if="copied" :size="12"/><Copy v-else :size="12"/> {{ copied ? '已复制' : '复制' }}
              </button>
            </div>
          </div>
          <div v-if="!result.body" class="empty-line">响应体为空。</div>
          <div v-else-if="bodyMode === 'pretty' && treeNode" class="resp-tree">
            <JsonTree :node="treeNode" :expand-depth="3"/>
          </div>
          <pre v-else class="resp-body">{{ displayBody }}</pre>
          <div v-if="result.binary" class="binary-hint"><AlertTriangle :size="12"/> 响应含非文本字节，上方以替换字符显示，可能不完整。</div>
        </template>

        <!-- Headers -->
        <div v-else-if="respTab === 'headers'" class="header-list">
          <div v-for="(h, i) in result.headers" :key="i" class="header-item">
            <span class="h-name">{{ h.name }}</span><span class="h-val">{{ h.value }}</span>
          </div>
          <div v-if="!result.headers.length" class="empty-line">无响应头。</div>
        </div>

        <!-- Cookies -->
        <div v-else class="cookie-list">
          <div v-for="(c, i) in result.cookies" :key="i" class="cookie-item">
            <b>{{ c.name }}</b><span class="cookie-val">{{ c.value }}</span>
            <small v-if="c.domain || c.path">Domain: {{ c.domain || '-' }} · Path: {{ c.path || '-' }}</small>
          </div>
          <div v-if="!result.cookies.length" class="empty-line">响应未设置 Cookie。</div>
        </div>
      </div>
    </template>

    <div v-else class="state-box empty">
      <div class="empty-icon"><Code2 :size="22"/></div>
      <b>尚无响应</b>
      <span>配置好请求后点击「发送」，状态码、响应头与响应体会显示在这里</span>
    </div>
  </div>
</template>

<style scoped>
.response-viewer { display: flex; flex-direction: column; height: 100%; min-height: 0; }
.state-box { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; height: 100%; min-height: 260px; text-align: center; color: var(--muted); }
.state-box b { font-size: 13px; color: var(--ink); }
.state-box span { font-size: 10px; max-width: 80%; line-height: 1.6; word-break: break-word; }
.state-box .err-detail { color: var(--status-danger-fg); }
.empty-icon { width: 52px; height: 52px; border-radius: 14px; background: var(--soft); color: var(--brand); display: flex; align-items: center; justify-content: center; }
.spin { animation: spin 1s linear infinite; color: var(--brand); }
@keyframes spin { to { transform: rotate(360deg); } }

.status-bar { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; padding: 12px 14px 10px; }
.status-badge { display: inline-flex; align-items: center; height: 30px; padding: 0 12px; border-radius: 8px; font-size: 12px; font-weight: 700; }
.status-badge.ok { background: rgba(70,170,110,.15); color: var(--status-success-fg); }
.status-badge.redirect { background: rgba(70,130,220,.14); color: var(--accent); }
.status-badge.client { background: rgba(224,160,90,.16); color: var(--status-warning-fg); }
.status-badge.server { background: rgba(224,90,90,.14); color: var(--status-danger-fg); }
.status-badge.none { background: var(--soft); color: var(--muted); }
.metric { display: flex; flex-direction: column; }
.metric b { font-size: 12px; color: var(--ink); }
.metric small { font-size: 9px; color: var(--muted); }
.final-url { display: flex; gap: 8px; font-size: 10px; color: var(--muted); padding: 7px 14px; }
.final-url code { color: var(--ink); word-break: break-all; }

.resp-tabs { display: flex; gap: 2px; padding: 0 14px; border-bottom: 1px solid var(--line); }
.resp-tabs button { border: 0; background: transparent; color: var(--muted); font-size: 10px; padding: 8px 10px; cursor: pointer; border-bottom: 2px solid transparent; }
.resp-tabs button.active { color: var(--brand); border-bottom-color: var(--brand); font-weight: 600; }
.resp-content { flex: 1; min-height: 0; overflow: auto; padding: 10px 14px 16px; }

.body-toolbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
.seg-switch { display: inline-flex; padding: 2px; gap: 2px; border: 1px solid var(--line); border-radius: 6px; background: var(--soft); }
.seg-switch button { border: 0; background: transparent; color: var(--muted); font-size: 9px; padding: 3px 10px; border-radius: 4px; cursor: pointer; }
.seg-switch button.chosen { background: var(--surface); color: var(--brand); font-weight: 700; }
.toolbar-right { display: flex; align-items: center; gap: 8px; }
.search-box { display: flex; align-items: center; gap: 4px; border: 1px solid var(--line); border-radius: 6px; padding: 0 7px; height: 26px; color: var(--muted); }
.search-box input { border: 0; background: transparent; color: var(--ink); font-size: 10px; width: 110px; outline: 0; }
.ghost-btn { display: inline-flex; align-items: center; gap: 5px; height: 26px; padding: 0 10px; border: 1px solid var(--line); background: var(--surface); color: var(--ink); border-radius: 6px; font-size: 10px; cursor: pointer; }
.ghost-btn:hover { color: var(--brand); border-color: var(--brand); }

.resp-body, .resp-tree { margin: 0; padding: 12px; border: 1px solid var(--line); border-radius: 8px; background: var(--soft); color: var(--ink); font: 10px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace; white-space: pre-wrap; word-break: break-word; tab-size: 2; max-height: none; }
.binary-hint, .empty-line { display: flex; align-items: center; gap: 6px; font-size: 10px; color: var(--muted); margin-top: 8px; }
.header-list, .cookie-list { display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
.header-item { display: grid; grid-template-columns: 170px 1fr; gap: 10px; padding: 7px 10px; font-size: 10px; border-bottom: 1px solid var(--line); }
.header-item:last-child, .cookie-item:last-child { border-bottom: 0; }
.h-name { color: var(--brand); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; word-break: break-all; }
.h-val { color: var(--ink); word-break: break-all; }
.cookie-item { display: flex; flex-direction: column; gap: 2px; padding: 8px 10px; font-size: 10px; border-bottom: 1px solid var(--line); }
.cookie-item b { color: var(--ink); }
.cookie-val { color: var(--brand); font-family: ui-monospace, monospace; word-break: break-all; }
.cookie-item small { color: var(--muted); }
</style>
