/**
 * 【已废弃】旧的 Markdown 文档主题（`tidydesk-md-theme`）。
 * Typora 式工作台改用 mdThemes.ts（`tidydesk-md-prefs`）：主题、字体、字号、
 * 行宽统一由 editorCssVars() 提供，Mermaid 明暗与导出 HTML 也都读那一套。
 * 本文件暂留作旧偏好数据的参考，不再被运行时引用，勿在新代码里 import。
 *
 * - `app` 表示跟随全局主题；其余为内置排版主题，切换后只影响 Markdown 工作区。
 * - 主题以局部 CSS 变量实现，预览、源码编辑、所见即所得和导出 HTML 共用同一份定义。
 * - Mermaid 需要从这里读取「当前文档是否偏暗」，否则切到夜间文档主题时图表仍是亮色。
 */

export type MdThemeId = 'app' | 'clean' | 'paper' | 'sepia' | 'night' | 'nord';

interface ThemeDef {
    id: MdThemeId;
    label: string;
    hint: string;
    dark: boolean;
    colors: Record<string, string>;
}

const THEMES: ThemeDef[] = [
    {
        id: 'app', label: '跟随应用', hint: '与全局亮/暗主题一致', dark: false,
        colors: {},
    },
    {
        id: 'clean', label: '清爽', hint: '白底 · 蓝色强调', dark: false,
        colors: {
            '--canvas': '#ffffff', '--surface': '#ffffff', '--ink': '#24292f',
            '--muted': '#6e7781', '--line': '#d8dee4', '--brand': '#0969da',
            '--soft': '#f6f8fa', '--warm': '#ffd970',
        },
    },
    {
        id: 'paper', label: '纸张', hint: '暖白 · 纸张质感', dark: false,
        colors: {
            '--canvas': '#faf7ef', '--surface': '#fffdf7', '--ink': '#302f2a',
            '--muted': '#8b8577', '--line': '#e7dfd0', '--brand': '#b0562f',
            '--soft': '#f4eddd', '--warm': '#e9c27a',
        },
    },
    {
        id: 'sepia', label: '旧书', hint: '米黄 · 印刷书页', dark: false,
        colors: {
            '--canvas': '#f2ead8', '--surface': '#f7f0e1', '--ink': '#463b2c',
            '--muted': '#8f8068', '--line': '#dfd2b8', '--brand': '#9a642f',
            '--soft': '#e9dcc2', '--warm': '#d9b46a',
        },
    },
    {
        id: 'night', label: '夜间', hint: '深灰 · 柔和高亮', dark: true,
        colors: {
            '--canvas': '#191b1f', '--surface': '#202329', '--ink': '#dfe2e8',
            '--muted': '#8b93a1', '--line': '#343943', '--brand': '#82aaff',
            '--soft': '#272c36', '--warm': '#6b5a2f',
        },
    },
    {
        id: 'nord', label: '极光', hint: '蓝灰 · 冷色强调', dark: true,
        colors: {
            '--canvas': '#242a35', '--surface': '#2b3240', '--ink': '#d8dee9',
            '--muted': '#9299a9', '--line': '#404a5c', '--brand': '#88c0d0',
            '--soft': '#333c4c', '--warm': '#5d5540',
        },
    },
];

const STORAGE_KEY = 'tidydesk-md-theme';
const VALID = new Set<string>(THEMES.map(t => t.id));
let styleInjected = false;

export const mdThemes = THEMES.map(({id, label, hint, colors}) => ({
    id, label, hint,
    swatch: [colors['--canvas'] || '#ffffff', colors['--ink'] || '#23304a', colors['--brand'] || '#3478f6'],
}));

export function currentMdThemeId(): MdThemeId {
    try {
        const id = localStorage.getItem(STORAGE_KEY) || 'app';
        return VALID.has(id) ? id as MdThemeId : 'app';
    } catch {
        return 'app';
    }
}

export function saveMdThemeId(id: MdThemeId) {
    try { localStorage.setItem(STORAGE_KEY, id); } catch { /* 隐私模式下忽略 */ }
    applyMdTheme(id);
}

/** 主题为 app 时跟随全局主题；其它主题自带明暗倾向。 */
export function isMdThemeDark(id: MdThemeId = currentMdThemeId()): boolean {
    if (id === 'app') return document.documentElement.dataset.theme === 'dark';
    return THEMES.find(t => t.id === id)?.dark ?? false;
}

/** 把当前主题写到 html 上：CSS 用 data-md-theme，Mermaid 用 data-md-dark。 */
export function applyMdTheme(id: MdThemeId = currentMdThemeId()) {
    injectThemeStyle();
    const root = document.documentElement;
    root.dataset.mdTheme = id;
    root.dataset.mdDark = isMdThemeDark(id) ? '1' : '0';
}

/**
 * 全局亮/暗变化后同步派生属性。只在值真的不同时才写，
 * 否则 MutationObserver 会被自己触发的属性变更反复唤醒。
 */
export function syncMdThemeAttrs() {
    const root = document.documentElement;
    const id = currentMdThemeId();
    const dark = isMdThemeDark(id) ? '1' : '0';
    if (root.dataset.mdTheme !== id) root.dataset.mdTheme = id;
    if (root.dataset.mdDark !== dark) root.dataset.mdDark = dark;
}

/** 导出时把主题变量写进 body，让独立 HTML 不依赖应用外壳。 */
export function themeVarsFor(id: MdThemeId = currentMdThemeId()): Record<string, string> {
    if (id === 'app') {
        const dark = document.documentElement.dataset.theme === 'dark';
        return {
            '--canvas': dark ? '#182336' : '#f4f7ff',
            '--surface': dark ? '#222d40' : '#ffffff',
            '--ink': dark ? '#e7edf8' : '#23304a',
            '--muted': dark ? '#a2afc4' : '#8792a6',
            '--line': dark ? '#354158' : '#e9eef7',
            '--brand': '#3478f6',
            '--soft': dark ? '#263b5e' : '#eaf2ff',
            '--warm': '#ffb96b',
        };
    }
    return {...(THEMES.find(t => t.id === id)?.colors || {})};
}

/** 生成主题 CSS；应用内注入一份，导出 HTML 里再内联同一份，保证所见即所得。 */
export function mdThemeCss(): string {
    const blocks: string[] = [];
    for (const theme of THEMES) {
        if (!Object.keys(theme.colors).length) continue;
        const vars = Object.entries(theme.colors).map(([k, v]) => `${k}:${v}`).join(';');
        const sel = `html[data-md-theme="${theme.id}"] .md-body,html[data-md-theme="${theme.id}"] .md-print-root,body[data-md-theme="${theme.id}"]`;
        blocks.push(`${sel}{${vars};background:var(--canvas)}`);
    }
    return blocks.join('\n');
}

function injectThemeStyle() {
    if (styleInjected || typeof document === 'undefined') return;
    styleInjected = true;
    const style = document.createElement('style');
    style.id = 'tidydesk-md-theme';
    style.textContent = mdThemeCss();
    document.head.appendChild(style);
}

/** 模块加载即注入，避免首次打开 Markdown 页时主题闪一下。 */
injectThemeStyle();
