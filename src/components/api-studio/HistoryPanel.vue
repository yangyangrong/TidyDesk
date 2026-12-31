<script setup lang="ts">
import {computed, onMounted, ref} from 'vue';
import {History as HistoryIcon, RotateCcw, Search, Trash2, X} from 'lucide-vue-next';
import type {ApiHistoryEntry, ApiRequestConfig} from '../../types/apiStudio';
import * as api from '../../services/apiStudio';

const emit = defineEmits<{(e: 'close'): void; (e: 'restore', config: ApiRequestConfig, method: string, url: string): void}>();

const entries = ref<ApiHistoryEntry[]>([]);
const query = ref('');
const selected = ref<ApiHistoryEntry | null>(null);
const loading = ref(false);

const filtered = computed(() => {
    const q = query.value.trim().toLowerCase();
    if (!q) return entries.value;
    return entries.value.filter(e => e.name.toLowerCase().includes(q) || e.url.toLowerCase().includes(q) || e.method.toLowerCase().includes(q));
});

async function load() {
    loading.value = true;
    try { entries.value = await api.listHistory(200); }
    catch (e) { alert('加载历史失败：' + String(e)); }
    finally { loading.value = false; }
}
onMounted(load);

async function clearAll() {
    if (!confirm('确定清空所有请求历史？此操作不可撤销。')) return;
    try { await api.clearHistory(); selected.value = null; await load(); }
    catch (e) { alert('清空历史失败：' + String(e)); }
}

function restore(entry: ApiHistoryEntry) {
    try {
        const config = JSON.parse(entry.requestSnapshot || '{}') as ApiRequestConfig;
        emit('restore', config, entry.method, entry.url);
        emit('close');
    } catch (e) { alert('恢复请求失败，历史快照损坏：' + String(e)); }
}

function fmtSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    return `${(bytes / 1024).toFixed(1)} KB`;
}
function fmtTime(ms: number): string {
    return new Date(ms).toLocaleString('zh-CN', {hour12: false});
}
const statusTone = (code: number) => code >= 200 && code < 300 ? 'ok' : code >= 400 ? 'err' : 'none';
</script>

<template>
  <div class="panel">
    <div class="panel-head">
      <div><span class="kicker">请求历史</span><h2>执行记录</h2><p>默认保留最近 200 条，响应正文仅保存摘要避免数据库膨胀</p></div>
      <div class="head-actions">
        <button class="clear-btn" @click="clearAll"><Trash2 :size="12"/> 清空</button>
        <button class="close-btn" @click="emit('close')"><X :size="16"/></button>
      </div>
    </div>

    <div class="history-layout">
      <div class="history-list">
        <div class="list-tools">
          <div class="search-box"><Search :size="12"/><input v-model="query" placeholder="搜索历史…"></div>
          <button @click="load" title="刷新">刷新</button>
        </div>
        <div v-for="e in filtered" :key="e.id" class="history-item" :class="{selected: selected?.id === e.id}" @click="selected = e">
          <div class="item-top">
            <span class="method" :class="e.method.toLowerCase()">{{ e.method }}</span>
            <span class="item-name">{{ e.name || '未命名请求' }}</span>
            <span class="status-dot" :class="statusTone(e.statusCode)"></span>
          </div>
          <div class="item-url">{{ e.url }}</div>
          <div class="item-meta">
            <span>{{ e.statusCode ? e.statusCode + ' ' + e.statusText : (e.success ? '成功' : e.errorMessage || '失败') }}</span>
            <span>{{ e.durationMs }} ms</span>
            <span>{{ fmtTime(e.createdAt) }}</span>
          </div>
        </div>
        <div v-if="!filtered.length && !loading" class="empty"><HistoryIcon :size="20"/> 暂无历史记录</div>
      </div>

      <div class="history-detail">
        <template v-if="selected">
          <div class="detail-head"><h3>{{ selected.name || '未命名请求' }}</h3><span class="time">{{ fmtTime(selected.createdAt) }}</span></div>
          <div class="detail-line"><label>请求</label><code>{{ selected.method }} {{ selected.url }}</code></div>
          <div class="detail-grid">
            <div><small>状态码</small><b>{{ selected.statusCode || '-' }} {{ selected.statusText }}</b></div>
            <div><small>耗时</small><b>{{ selected.durationMs }} ms</b></div>
            <div><small>响应大小</small><b>{{ fmtSize(selected.responseSize) }}</b></div>
            <div><small>执行状态</small><b :class="selected.success ? 'ok' : 'err'">{{ selected.success ? '成功' : '失败' }}</b></div>
          </div>
          <div v-if="selected.errorMessage" class="error-msg">{{ selected.errorMessage }}</div>
          <div class="preview-block"><label>响应摘要</label><pre>{{ selected.responsePreview || '（无响应内容）' }}</pre></div>
          <button class="restore-btn" @click="restore(selected)"><RotateCcw :size="13"/> 从历史恢复为新请求</button>
        </template>
        <div v-else class="detail-empty"><HistoryIcon :size="24"/><span>选择一条记录查看详情</span></div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.panel { display: flex; flex-direction: column; height: 100%; }
.panel-head { display: flex; justify-content: space-between; align-items: flex-start; padding-bottom: 12px; border-bottom: 1px solid var(--line); }
.kicker { font-size: 9px; color: var(--brand); text-transform: uppercase; letter-spacing: .08em; }
.panel-head h2 { font-size: 15px; margin: 3px 0; color: var(--ink); }
.panel-head p { font-size: 10px; color: var(--muted); margin: 0; }
.head-actions { display: flex; gap: 6px; align-items: center; }
.clear-btn { display: inline-flex; align-items: center; gap: 4px; border: 1px solid var(--line); background: var(--surface); color: var(--muted); font-size: 10px; border-radius: 6px; padding: 5px 9px; cursor: pointer; }
.clear-btn:hover { color: var(--status-danger-fg); }
.close-btn { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 4px; }
.history-layout { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; flex: 1; min-height: 0; margin-top: 12px; }
.history-list { min-height: 0; overflow-y: auto; border-right: 1px solid var(--line); padding-right: 10px; }
.list-tools { display: flex; gap: 6px; margin-bottom: 8px; }
.search-box { display: flex; align-items: center; gap: 5px; flex: 1; border: 1px solid var(--line); border-radius: 6px; padding: 0 7px; color: var(--muted); }
.search-box input { flex: 1; min-width: 0; border: 0; background: transparent; color: var(--ink); font-size: 10px; outline: 0; }
.list-tools button { border: 1px solid var(--line); background: var(--surface); color: var(--muted); font-size: 10px; border-radius: 6px; padding: 0 9px; cursor: pointer; }
.history-item { padding: 8px 9px; border: 1px solid var(--line); border-radius: 7px; margin-bottom: 6px; cursor: pointer; }
.history-item:hover, .history-item.selected { border-color: var(--brand); background: var(--soft); }
.item-top { display: flex; align-items: center; gap: 6px; }
.method { font-size: 8px; font-weight: 700; padding: 1px 4px; border-radius: 3px; background: var(--soft); color: var(--muted); }
.method.get { color: var(--status-success-fg); } .method.post { color: var(--accent); } .method.put, .method.patch { color: var(--status-warning-fg); } .method.delete { color: var(--status-danger-fg); }
.item-name { flex: 1; font-size: 11px; color: var(--ink); font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.status-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--muted); }
.status-dot.ok { background: var(--status-success-solid); } .status-dot.err { background: var(--status-danger-solid); }
.item-url { font-size: 9px; color: var(--muted); margin-top: 3px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: ui-monospace, monospace; }
.item-meta { display: flex; gap: 10px; font-size: 9px; color: var(--muted); margin-top: 4px; }
.empty { display: flex; flex-direction: column; align-items: center; gap: 7px; padding: 30px; color: var(--muted); font-size: 10px; }
.history-detail { min-height: 0; overflow-y: auto; }
.detail-head { display: flex; align-items: baseline; justify-content: space-between; }
.detail-head h3 { font-size: 13px; margin: 0; color: var(--ink); }
.time { font-size: 9px; color: var(--muted); }
.detail-line { margin-top: 12px; }
.detail-line label, .preview-block label { display: block; font-size: 9px; color: var(--muted); margin-bottom: 4px; }
.detail-line code { display: block; font-size: 10px; color: var(--ink); background: var(--soft); padding: 8px; border-radius: 6px; word-break: break-all; font-family: ui-monospace, monospace; }
.detail-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-top: 12px; }
.detail-grid > div { display: flex; flex-direction: column; gap: 2px; padding: 8px; border: 1px solid var(--line); border-radius: 7px; }
.detail-grid small { font-size: 9px; color: var(--muted); }
.detail-grid b { font-size: 11px; color: var(--ink); }
.detail-grid b.ok { color: var(--status-success-fg); } .detail-grid b.err { color: var(--status-danger-fg); }
.error-msg { margin-top: 10px; padding: 8px; border-radius: 6px; background: rgba(224,90,90,.1); color: var(--status-danger-fg); font-size: 10px; }
.preview-block { margin-top: 12px; }
.preview-block pre { margin: 0; padding: 10px; background: var(--soft); border-radius: 7px; font: 10px/1.6 ui-monospace, monospace; color: var(--ink); white-space: pre-wrap; word-break: break-word; max-height: 200px; overflow: auto; }
.restore-btn { display: inline-flex; align-items: center; gap: 6px; margin-top: 14px; border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 10px; padding: 7px 12px; border-radius: 7px; cursor: pointer; }
.restore-btn:hover { background: var(--soft); }
.detail-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; height: 100%; color: var(--muted); font-size: 11px; }
</style>
