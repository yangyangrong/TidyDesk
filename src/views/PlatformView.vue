<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { useI18n } from 'vue-i18n';
import { Workflow, Wrench, Puzzle } from 'lucide-vue-next';

const route = useRoute();
const { t } = useI18n();
/** 三个平台模块共用本页：标题、说明、规划提示都取自当前子项 */
const groupKey = computed(() => route.name === 'my-tools' ? 'myTools' : String(route.name));
const section = computed(() => String(route.params.section || ''));
const title = computed(() => t(`sections.${groupKey.value}.${section.value}.title`));
const desc = computed(() => t(`sections.${groupKey.value}.${section.value}.desc`));
const note = computed(() => t(`sections.${groupKey.value}.note`));
const icon = computed(() => route.name === 'workflows' ? Workflow : route.name === 'my-tools' ? Wrench : Puzzle);
</script>

<template>
  <div class="page-content secondary-page">
    <div class="platform-landing">
      <span><component :is="icon" :size="25"/></span>
      <small>{{ t('platform.badge') }}</small>
      <h1>{{ title }}</h1>
      <p>{{ desc }}</p>
      <div>{{ note }}</div>
    </div>
  </div>
</template>
