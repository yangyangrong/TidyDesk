import {defineStore} from 'pinia';
import {computed, ref, watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import type {Task, ToolInfo} from '../types';
import {tx} from '../i18n';

interface RegistryTool {
    id: string;
    nameKey: string;
    descriptionKey: string;
    categoryKey: string;
    executor: string;
    enabled: boolean;
    supportsFocusMode?: boolean;
    aliases: string[]
}

interface RegistryCategory {
    id: string;
    nameKey: string;
    icon: string;
    order: number
}

const iconByTool: Record<string, string> = {
    rename: 'files',
    organize: 'folder',
    duplicates: 'copy',
    'image-compress': 'image',
    'image-convert': 'images',
    'image-watermark': 'stamp',
    'image-watermark-remove': 'eraser',
    'image-portrait-bg': 'user',
    'pdf-merge': 'file',
    'pdf-split': 'files',
    'excel-merge': 'table',
    'csv-clean': 'table',
    'text-dedupe': 'text',
    'text-replace': 'text',
    'api-studio': 'code'
};

export const useAppStore = defineStore('app', () => {
    const page = ref('home'),
        activeTool = ref('rename'),
        expanded = ref(''),
        query = ref(''),
        focusMode = ref(false),
        theme = ref(localStorage.getItem('tidydesk-theme') || 'system'),
        running = ref(false),
        progress = ref({completed: 0, total: 0, current: ''}),
        tasks = ref<Task[]>([]),
        tools = ref<ToolInfo[]>([]),
        categories = ref<RegistryCategory[]>([]);

    async function loadRegistry() {
        if (!('__TAURI_INTERNALS__' in window)) return;
        try {
            const snapshot = await invoke<{
                tools: RegistryTool[];
                categories: RegistryCategory[]
            }>('get_tool_registry');
            categories.value = snapshot.categories;
            tools.value = snapshot.tools.map(item => ({
                id: item.id,
                categoryKey: item.categoryKey,
                icon: iconByTool[item.id] || 'files',
                status: item.enabled ? 'ready' : 'coming',
                executor: item.executor as 'rust' | 'python',
                aliases: item.aliases,
                supportsFocusMode: Boolean(item.supportsFocusMode),
                name: tx(item.nameKey),
                description: tx(item.descriptionKey),
                category: tx(`groups.${item.categoryKey}`)
            }));
        } catch (error) {
            console.error('无法读取工具注册表', error);
        }
    }

    async function refreshTasks() {
        if (!('__TAURI_INTERNALS__' in window)) return;
        try {
            tasks.value = await invoke<Task[]>('list_tasks', {limit: 100});
        } catch (error) {
            console.error('无法读取任务记录', error);
        }
    }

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
        tools.value.filter(tool =>
            (tool.name + tool.category + tool.description + tool.aliases.join('')).toLowerCase().includes(query.value.toLowerCase())
        )
    );

    function enterFocusMode() {
        focusMode.value = true;
    }

    function exitFocusMode() {
        focusMode.value = false;
    }

    function toggleFocusMode() {
        focusMode.value = !focusMode.value;
    }

    function openTool(id: string) {
        const tool = tools.value.find(x => x.id === id);
        if (!tool) return;
        // 切换工具时退出专注模式，避免新工具沿用上一个工具的沉浸布局
        focusMode.value = false;
        activeTool.value = id;
        // 侧栏一级分组 key 是 'tools'，工具工作台打开时保持「工具中心」展开
        expanded.value = 'tools';
        page.value = tool.status === 'ready' ? 'tool' : 'coming';
        query.value = '';
    }

    function navigate(p: string) {
        focusMode.value = false;
        page.value = p;
        query.value = '';
    }

    void loadRegistry();
    void refreshTasks();
    return {
        page,
        activeTool,
        expanded,
        query,
        focusMode,
        theme,
        running,
        progress,
        tasks,
        tools,
        categories,
        filteredTools,
        enterFocusMode,
        exitFocusMode,
        toggleFocusMode,
        openTool,
        navigate,
        refreshTasks,
        loadRegistry
    };
});
