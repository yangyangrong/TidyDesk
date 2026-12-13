import { defineStore } from 'pinia';
import { computed, ref, watch } from 'vue';
import type { TaskRecord, ToolInfo } from '../types';
import { tx } from '../i18n';

/**
 * 工具目录只存「稳定字段」，名称/描述/分类名由 i18n 字典提供。
 * getter 里读 tx()，因此切换语言时模板与搜索会自动重算，无需额外刷新。
 */
interface ToolSeed {
  id: string;
  categoryKey: string;
  icon: string;
  status: 'ready' | 'coming';
  executor?: 'rust' | 'python';
  /** 搜索关键词：中英双语都保留，任何语言下都能搜到 */
  aliases: string[];
}

const seeds: ToolSeed[] = [
  { id: 'rename', categoryKey: 'file', icon: 'files', status: 'ready', aliases: ['改名', '序号', '前缀', 'rename', 'prefix', 'sequence'] },
  { id: 'organize', categoryKey: 'file', icon: 'folder', status: 'ready', executor: 'rust', aliases: ['整理文件', 'organize', 'sort'] },
  { id: 'duplicates', categoryKey: 'file', icon: 'copy', status: 'ready', executor: 'rust', aliases: ['查重', 'duplicate'] },
  { id: 'image-compress', categoryKey: 'image', icon: 'image', status: 'ready', executor: 'rust', aliases: ['压缩图片', 'compress'] },
  { id: 'image-convert', categoryKey: 'image', icon: 'images', status: 'ready', executor: 'rust', aliases: ['图片转换', 'convert'] },
  { id: 'image-watermark', categoryKey: 'image', icon: 'stamp', status: 'ready', executor: 'rust', aliases: ['加水印', '水印', '图片水印', 'watermark'] },
  { id: 'image-portrait-bg', categoryKey: 'image', icon: 'user', status: 'ready', executor: 'rust', aliases: ['证件照', '换背景', '证件照换底', 'portrait', 'id photo'] },
  { id: 'pdf-merge', categoryKey: 'pdf', icon: 'file', status: 'ready', executor: 'rust', aliases: ['合并PDF', 'merge'] },
  { id: 'pdf-split', categoryKey: 'pdf', icon: 'files', status: 'coming', aliases: ['拆分PDF', 'split'] },
  { id: 'excel-merge', categoryKey: 'table', icon: 'table', status: 'coming', aliases: ['表格合并', 'excel'] },
  { id: 'csv-clean', categoryKey: 'table', icon: 'table', status: 'coming', aliases: ['CSV清洗', 'csv'] },
  { id: 'text-dedupe', categoryKey: 'text', icon: 'text', status: 'coming', aliases: ['去重', 'dedupe'] },
  { id: 'text-replace', categoryKey: 'text', icon: 'text', status: 'coming', aliases: ['替换', 'replace'] }
];

export const toolsCatalog: ToolInfo[] = seeds.map(seed => ({
  id: seed.id,
  categoryKey: seed.categoryKey,
  icon: seed.icon,
  status: seed.status,
  executor: seed.executor,
  aliases: seed.aliases,
  get name() {
    return tx(`tools.${seed.id}.name`);
  },
  get description() {
    return tx(`tools.${seed.id}.description`);
  },
  get category() {
    return tx(`groups.${seed.categoryKey}`);
  }
}));

/** 侧栏分组：key 与 toolsCatalog[].categoryKey 对应，标题走 groups.* 字典 */
export const toolGroups = [
  { key: 'file', icon: 'Files' },
  { key: 'image', icon: 'Image' },
  { key: 'pdf', icon: 'FileText' },
  { key: 'table', icon: 'Table2' },
  { key: 'text', icon: 'Type' },
  { key: 'more', icon: 'Sparkles' }
];

export const useAppStore = defineStore('app', () => {
  const page = ref('home'),
    activeTool = ref('rename'),
    expanded = ref(''),
    query = ref(''),
    theme = ref(localStorage.getItem('tidydesk-theme') || 'system'),
    running = ref(false),
    progress = ref({ completed: 0, total: 0, current: '' }),
    tasks = ref<TaskRecord[]>(JSON.parse(localStorage.getItem('tidydesk-tasks') || '[]'));

  watch(tasks, v => localStorage.setItem('tidydesk-tasks', JSON.stringify(v)), { deep: true });

  function applyTheme(v: string) {
    const effective = v === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : v;
    document.documentElement.dataset.theme = effective;
  }
  applyTheme(theme.value);
  watch(theme, v => {
    localStorage.setItem('tidydesk-theme', v);
    applyTheme(v);
  });
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
    if (theme.value === 'system') applyTheme('system');
  });

  const filteredTools = computed(() =>
    toolsCatalog.filter(tool =>
      (tool.name + tool.category + tool.description + tool.aliases.join('')).toLowerCase().includes(query.value.toLowerCase())
    )
  );

  function openTool(id: string) {
    const tool = toolsCatalog.find(x => x.id === id);
    if (!tool) return;
    activeTool.value = id;
    expanded.value = tool.categoryKey;
    page.value = tool.status === 'ready' ? 'tool' : 'coming';
    query.value = '';
  }
  function navigate(p: string) {
    page.value = p;
    query.value = '';
  }

  return { page, activeTool, expanded, query, theme, running, progress, tasks, filteredTools, openTool, navigate };
});
