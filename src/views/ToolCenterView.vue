<script setup lang="ts">
import {computed} from 'vue';
import {useAppStore} from '../stores/app';
import {useRoute, useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {ArrowUpRight, Code2, Files, FileText, Image, Search, Sparkles, Table2, Type} from 'lucide-vue-next';

const store = useAppStore();
const router = useRouter();
const route = useRoute();
const {t} = useI18n();
/** 分类由路由决定：/tools 为全部工具，/tools/:category 为对应分类（PRD 4.2） */
const category = computed(() => route.name === 'tool-category' ? String(route.params.category || 'all') : 'all');
const heading = computed(() => category.value === 'all' ? t('nav.toolbox') : t(`groups.${category.value}`));
const icons: Record<string, any> = {Files, Image, FileText, Table2, Type, Code2};
const tools = computed(() => store.tools.filter(tool => category.value === 'all' || tool.categoryKey === category.value));

function pick(id: string) {
  router.push(id === 'all' ? '/tools' : `/tools/${id}`);
}

function open(id: string) {
  store.openTool(id);
  router.push(store.page === 'tool' ? `/tool/${id}` : `/coming/${id}`);
}

function toolName(tool: { name: string; description: string; aliases: string[] }) {
  return `${tool.name} ${tool.description} ${tool.aliases.join('')}`.toLowerCase();
}
</script>

<template>
  <div class="page-content secondary-page">
    <div class="secondary-title">
      <div>
        <div class="crumb-line"><span>{{ t('nav.toolbox') }}</span></div>
        <h1>{{ heading }}</h1>
        <p>{{ t('home.popularDesc') }}</p></div>
    </div>
    <div class="tool-center-controls">
      <button :class="{active:category==='all'}" @click="pick('all')">{{ t('nav.allTools') }}</button>
      <button v-for="item in store.categories" :key="item.id" :class="{active:category===item.id}"
              @click="pick(item.id)">{{ t(item.nameKey) }}
      </button>
      <label>
        <Search :size="15"/>
        <input v-model="store.query" :placeholder="t('search.placeholder')"></label></div>
    <section v-for="group in store.categories.filter(x=>category==='all'||category===x.id)" :key="group.id"
             class="tool-center-group">
      <h2>
        <component :is="icons[group.icon]||Sparkles" :size="18"/>
        {{ t(group.nameKey) }}
      </h2>
      <div class="tool-grid">
        <button
            v-for="tool in tools.filter(x=>x.categoryKey===group.id && (toolName(x).includes(store.query.toLowerCase())))"
            :key="tool.id" class="tool-card" @click="open(tool.id)">
          <div class="tool-icon">
            <component :is="icons[group.icon]||Files" :size="21"/>
          </div>
          <div class="tool-meta"><b>{{ tool.name }}</b><small>{{ tool.description }}</small></div>
          <ArrowUpRight class="tool-arrow" :size="16"/>
        </button>
      </div>
    </section>
  </div>
</template>
