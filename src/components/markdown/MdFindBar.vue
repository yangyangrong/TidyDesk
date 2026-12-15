<script setup lang="ts">
/**
 * 查找 / 替换栏：只负责输入与发出意图，匹配逻辑在 useMarkdownFind。
 */
import {ref} from 'vue';
import {Search, X} from 'lucide-vue-next';
import type {FindInfo} from '../../markdown/types';

defineProps<{
  query: string;
  replace: string;
  info: FindInfo;
  caseSensitive: boolean;
}>();

const emit = defineEmits<{
  'update:query': [value: string];
  'update:replace': [value: string];
  find: [backwards: boolean];
  'replace-one': [];
  'replace-all': [];
  'toggle-case': [];
  close: [];
}>();

const queryInput = ref<HTMLInputElement | null>(null);
const replaceInput = ref<HTMLInputElement | null>(null);

function focusInput() {
  queryInput.value?.focus();
  queryInput.value?.select();
}

function onQueryInput(event: Event) {
  emit('update:query', (event.target as HTMLInputElement).value);
}

function onReplaceInput(event: Event) {
  emit('update:replace', (event.target as HTMLInputElement).value);
}

function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    event.stopPropagation();
    emit('close');
  }
}

defineExpose({focusInput});
</script>

<template>
  <div class="md-find" role="search" @keydown="onKeydown">
    <Search :size="14" class="md-find-ico"/>
    <input
      ref="queryInput"
      :value="query"
      class="md-find-input"
      placeholder="查找"
      spellcheck="false"
      @input="onQueryInput"
      @keydown.enter.prevent.stop="emit('find', $event.shiftKey)"/>
    <span class="md-find-info">{{ query ? `${info.current}/${info.total}` : '' }}</span>
    <button
      type="button"
      class="md-find-btn"
      :class="{on: caseSensitive}"
      title="区分大小写"
      @mousedown.prevent
      @click="emit('toggle-case')">Aa</button>
    <button type="button" class="md-find-btn" title="上一个（⇧Enter）" @mousedown.prevent @click="emit('find', true)">上一个</button>
    <button type="button" class="md-find-btn" title="下一个（Enter）" @mousedown.prevent @click="emit('find', false)">下一个</button>
    <span class="md-find-sep"></span>
    <input
      ref="replaceInput"
      :value="replace"
      class="md-find-input replace"
      placeholder="替换为"
      spellcheck="false"
      @input="onReplaceInput"
      @keydown.enter.prevent.stop="emit('replace-one')"/>
    <button type="button" class="md-find-btn" title="替换当前匹配" @mousedown.prevent @click="emit('replace-one')">替换</button>
    <button type="button" class="md-find-btn" title="替换全部匹配" @mousedown.prevent @click="emit('replace-all')">全部替换</button>
    <button type="button" class="md-find-close" title="关闭（Esc）" @mousedown.prevent @click="emit('close')">
      <X :size="14"/>
    </button>
  </div>
</template>
