<script setup lang="ts">
import {onBeforeUnmount, onMounted} from 'vue';
import {useRouter} from 'vue-router';
import {invoke} from '@tauri-apps/api/core';
import {pendingOpenPath} from './services/mdOpen';

const router = useRouter();
let unlisten: (() => void) | null = null;

/** 系统文件关联 / 最近文档唤起：切到 Markdown 页并排队打开 */
async function routeOpen(path: string) {
  if (!path) return;
  pendingOpenPath.value = path;
  if (router.currentRoute.value.name !== 'markdown') {
    try {
      await router.push('/markdown');
    } catch { /* 重复导航忽略 */ }
  }
}

onMounted(async () => {
  if (!('__TAURI_INTERNALS__' in window)) return;
  try {
    const {listen} = await import('@tauri-apps/api/event');
    unlisten = await listen<string>('open-markdown-path', event => {
      void routeOpen(event.payload);
    });
  } catch { /* 忽略 */ }
  // 启动参数里带的 .md（Windows / Linux 文件关联双击）
  try {
    const paths = await invoke<string[]>('take_open_paths');
    if (paths?.length) await routeOpen(paths[0]);
  } catch { /* 忽略 */ }
});

onBeforeUnmount(() => {
  unlisten?.();
  unlisten = null;
});
</script>

<template>
  <RouterView/>
</template>
