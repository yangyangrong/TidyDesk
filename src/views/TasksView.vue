<script setup lang="ts">
import { useAppStore } from '../stores/app';
import { useI18n } from 'vue-i18n';
import { Clock3, CheckCircle2, FolderOpen, Trash2, Files, Inbox } from 'lucide-vue-next';
import { invoke } from '@tauri-apps/api/core';
import { statusLabel } from '../i18n';

const store = useAppStore();
const { t } = useI18n();
function clear() { if (confirm(t('tasks.clearConfirm'))) store.tasks = [] }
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
        <article v-for="task in store.tasks" :key="task.id" class="history-row">
          <div class="history-file-icon"><Files :size="19"/></div>
          <div class="history-main">
            <b>{{ task.name }}</b>
            <small>{{ new Date(task.createdAt).toLocaleString() }}　·　{{ t('common.filesCount', { n: task.total }) }}</small>
          </div>
          <span class="history-result">
            <CheckCircle2 :size="15"/>{{ t('common.successCount', { n: task.succeeded }) }}
            <em v-if="task.failed"> · {{ t('common.failedCount', { n: task.failed }) }}</em>
          </span>
          <button class="history-output" @click="invoke('reveal_directory',{path:task.outputDir})"><FolderOpen :size="15"/>{{ t('tasks.openOutput') }}</button>
          <span class="history-status">{{ statusLabel(task.status) }}</span>
        </article>
      </div>
    </div>
    <div class="local-foot">
      <span class="local-foot-icon"><Clock3 :size="17"/></span>
      <span><b>{{ t('tasks.footTitle') }}</b><small>{{ t('tasks.footDesc') }}</small></span>
    </div>
  </div>
</template>
