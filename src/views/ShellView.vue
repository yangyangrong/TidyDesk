<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useRouter, useRoute } from 'vue-router';
import { useI18n } from 'vue-i18n';
import { useAppStore } from '../stores/app';
import { Home, Files, Image, FileText, Table2, Type, ChevronDown, ChevronRight, Clock3, Settings, Search, Sun, Moon, Command, X, Sparkles, CircleHelp, PanelLeftClose, PanelLeftOpen, WandSparkles, Workflow, Wrench, Puzzle } from 'lucide-vue-next';
import SettingsDialog from '../components/SettingsDialog.vue';

const store = useAppStore(), router = useRouter(), route = useRoute();
const { t } = useI18n();
const searchOpen = ref(false), collapsed = ref(false), settingsOpen = ref(false);
const icons: any = { Home, Files, Image, FileText, Table2, Type };
const groups = computed(() => store.categories.map(g => ({ key: g.id, icon: g.icon, label: t(g.nameKey) })));
const selected = computed(() => String(route.params.id || route.path.split('/').pop() || ''));
const crumbLabel = computed(() => {
  if (store.page === 'home') return t('topbar.home');
  if (store.page === 'tools') return t('nav.toolbox');
  if (store.page === 'tool') return store.tools.find(x => x.id === selected.value)?.name || t('topbar.tool');
  if (store.page === 'tasks') return t('nav.tasks');
  if (store.page === 'about') return t('topbar.about');
  return t('topbar.tool');
});

function toggle(key: string) { store.expanded = store.expanded === key ? '' : key }
function open(id: string) { store.openTool(id); router.push(store.page === 'tool' ? `/tool/${id}` : `/coming/${id}`) }
function nav(p: 'home' | 'tools' | 'tasks' | 'about' | 'workflows' | 'my-tools' | 'extensions') { store.navigate(p); router.push(p === 'home' ? '/' : `/${p}`) }
function doSearch() { searchOpen.value = true; setTimeout(() => document.querySelector<HTMLInputElement>('#global-search')?.focus(), 0) }
function openSettings() { settingsOpen.value = true }

function onKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); doSearch() }
  if (mod && e.key === ',') { e.preventDefault(); openSettings() }
  if (e.key === 'Escape') { searchOpen.value = false; settingsOpen.value = false }
}

let unlisten: (() => void)[] = [];
onMounted(async () => {
  window.addEventListener('keydown', onKey);
  await Promise.all([store.loadRegistry(), store.refreshTasks()]);
  // macOS 菜单栏「TidyDesk → 设置…」走原生菜单事件
  if ('__TAURI_INTERNALS__' in window) {
    try {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten.push(await listen('open-settings', () => openSettings()));
      unlisten.push(await listen<any>('task-progress', event => {
        store.running = true;
        store.progress = { completed: event.payload.completed, total: event.payload.total, current: event.payload.current };
      }));
      unlisten.push(await listen('task-result', () => { store.running = false; void store.refreshTasks(); }));
    } catch { }
  }
});
onBeforeUnmount(() => { window.removeEventListener('keydown', onKey); unlisten.forEach(stop => stop()) });

watch(() => route.path, () => {
  if (route.path.startsWith('/tool/')) store.openTool(String(route.params.id || route.path.split('/').pop() || ''));
  else if (route.name === 'home') store.page = 'home';
  else if (route.name === 'tasks') store.page = 'tasks';
  else if (route.name === 'tools') store.page = 'tools';
  else if (route.name === 'about') store.page = 'about';
  else if (route.name === 'coming') store.page = 'coming';
});
function changeTheme() {
  store.theme = store.theme === 'dark' ? 'light' : 'dark';
  document.documentElement.dataset.theme = store.theme === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : store.theme;
}
</script>

<template>
  <div class="window" :class="{collapsed}">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark"><WandSparkles :size="20"/></div>
        <div><b>{{ t('app.name') }}</b><small>{{ t('app.tagline') }}</small></div>
        <button class="collapse" :title="collapsed ? t('nav.expand') : t('nav.collapse')" :aria-label="collapsed ? t('nav.expand') : t('nav.collapse')" @click="collapsed=!collapsed">
          <PanelLeftOpen v-if="collapsed" :size="16"/><PanelLeftClose v-else :size="16"/>
        </button>
      </div>
      <button class="search-trigger" @click="doSearch"><Search :size="16"/><span>{{ t('nav.searchTools') }}</span><kbd>⌘ K</kbd></button>
      <div class="nav-scroll">
        <button class="nav-item" :class="{active:store.page==='home'}" @click="nav('home')"><Home :size="17"/>{{ t('nav.home') }}</button>
        <button class="nav-item" :class="{active:store.page==='tools'}" @click="nav('tools')"><Sparkles :size="17"/>{{ t('nav.toolbox') }}</button>
        <div class="nav-caption">{{ t('nav.toolbox') }}</div>
        <section v-for="g in groups" :key="g.key" class="nav-group">
          <button class="nav-item group" :class="{expanded:store.expanded===g.key}" @click="toggle(g.key)">
            <component :is="icons[g.icon]||Sparkles" :size="17"/><span>{{ g.label }}</span>
            <component :is="store.expanded===g.key?ChevronDown:ChevronRight" class="arrow" :size="15"/>
          </button>
          <div v-if="store.expanded===g.key" class="subnav">
            <button v-for="tool in store.tools.filter(x=>x.categoryKey===g.key)" :key="tool.id" class="sub-item" :class="{selected:selected===tool.id}" @click="open(tool.id)">
              <span class="sub-dot"></span>{{ tool.name }}<span v-if="tool.status==='coming'" class="soon-dot"></span>
            </button>
            <button v-if="!store.tools.some(x=>x.categoryKey===g.key)" class="sub-item muted">{{ t('nav.moreSoon') }}</button>
          </div>
        </section>
        <div class="nav-caption separated">{{ t('nav.personal') }}</div>
        <button class="nav-item" :class="{active:route.name==='workflows'}" @click="nav('workflows')"><Workflow :size="17"/>自动化工作流</button>
        <button class="nav-item" :class="{active:route.name==='my-tools'}" @click="nav('my-tools')"><Wrench :size="17"/>我的工具</button>
        <button class="nav-item" :class="{active:route.name==='extensions'}" @click="nav('extensions')"><Puzzle :size="17"/>扩展中心</button>
        <button class="nav-item" :class="{active:store.page==='tasks'}" @click="nav('tasks')"><Clock3 :size="17"/>{{ t('nav.tasks') }}<span v-if="store.tasks.length" class="nav-count">{{ store.tasks.length }}</span></button>
      </div>
      <div class="sidebar-bottom">
        <div class="user-row">
          <div class="avatar">T</div>
          <div><b>{{ t('sidebar.workspace') }}</b><small>{{ t('sidebar.edition') }}</small></div>
          <button class="more" :title="t('nav.settings')" :aria-label="t('nav.settings')" @click="openSettings"><Settings :size="16"/></button>
        </div>
      </div>
    </aside>
    <main class="main">
      <header class="topbar" data-tauri-drag-region>
        <div class="breadcrumbs">
          <span>{{ t('topbar.root') }}</span><ChevronRight :size="14"/>
          <b>{{ crumbLabel }}</b>
        </div>
        <div class="top-actions">
          <span class="local-pill"><span></span>{{ t('topbar.localMode') }}</span>
          <button class="icon-btn" :title="t('topbar.help')"><CircleHelp :size="17"/></button>
          <button class="icon-btn" :title="t('topbar.switchTheme')" @click="changeTheme"><Sun v-if="store.theme==='dark'" :size="17"/><Moon v-else :size="17"/></button>
        </div>
      </header>
      <RouterView/>
    </main>
    <div v-if="searchOpen" class="search-shade" @click.self="searchOpen=false">
      <div class="search-modal">
        <div class="modal-search">
          <Search :size="19"/>
          <input id="global-search" v-model="store.query" :placeholder="t('search.placeholder')" @keydown.enter="store.filteredTools[0]&&open(store.filteredTools[0].id)">
          <kbd>ESC</kbd>
          <button @click="searchOpen=false"><X :size="16"/></button>
        </div>
        <div class="search-results">
          <button v-for="tool in store.filteredTools" :key="tool.id" @click="open(tool.id);searchOpen=false">
            <span class="result-icon"><component :is="icons[store.categories.find(g=>g.id===tool.categoryKey)?.icon||'Files']||Files" :size="16"/></span>
            <span><b>{{ tool.name }}</b><small>{{ tool.category }}　·　{{ tool.description }}</small></span>
            <span class="result-enter">↵</span>
          </button>
          <div v-if="!store.filteredTools.length" class="no-results">{{ t('search.noResults') }}</div>
        </div>
        <footer>
          <span>{{ t('search.hintSelect') }}</span><span>{{ t('search.hintOpen') }}</span><span>{{ t('search.hintClose') }}</span>
          <span class="powered"><Command :size="13"/> {{ t('search.poweredBy') }}</span>
        </footer>
      </div>
    </div>
    <SettingsDialog :open="settingsOpen" @close="settingsOpen=false"/>
  </div>
</template>
