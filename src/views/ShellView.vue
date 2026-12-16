<script setup lang="ts">
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {useRoute, useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {useAppStore} from '../stores/app';
import {
  ChevronDown,
  ChevronRight,
  CircleHelp,
  Clock3,
  Code2,
  Command,
  Files,
  FileText,
  Home,
  Image,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  PenLine,
  Puzzle,
  Search,
  Settings,
  Sparkles,
  Star,
  Sun,
  Table2,
  Type,
  WandSparkles,
  Workflow,
  Wrench,
  X
} from 'lucide-vue-next';
import SettingsDialog from '../components/SettingsDialog.vue';

const store = useAppStore(), router = useRouter(), route = useRoute();
const {t} = useI18n();
const searchOpen = ref(false), collapsed = ref(false), settingsOpen = ref(false);
const iconMap: Record<string, any> = {
  Home,
  Files,
  Image,
  FileText,
  Table2,
  Type,
  Code2,
  LayoutGrid,
  Star,
  Clock3,
  Workflow,
  Wrench,
  Puzzle,
  PenLine,
  Sparkles
};

/** 工具工作台既有具名路由（tool-image-compress 等），也有兜底的 tool/:id，统一从路径取 id */
const activeId = computed(() => {
  if (route.path.startsWith('/tool/') || route.path.startsWith('/coming/')) return route.path.split('/')[2] || '';
  return String(route.params.id || '');
});
/** 全局专注模式：由主布局统一管理，仅当前工具声明支持时可用 */
const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);
const focusShortcut = computed(() => (isMac ? '⌘⇧F' : 'Ctrl+Shift+F'));
const focusToolId = computed(() => {
  // Markdown 编辑器是独立工作区路由，不在工具注册表内
  if (route.name === 'markdown') return 'markdown';
  if (route.path.startsWith('/tool/')) {
    const tool = store.tools.find(x => x.id === activeId.value);
    return tool && tool.status === 'ready' && tool.supportsFocusMode ? tool.id : '';
  }
  return '';
});
const focusSupported = computed(() => !!focusToolId.value);
const focusActive = computed(() => store.focusMode && focusSupported.value);

function toggleFocusMode() {
  if (!focusSupported.value) return;
  searchOpen.value = false;
  store.toggleFocusMode();
}

function exitFocusMode() {
  store.exitFocusMode();
}
/** 工具工作台页没有分类参数，回查工具自身分类，让侧栏二级保持高亮 */
const activeCategory = computed(() => {
  if (route.name === 'tool-category') return String(route.params.category || '');
  if (route.path.startsWith('/tool/') || route.path.startsWith('/coming/')) {
    return store.tools.find(x => x.id === activeId.value)?.categoryKey || '';
  }
  return '';
});

/** PRD 4.2：工具中心二级分类 = 全部工具 + 注册中心分类 + 我的收藏 */
const toolChildren = computed(() => [
  {key: 'all', label: t('nav.allTools'), path: '/tools'},
  ...store.categories.map(g => ({key: g.id, label: t(g.nameKey), path: `/tools/${g.id}`})),
  {key: 'favorites', label: t('nav.favorites'), path: '/tools/favorites'}
]);

/** PRD 4.1 一级导航 + 4.3/4.4/4.5/4.6 二级项 */
const navTree = computed(() => [
  {key: 'tools', label: t('nav.toolbox'), path: '/tools', icon: 'LayoutGrid', children: toolChildren.value},
  /* Markdown 编辑器是工作区型单页：没有二级项，点一下直接进 */
  {key: 'markdown', label: t('nav.markdown'), path: '/markdown', icon: 'PenLine', children: []},
  {
    key: 'workflows', label: t('nav.workflows'), path: '/workflows', icon: 'Workflow',
    children: [
      {key: 'all', label: t('sections.workflows.all.title'), path: '/workflows/all'},
      {key: 'mine', label: t('sections.workflows.mine.title'), path: '/workflows/mine'},
      {key: 'create', label: t('sections.workflows.create.title'), path: '/workflows/create'},
      {key: 'runs', label: t('sections.workflows.runs.title'), path: '/workflows/runs'}
    ]
  },
  {
    key: 'my-tools', label: t('nav.myTools'), path: '/my-tools', icon: 'Wrench',
    children: [
      {key: 'custom', label: t('sections.myTools.custom.title'), path: '/my-tools/custom'},
      {key: 'python', label: t('sections.myTools.python.title'), path: '/my-tools/python'},
      {key: 'imported', label: t('sections.myTools.imported.title'), path: '/my-tools/imported'},
      {key: 'create', label: t('sections.myTools.create.title'), path: '/my-tools/create'}
    ]
  },
  {
    key: 'extensions', label: t('nav.extensions'), path: '/extensions', icon: 'Puzzle',
    children: [
      {key: 'official', label: t('sections.extensions.official.title'), path: '/extensions/official'},
      {key: 'installed', label: t('sections.extensions.installed.title'), path: '/extensions/installed'},
      {key: 'manage', label: t('sections.extensions.manage.title'), path: '/extensions/manage'}
    ]
  },
  {
    key: 'tasks', label: t('nav.tasks'), path: '/tasks', icon: 'Clock3',
    children: [
      {key: 'running', label: t('tasks.sections.running.title'), path: '/tasks/running'},
      {key: 'history', label: t('tasks.sections.history.title'), path: '/tasks/history'},
      {key: 'failed', label: t('tasks.sections.failed.title'), path: '/tasks/failed'},
      {key: 'detail', label: t('tasks.sections.detail.title'), path: '/tasks/detail'}
    ]
  }
]);

/** 当前路由所属的一级分组，让一级菜单在二级页也保持选中态 */
const activeGroupKey = computed(() => {
  const path = route.path;
  if (path === '/') return '';
  if (path.startsWith('/tool/') || path.startsWith('/coming/')) return 'tools';
  return navTree.value.find(g => path === g.path || path.startsWith(`${g.path}/`))?.key || '';
});

const runningCount = computed(() => store.tasks.filter(x => x.status === 'running' || x.status === 'pending').length);
const crumbLabel = computed(() => {
  if (route.path === '/') return t('topbar.home');
  for (const g of navTree.value) {
    if (route.path === g.path) return g.label;
    const hit = g.children.find(c => c.path === route.path);
    if (hit) return hit.label;
  }
  if (route.path.startsWith('/tool/') || route.path.startsWith('/coming/')) {
    return store.tools.find(x => x.id === activeId.value)?.name || t('topbar.tool');
  }
  if (route.name === 'task-detail') return t('tasks.sections.detail.title');
  if (route.name === 'about') return t('topbar.about');
  return t('topbar.tool');
});

function childActive(groupKey: string, child: { key: string; path: string }) {
  if (route.path === child.path) return true;
  return groupKey === 'tools' && !!activeCategory.value && child.key === activeCategory.value;
}

function go(path: string) {
  if (route.path !== path) router.push(path);
}

/** 整行都可点击：收起态点一次 = 先展开侧栏并进入该模块默认页；展开态已展开再点 = 收起 */
function enterGroup(g: { key: string; path: string; children?: unknown[] }) {
  // 没有二级项的一级入口：只负责跳转，不出现空子菜单
  if (g.children && g.children.length === 0) {
    if (collapsed.value) collapsed.value = false;
    store.expanded = g.key;
    go(g.path);
    return;
  }
  if (collapsed.value) {
    collapsed.value = false;
    store.expanded = g.key;
    go(g.path);
    return
  }
  if (store.expanded === g.key) {
    store.expanded = '';
    return
  }
  store.expanded = g.key;
  go(g.path);
}

function doSearch() {
  searchOpen.value = true;
  setTimeout(() => document.querySelector<HTMLInputElement>('#global-search')?.focus(), 0)
}

function openSettings() {
  settingsOpen.value = true
}

function openTool(id: string) {
  store.openTool(id);
  router.push(store.page === 'tool' ? `/tool/${id}` : `/coming/${id}`);
  searchOpen.value = false
}

function onKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (mod && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    doSearch()
  }
  if (mod && e.key === ',') {
    e.preventDefault();
    openSettings()
  }
  if (e.key === 'Escape') {
    searchOpen.value = false;
    settingsOpen.value = false
  }
}

/** 全局专注快捷键：capture 阶段先于工具自身快捷键（如 Markdown 的 ⌘F 查找）处理 */
function onGlobalShortcut(e: KeyboardEvent) {
  if (e.isComposing || e.repeat) return;
  const mod = e.metaKey || e.ctrlKey;
  if (!mod || !e.shiftKey || e.altKey) return;
  if (e.key.toLowerCase() !== 'f') return;
  if (!focusSupported.value) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  toggleFocusMode();
}

let unlisten: (() => void)[] = [];
onMounted(async () => {
  window.addEventListener('keydown', onKey);
  window.addEventListener('keydown', onGlobalShortcut, true);
  await Promise.all([store.loadRegistry(), store.refreshTasks()]);
  // 注册表异步加载完后重新同步一次，保证工具 id -> 分类 -> 侧栏高亮可用
  syncFromRoute(route.path);
  // macOS 菜单栏「TidyDesk → 设置…」走原生菜单事件
  if ('__TAURI_INTERNALS__' in window) {
    try {
      const {listen} = await import('@tauri-apps/api/event');
      unlisten.push(await listen('open-settings', () => openSettings()));
      // 原生菜单「主题 / 帮助」等全局动作
      unlisten.push(await listen<string>('menu-action', event => {
        const action = event.payload;
        if (action === 'theme:light') store.theme = 'light';
        else if (action === 'theme:dark') store.theme = 'dark';
        else if (action === 'theme:system') store.theme = 'system';
        else if (action === 'help:prefs') openSettings();
        else if ((action === 'edit:undo' || action === 'edit:redo') && route.name !== 'markdown') {
          // 原生菜单接管了 ⌘Z / ⇧⌘Z：Markdown 之外的输入框走浏览器默认撤销
          try {
            document.execCommand(action === 'edit:undo' ? 'undo' : 'redo');
          } catch { /* 忽略 */ }
        }
      }));
      unlisten.push(await listen<any>('task-progress', event => {
        store.running = true;
        store.progress = {
          completed: event.payload.completed,
          total: event.payload.total,
          current: event.payload.current
        };
      }));
      unlisten.push(await listen('task-result', () => {
        store.running = false;
        void store.refreshTasks();
      }));
    } catch {
    }
  }
});
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey);
  window.removeEventListener('keydown', onGlobalShortcut, true);
  unlisten.forEach(stop => stop())
});

/** 路由变化时同步：展开所属一级分组 + 维护旧 page 状态（部分页面仍依赖它） */
function syncFromRoute(path: string) {
  // 任何路由切换（切工具/回工具中心/离开当前工具）都退出专注模式
  store.exitFocusMode();
  if (path.startsWith('/tool/') || path.startsWith('/coming/')) {
    // 注册表可能尚未加载完，先确保「工具中心」展开，工具状态等 openTool 再补
    store.expanded = 'tools';
    store.openTool(activeId.value);
  }
  else if (route.name === 'home') store.page = 'home';
  else if (route.name === 'tools' || route.name === 'tool-category' || route.name === 'tool-favorites') store.page = 'tools';
  else if (route.name === 'tasks' || route.name === 'task-detail') store.page = 'tasks';
  else if (route.name === 'about') store.page = 'about';
  else if (route.name === 'coming') store.page = 'coming';

  const group = navTree.value.find(g => path === g.path || path.startsWith(`${g.path}/`));
  if (group) store.expanded = group.key;
}
watch(() => route.path, syncFromRoute, {immediate: true});
watch(focusSupported, ok => {
  if (!ok) store.exitFocusMode();
});

function changeTheme() {
  store.theme = store.theme === 'dark' ? 'light' : 'dark';
  document.documentElement.dataset.theme = store.theme === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : store.theme;
}
</script>

<template>
  <div class="window" :class="{collapsed, 'focus-mode': focusActive}">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark">
          <WandSparkles :size="20"/>
        </div>
        <div><b>{{ t('app.name') }}</b><small>{{ t('app.tagline') }}</small></div>
        <button class="collapse" :title="collapsed ? t('nav.expand') : t('nav.collapse')"
                :aria-label="collapsed ? t('nav.expand') : t('nav.collapse')" @click="collapsed=!collapsed">
          <PanelLeftOpen v-if="collapsed" :size="16"/>
          <PanelLeftClose v-else :size="16"/>
        </button>
      </div>
      <button class="search-trigger" @click="doSearch">
        <Search :size="16"/>
        <span>{{ t('nav.searchTools') }}</span><kbd>⌘ K</kbd></button>
      <div class="nav-scroll">
        <button class="nav-item" :class="{active:route.path==='/'}" :title="collapsed ? t('nav.home') : undefined"
                @click="go('/')">
          <Home :size="17"/>
          {{ t('nav.home') }}
        </button>
        <section v-for="g in navTree" :key="g.key" class="nav-group">
          <button class="nav-item group" :class="{expanded:store.expanded===g.key, active:activeGroupKey===g.key}"
                  :title="collapsed ? g.label : undefined" @click="enterGroup(g)">
            <component :is="iconMap[g.icon]||Sparkles" :size="17"/>
            <span class="nav-label">{{ g.label }}</span>
            <span v-if="g.key==='tasks' && runningCount" class="nav-count">{{ runningCount }}</span>
            <span v-if="g.children.length" class="arrow"><component :is="store.expanded===g.key?ChevronDown:ChevronRight" :size="15"/></span>
          </button>
          <div v-if="g.children.length && store.expanded===g.key" class="subnav">
            <button v-for="c in g.children" :key="c.key" class="sub-item" :class="{selected:childActive(g.key,c)}"
                    @click="go(c.path)">
              <span class="sub-dot"></span>{{ c.label }}
            </button>
          </div>
        </section>
      </div>
      <div class="sidebar-bottom">
        <div class="user-row">
          <div class="avatar">T</div>
          <div><b>{{ t('sidebar.workspace') }}</b><small>{{ t('sidebar.edition') }}</small></div>
          <button class="more" :title="t('nav.settings')" :aria-label="t('nav.settings')" @click="openSettings">
            <Settings :size="16"/>
          </button>
        </div>
      </div>
    </aside>
    <main class="main">
      <header class="topbar" data-tauri-drag-region>
        <div class="breadcrumbs">
          <span>{{ t('topbar.root') }}</span>
          <ChevronRight :size="14"/>
          <b>{{ crumbLabel }}</b>
        </div>
        <div class="top-actions">
          <span class="local-pill"><span></span>{{ t('topbar.localMode') }}</span>
          <button v-if="focusSupported" class="icon-btn focus-btn" :class="{active: focusActive}"
                  :title="t('focus.enterTooltip', {shortcut: focusShortcut})" :aria-label="t('focus.enter')"
                  @click="toggleFocusMode">
            <Maximize2 :size="17"/>
          </button>
          <button class="icon-btn" :title="t('topbar.help')">
            <CircleHelp :size="17"/>
          </button>
          <button class="icon-btn" :title="t('topbar.switchTheme')" @click="changeTheme">
            <Sun v-if="store.theme==='dark'" :size="17"/>
            <Moon v-else :size="17"/>
          </button>
        </div>
      </header>
      <RouterView/>
    </main>
    <Transition name="focus-fade">
      <button v-if="focusActive" type="button" class="focus-exit"
              :title="t('focus.exitTooltip', {shortcut: focusShortcut})" :aria-label="t('focus.exit')"
              @click="exitFocusMode">
        <Minimize2 :size="15"/>
        <span>{{ t('focus.exit') }}</span>
        <kbd>{{ focusShortcut }}</kbd>
      </button>
    </Transition>
    <div v-if="searchOpen" class="search-shade" @click.self="searchOpen=false">
      <div class="search-modal">
        <div class="modal-search">
          <Search :size="19"/>
          <input id="global-search" v-model="store.query" :placeholder="t('search.placeholder')"
                 @keydown.enter="store.filteredTools[0]&&openTool(store.filteredTools[0].id)">
          <kbd>ESC</kbd>
          <button @click="searchOpen=false">
            <X :size="16"/>
          </button>
        </div>
        <div class="search-results">
          <button v-for="tool in store.filteredTools" :key="tool.id" @click="openTool(tool.id)">
            <span class="result-icon"><component
                :is="iconMap[store.categories.find(g=>g.id===tool.categoryKey)?.icon||'Files']||Files"
                :size="16"/></span>
            <span><b>{{ tool.name }}</b><small>{{ tool.category }}　·　{{ tool.description }}</small></span>
            <span class="result-enter">↵</span>
          </button>
          <div v-if="!store.filteredTools.length" class="no-results">{{ t('search.noResults') }}</div>
        </div>
        <footer>
          <span>{{ t('search.hintSelect') }}</span><span>{{ t('search.hintOpen') }}</span><span>{{
            t('search.hintClose')
          }}</span>
          <span class="powered"><Command :size="13"/> {{ t('search.poweredBy') }}</span>
        </footer>
      </div>
    </div>
    <SettingsDialog :open="settingsOpen" @close="settingsOpen=false"/>
  </div>
</template>
