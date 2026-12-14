<script setup lang="ts">
import {computed, ref, watch} from 'vue';
import {useRoute, useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {invoke} from '@tauri-apps/api/core';
import {useAppStore} from '../stores/app';
import {statusLabel} from '../i18n';
import {ChevronRight, Clock3, Files, FolderOpen, Inbox} from 'lucide-vue-next';
import type {TaskItem} from '../types';

const route = useRoute(), router = useRouter(), store = useAppStore();
const {t} = useI18n();
const taskId = computed(() => String(route.params.id || ''));

/** 统一成扁平对象，模板里不必再处理 undefined */
const detail = computed(() => {
  const task = store.tasks.find(x => x.id === taskId.value);
  if (!task) return {
    exists: false,
    id: taskId.value,
    toolName: '',
    created: '',
    status: '',
    files: '',
    outputDir: undefined as string | undefined
  };
  return {
    exists: true,
    id: task.id,
    toolName: store.tools.find(tool => tool.id === task.toolId)?.name || task.toolId,
    created: new Date(task.createdAt).toLocaleString(),
    status: statusLabel(task.status),
    files: `${t('common.filesCount', {n: task.total})}　·　${t('common.successCount', {n: task.succeeded})}${task.failed ? ` · ${t('common.failedCount', {n: task.failed})}` : ''}`,
    outputDir: task.outputDir
  };
});

const items = ref<TaskItem[]>([]);
const error = ref('');
watch(taskId, async id => {
  items.value = [];
  error.value = '';
  if (!id) return;
  try {
    const result = await invoke<{ items: TaskItem[] }>('get_task', {taskId: id});
    items.value = result?.items ?? [];
  } catch (e) {
    error.value = String(e);
  }
}, {immediate: true});

function open(id: string) {
  router.push(`/tasks/detail/${id}`);
}

function reveal(path?: string) {
  if (path) void invoke('reveal_directory', {path});
}
</script>

<template>
  <div class="page-content secondary-page">
    <div class="secondary-title">
      <div>
        <div class="crumb-line"><span>{{ t('nav.tasks') }}</span></div>
        <h1>{{ t('tasks.sections.detail.title') }}</h1>
        <p>{{ t('tasks.sections.detail.desc') }}</p>
      </div>
      <button class="outline-btn" @click="router.push('/tasks/history')">{{ t('tasks.detailBack') }}</button>
    </div>

    <!-- 未指定任务：先从最近任务里选一条 -->
    <div v-if="!taskId" class="history-card">
      <div class="history-head"><b>{{ t('tasks.detailPick') }}</b><span>{{ t('tasks.detailPickDesc') }}</span></div>
      <div v-if="!store.tasks.length" class="history-empty">
        <div>
          <Inbox :size="25"/>
        </div>
        <b>{{ t('tasks.empty') }}</b>
        <p>{{ t('tasks.emptyDesc') }}</p>
      </div>
      <div v-else class="history-list">
        <article v-for="row in store.tasks" :key="row.id" class="history-entry">
          <div class="history-row" style="cursor:pointer" @click="open(row.id)">
            <div class="history-file-icon">
              <Files :size="19"/>
            </div>
            <div class="history-main">
              <b>{{ store.tools.find(tool => tool.id === row.toolId)?.name || row.toolId }}</b>
              <small>{{ new Date(row.createdAt).toLocaleString() }}　·　{{
                  t('common.filesCount', {n: row.total})
                }}</small>
            </div>
            <span class="history-status">{{ statusLabel(row.status) }}</span>
            <ChevronRight :size="16"/>
          </div>
        </article>
      </div>
    </div>

    <!-- 指定任务：任务信息 + 逐项结果 -->
    <template v-else>
      <div v-if="detail.exists" class="history-card">
        <div class="history-head"><b>{{ detail.toolName }}</b><span>{{ detail.id }}</span></div>
        <div class="task-detail-list">
          <div class="task-detail-row"><span>{{ t('tasks.detailCreated') }}</span><b>{{ detail.created }}</b></div>
          <div class="task-detail-row"><span>{{ t('tasks.detailStatus') }}</span><b>{{ detail.status }}</b></div>
          <div class="task-detail-row"><span>{{ t('tasks.detailFiles') }}</span><b>{{ detail.files }}</b></div>
          <div class="task-detail-row"><span>{{ t('tasks.detailOutput') }}</span><b>
            <button class="history-output" @click="reveal(detail.outputDir)">
              <FolderOpen :size="15"/>
              {{ t('tasks.openOutput') }}
            </button>
          </b></div>
        </div>
      </div>
      <div v-else class="history-card">
        <div class="history-empty">
          <div>
            <Inbox :size="25"/>
          </div>
          <b>{{ t('tasks.empty') }}</b>
          <p>{{ detail.id }}</p></div>
      </div>

      <div class="history-card">
        <div class="history-head"><b>{{ t('tasks.recentTitle') }}</b><span>{{ t('tasks.recentDesc') }}</span></div>
        <div class="history-list">
          <p v-if="error" style="padding:12px">{{ error }}</p>
          <p v-else-if="!items.length" style="padding:12px">{{ t('tasks.detailNoItems') }}</p>
          <div v-for="item in items" :key="item.taskId + item.inputName" class="task-detail-row">
            <span>{{ item.inputName }}</span><b>{{ item.status }}</b><small v-if="item.message">{{
              item.message
            }}</small>
          </div>
        </div>
      </div>
    </template>

    <div class="local-foot">
      <span class="local-foot-icon"><Clock3 :size="17"/></span>
      <span><b>{{ t('tasks.footTitle') }}</b><small>{{ t('tasks.footDesc') }}</small></span>
    </div>
  </div>
</template>
