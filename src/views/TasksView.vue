<script setup lang="ts">
import { useAppStore } from '../stores/app';
import { useI18n } from 'vue-i18n';
import { Clock3, CheckCircle2, FolderOpen, Trash2, Files, Inbox, XCircle, ChevronDown } from 'lucide-vue-next';
import { invoke } from '@tauri-apps/api/core';
import { statusLabel } from '../i18n';
import { onMounted, ref } from 'vue';
import type { TaskItem } from '../types';

const store = useAppStore();
const { t } = useI18n();
async function clear() { if (confirm(t('tasks.clearConfirm'))) { await invoke('clear_tasks'); await store.refreshTasks(); } }
const selected = ref<string | null>(null);
const details = ref<TaskItem[]>([]);
const detailError = ref('');
async function toggleDetails(id: string) {
  if (selected.value === id) { selected.value = null; return; }
  selected.value = id; detailError.value = '';
  try { const result = await invoke<{items: TaskItem[]}>('get_task', { taskId: id }); details.value = result?.items ?? []; }
  catch (error) { details.value = []; detailError.value = String(error); }
}
async function cancel(id: string) {
  try { await invoke('cancel_managed_task', { taskId: id }); await store.refreshTasks(); }
  catch (error) { detailError.value = String(error); }
}
onMounted(() => store.refreshTasks());
</script>

<template>
  <div class="page-content secondary-page">
    <div class="secondary-title">
      <div>
        <div class="crumb-line"><span>{{ t('nav.personal') }}</span></div>
        <h1>{{ t('tasks.title') }}</h1>
        <p>{{ t('tasks.desc') }}</p>
      </div>
      <button v-if="store.tasks.length" class="outline-btn" @click="clear"><Trash2 :size="15"/> {{ t('tasks.clear') }}</button>
    </div>
    <div class="task-summary">
      <div><span class="summary-icon blue"><Clock3/></span><span><small>{{ t('tasks.summaryAll') }}</small><b>{{ store.tasks.length }}</b></span></div>
      <div><span class="summary-icon green"><CheckCircle2/></span><span><small>{{ t('tasks.summarySuccess') }}</small><b>{{ store.tasks.reduce((n,x)=>n+x.succeeded,0) }}</b></span></div>
      <div><span class="summary-icon orange"><Files/></span><span><small>{{ t('tasks.summaryLocal') }}</small><b>100%</b></span></div>
    </div>
    <div class="history-card">
      <div class="history-head"><b>{{ t('tasks.recentTitle') }}</b><span>{{ t('tasks.recentDesc') }}</span></div>
      <div v-if="!store.tasks.length" class="history-empty">
        <div><Inbox :size="25"/></div>
        <b>{{ t('tasks.empty') }}</b>
        <p>{{ t('tasks.emptyDesc') }}</p>
      </div>
      <div v-else class="history-list">
        <article v-for="task in store.tasks" :key="task.id" class="history-entry">
        <div class="history-row">
          <div class="history-file-icon"><Files :size="19"/></div>
          <div class="history-main">
            <b>{{ store.tools.find(tool => tool.id === task.toolId)?.name || task.toolId }}</b>
            <small>{{ new Date(task.createdAt).toLocaleString() }}　·　{{ t('common.filesCount', { n: task.total }) }}</small>
          </div>
          <span class="history-result">
            <CheckCircle2 :size="15"/>{{ t('common.successCount', { n: task.succeeded }) }}
            <em v-if="task.failed"> · {{ t('common.failedCount', { n: task.failed }) }}</em>
          </span>
          <button class="history-output" @click="invoke('reveal_directory',{path:task.outputDir})"><FolderOpen :size="15"/>{{ t('tasks.openOutput') }}</button>
          <span class="history-status">{{ statusLabel(task.status) }}</span>
          <button class="history-output" @click="toggleDetails(task.id)"><ChevronDown :size="15"/>详情</button>
          <button v-if="task.status==='pending'||task.status==='running'" class="history-output" @click="cancel(task.id)"><XCircle :size="15"/>取消</button>
        </div>
        <div v-if="selected===task.id" class="task-detail-list">
          <p v-if="detailError">{{ detailError }}</p>
          <p v-else-if="!details.length">暂无逐项记录</p>
          <div v-for="item in details" :key="item.taskId+item.inputName" class="task-detail-row">
            <span>{{ item.inputName }}</span><b>{{ item.status }}</b><small v-if="item.message">{{ item.message }}</small>
          </div>
        </div>
        </article>
      </div>
    </div>
    <div class="local-foot">
      <span class="local-foot-icon"><Clock3 :size="17"/></span>
      <span><b>{{ t('tasks.footTitle') }}</b><small>{{ t('tasks.footDesc') }}</small></span>
    </div>
  </div>
</template>
