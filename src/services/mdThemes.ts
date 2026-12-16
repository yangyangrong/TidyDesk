/**
 * Markdown 编辑器的外观偏好与主题模板（Typora 式配置面板的数据层）。
 *
 * - 所有偏好存在 localStorage（`tidydesk-md-prefs`），与全局明暗主题互不覆盖：
 *   编辑器主题是独立的一套配色，只有「跟随应用」才看 <html data-theme>。
 * - 主题统一用一组 CSS 变量表达（canvas/surface/ink/muted/line/brand + 代码块与语法高亮色），
 *   以 inline style 挂到编辑器根节点 `.md-app` 上，子组件只认变量。
 * - 社区主题机制：支持导入 JSON（`{name, dark?, css?, light?/dark?: {vars}}` 或扁平的 `vars`），
 *   自定义主题存在 prefs.customThemes，随偏好一起持久化；`css` 会原样注入为一段额外样式。
 */
import {reactive, ref, watch} from 'vue';

export interface MdThemeVars {
    canvas: string;
    surface: string;
    ink: string;
    muted: string;
    line: string;
    brand: string;
    warm?: string;
    soft?: string;
    fenceBg?: string;
    fenceBar?: string;
    fenceLine?: string;
    fenceInk?: string;
    kw?: string;
    str?: string;
    num?: string;
}

export interface MdThemeDef {
    id: string;
    name: string;
    /** 跟随应用明暗：light / dark 两套按当前 data-theme 选择 */
    auto?: boolean;
    light: MdThemeVars;
    dark?: MdThemeVars;
    /** 社区主题可额外带一段 CSS（原样注入） */
    css?: string;
    custom?: boolean;
}

export type MdFontKey = 'sans' | 'serif' | 'source' | 'mono' | 'custom';
export type MdCodeStyle = 'auto' | 'light' | 'dark';

export interface MdExtOptions {
    mermaid: boolean;
    math: boolean;
    footnotes: boolean;
    highlight: boolean;
}

export interface MdPrefs {
    themeId: string;
    fontKey: MdFontKey;
    fontCustom: string;
    fontSize: number;
    lineHeight: number;
    width: number;
    paddingX: number;
    codeStyle: MdCodeStyle;
    /** 自动保存间隔（秒）；0 = 关闭自动保存 */
    autoSaveSec: number;
    ext: MdExtOptions;
    customThemes: MdThemeDef[];
    /** 源码模式下是否给 textarea 开启拼写检查（默认关，贴近 Typora 写作模式可开） */
    spellcheck?: boolean;
    /** 正文缩放（只缩放文档排版，不影响周边控件），默认 1 */
    zoom: number;
}

/* ============================ 内置主题 ============================ */

const TIDY_LIGHT: MdThemeVars = {
    canvas: '#f4f7ff', surface: '#ffffff', ink: '#23304a', muted: '#8792a6', line: '#e9eef7', brand: '#3478f6', warm: '#ffb96b',
    fenceBg: '#f3f6fd', fenceBar: '#eaeffb', fenceLine: '#dde5f3', fenceInk: '#23304a', kw: '#7a5af8', str: '#199a63', num: '#c2691a',
};

const TIDY_DARK: MdThemeVars = {
    canvas: '#182336', surface: '#222d40', ink: '#e7edf8', muted: '#a2afc4', line: '#354158', brand: '#6ea8ff', warm: '#ffb96b',
    fenceBg: '#141c2b', fenceBar: '#1a2435', fenceLine: '#2b3850', fenceInk: '#dbe4f3', kw: '#a58bff', str: '#5fd3a0', num: '#f0a76a',
};

const GITHUB_LIGHT: MdThemeVars = {
    canvas: '#ffffff', surface: '#f6f8fa', ink: '#1f2328', muted: '#656d76', line: '#d8dee4', brand: '#0969da', warm: '#fff8c5',
    fenceBg: '#f6f8fa', fenceBar: '#eaeef2', fenceLine: '#d0d7de', fenceInk: '#1f2328', kw: '#cf222e', str: '#0a3069', num: '#0550ae',
};

const WHITEY_LIGHT: MdThemeVars = {
    canvas: '#ffffff', surface: '#fafafa', ink: '#333333', muted: '#999999', line: '#e8e8e8', brand: '#d97706', warm: '#fff1c2',
    fenceBg: '#f7f7f7', fenceBar: '#efefef', fenceLine: '#e0e0e0', fenceInk: '#333333', kw: '#a626a4', str: '#50a14f', num: '#986801',
};

const SEPIA_LIGHT: MdThemeVars = {
    canvas: '#f6efe0', surface: '#fbf5e9', ink: '#4b3f2f', muted: '#9a8a72', line: '#e3d8c2', brand: '#b4692c', warm: '#f3dfae',
    fenceBg: '#efe6d2', fenceBar: '#e9dec8', fenceLine: '#d6c7ab', fenceInk: '#4b3f2f', kw: '#9a4c95', str: '#5b7f3a', num: '#a8632a',
};

const NIGHT_DARK: MdThemeVars = {
    canvas: '#1b1f27', surface: '#232833', ink: '#d7dde8', muted: '#8f9bb0', line: '#343c4d', brand: '#6ea8fe', warm: '#e0a45f',
    fenceBg: '#151920', fenceBar: '#1b202a', fenceLine: '#2c3444', fenceInk: '#d7dde8', kw: '#c792ea', str: '#7ee787', num: '#f6b26b',
};

const DRACULA_DARK: MdThemeVars = {
    canvas: '#282a36', surface: '#303342', ink: '#f8f8f2', muted: '#9aa0b5', line: '#44475a', brand: '#bd93f9', warm: '#ffb86c',
    fenceBg: '#21222c', fenceBar: '#191a21', fenceLine: '#44475a', fenceInk: '#f8f8f2', kw: '#ff79c6', str: '#50fa7b', num: '#bd93f9',
};

export const BUILTIN_THEMES: MdThemeDef[] = [
    {id: 'auto', name: '跟随应用', auto: true, light: TIDY_LIGHT, dark: TIDY_DARK},
    {id: 'tidydesk', name: '清爽蓝', light: TIDY_LIGHT, dark: TIDY_LIGHT},
    {id: 'github', name: 'GitHub', light: GITHUB_LIGHT, dark: GITHUB_LIGHT},
    {id: 'whitey', name: 'Whitey 极简', light: WHITEY_LIGHT, dark: WHITEY_LIGHT},
    {id: 'sepia', name: '护眼米黄', light: SEPIA_LIGHT, dark: SEPIA_LIGHT},
    {id: 'night', name: 'Night 深色', light: NIGHT_DARK, dark: NIGHT_DARK},
    {id: 'dracula', name: 'Dracula', light: DRACULA_DARK, dark: DRACULA_DARK},
];

/* ============================ 偏好存储 ============================ */

const STORAGE_KEY = 'tidydesk-md-prefs';

function defaults(): MdPrefs {
    return {
        themeId: 'auto',
        fontKey: 'sans',
        fontCustom: '',
        fontSize: 15,
        lineHeight: 1.85,
        width: 800,
        paddingX: 40,
        codeStyle: 'auto',
        autoSaveSec: 1.5,
        ext: {mermaid: true, math: true, footnotes: true, highlight: true},
        customThemes: [],
        spellcheck: false,
        zoom: 1,
    };
}

function clamp(value: unknown, min: number, max: number, fallback: number): number {
    const n = typeof value === 'number' ? value : Number(value);
    if (!Number.isFinite(n)) return fallback;
    return Math.min(max, Math.max(min, n));
}

function sanitizeVars(raw: unknown): MdThemeVars | null {
    if (!raw || typeof raw !== 'object') return null;
    const src = raw as Record<string, unknown>;
    const str = (key: string) => (typeof src[key] === 'string' && String(src[key]).trim() ? String(src[key]).trim() : undefined);
    const canvas = str('canvas') || '#ffffff';
    const surface = str('surface') || canvas;
    const ink = str('ink') || '#23304a';
    const vars: MdThemeVars = {
        canvas,
        surface,
        ink,
        muted: str('muted') || '#8792a6',
        line: str('line') || '#e5e9f2',
        brand: str('brand') || '#3478f6',
        warm: str('warm') || '#ffb96b',
        soft: str('soft'),
        fenceBg: str('fenceBg') || str('fence'),
        fenceBar: str('fenceBar'),
        fenceLine: str('fenceLine'),
        fenceInk: str('fenceInk') || str('fenceText'),
        kw: str('kw'),
        str: str('str'),
        num: str('num'),
    };
    return vars;
}

function sanitizeCustomTheme(raw: unknown, index: number): MdThemeDef | null {
    if (!raw || typeof raw !== 'object') return null;
    const src = raw as Record<string, unknown>;
    const name = typeof src.name === 'string' && src.name.trim() ? src.name.trim().slice(0, 40) : `自定义主题 ${index + 1}`;
    const flat = sanitizeVars(src.vars ?? src);
    const lightRaw = src.light ?? src.vars ?? src;
    const darkRaw = src.dark;
    const light = sanitizeVars(lightRaw) || flat;
    const dark = (darkRaw ? sanitizeVars(darkRaw) : null) || undefined;
    if (!light) return null;
    const id = typeof src.id === 'string' && src.id.trim() ? `custom-${src.id.trim().replace(/[^\w-]/g, '').slice(0, 24)}` : `custom-${Date.now()}-${index}`;
    const css = typeof src.css === 'string' ? src.css.slice(0, 20000) : undefined;
    return {id, name, light, dark, css, custom: true};
}

/** 导入社区主题：接受对象或 JSON 字符串；返回可保存的主题定义，失败抛错。 */
export function parseCommunityTheme(input: unknown): MdThemeDef {
    let raw = input;
    if (typeof input === 'string') {
        try {
            raw = JSON.parse(input);
        } catch {
            throw new Error('主题文件不是合法 JSON');
        }
    }
    const theme = sanitizeCustomTheme(raw, 0);
    if (!theme) throw new Error('主题文件缺少颜色配置');
    return theme;
}

function loadPrefs(): MdPrefs {
    const base = defaults();
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (!raw) return base;
        const saved = JSON.parse(raw) as Partial<MdPrefs>;
        const customThemes = Array.isArray(saved.customThemes)
            ? saved.customThemes.map((item, index) => sanitizeCustomTheme(item, index)).filter((t): t is MdThemeDef => Boolean(t))
            : [];
        const rawExt: Partial<MdExtOptions> = saved.ext && typeof saved.ext === 'object' ? saved.ext : {};
        const ext: MdExtOptions = {
            mermaid: rawExt.mermaid !== false,
            math: rawExt.math !== false,
            footnotes: rawExt.footnotes !== false,
            highlight: rawExt.highlight !== false,
        };
        return {
            themeId: typeof saved.themeId === 'string' ? saved.themeId : base.themeId,
            fontKey: ['sans', 'serif', 'source', 'mono', 'custom'].includes(String(saved.fontKey)) ? (saved.fontKey as MdFontKey) : base.fontKey,
            fontCustom: typeof saved.fontCustom === 'string' ? saved.fontCustom.slice(0, 160) : base.fontCustom,
            fontSize: clamp(saved.fontSize, 12, 22, base.fontSize),
            lineHeight: clamp(saved.lineHeight, 1.4, 2.4, base.lineHeight),
            width: clamp(saved.width, 560, 1200, base.width),
            paddingX: clamp(saved.paddingX, 12, 80, base.paddingX),
            codeStyle: ['auto', 'light', 'dark'].includes(String(saved.codeStyle)) ? (saved.codeStyle as MdCodeStyle) : base.codeStyle,
            autoSaveSec: clamp(saved.autoSaveSec, 0, 60, base.autoSaveSec),
            ext,
            customThemes,
            spellcheck: saved.spellcheck === true,
            zoom: clamp(saved.zoom, 0.8, 1.5, base.zoom),
        };
    } catch {
        return base;
    }
}

export const mdPrefs = reactive<MdPrefs>(loadPrefs());

watch(mdPrefs, value => {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
    } catch { /* 隐私模式忽略 */ }
}, {deep: true});

export function resetMdPrefs() {
    const base = defaults();
    // 保留用户导入的主题，其余恢复默认
    const keep = mdPrefs.customThemes;
    Object.assign(mdPrefs, base, {customThemes: keep});
}

/* ============================ 偏好 → 渲染选项 / CSS 变量 ============================ */

/** 应用当前是否深色（由 MarkdownView 监听 <html data-theme> 同步过来） */
export const mdAppDark = ref(false);

export function mdRenderOptions(): MdExtOptions {
    return {...mdPrefs.ext};
}

export function allThemes(): MdThemeDef[] {
    return [...BUILTIN_THEMES, ...mdPrefs.customThemes];
}

export function currentTheme(): MdThemeDef {
    return allThemes().find(t => t.id === mdPrefs.themeId) || BUILTIN_THEMES[0];
}

const FONT_STACKS: Record<Exclude<MdFontKey, 'custom'>, string> = {
    sans: "'DM Sans', 'Noto Sans SC', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
    serif: "'Noto Serif SC', 'Songti SC', Georgia, 'Times New Roman', serif",
    source: "'Source Han Sans SC', 'PingFang SC', 'Microsoft YaHei', -apple-system, sans-serif",
    mono: "'SFMono-Regular', ui-monospace, Menlo, Consolas, 'Noto Sans Mono CJK SC', monospace",
};

export function editorFontStack(): string {
    if (mdPrefs.fontKey === 'custom') {
        const custom = mdPrefs.fontCustom.replace(/[;{}<>]/g, '').trim();
        return custom || FONT_STACKS.sans;
    }
    return FONT_STACKS[mdPrefs.fontKey] || FONT_STACKS.sans;
}

const CODE_OVERRIDES: Record<'light' | 'dark' | 'auto', Partial<MdThemeVars>> = {
    light: {
        fenceBg: '#f6f8fa', fenceBar: '#eaeef2', fenceLine: '#d0d7de', fenceInk: '#1f2328',
        kw: '#8250df', str: '#0a7b4f', num: '#953800',
    },
    dark: {
        fenceBg: '#1e1e2e', fenceBar: '#181825', fenceLine: '#313244', fenceInk: '#cdd6f4',
        kw: '#c792ea', str: '#a6e3a1', num: '#fab387',
    },
    auto: {},
};

/** 生成挂到 `.md-app` 上的 CSS 变量（主题配色 + 排版参数 + 代码块配色）。 */
export function editorCssVars(): Record<string, string> {
    const theme = currentTheme();
    const useDark = theme.auto ? mdAppDark.value : false;
    const base = useDark && theme.dark ? theme.dark : theme.light;
    const codeOverride = CODE_OVERRIDES[mdPrefs.codeStyle] || {};
    const merged: MdThemeVars = {...base, ...codeOverride};
    const fenceBg = merged.fenceBg || `color-mix(in srgb, ${base.canvas} 70%, ${base.surface})`;
    const fenceBar = merged.fenceBar || `color-mix(in srgb, ${base.canvas} 55%, ${base.surface})`;
    const fenceLine = merged.fenceLine || base.line;
    const vars: Record<string, string> = {
        '--canvas': base.canvas,
        '--surface': base.surface,
        '--ink': base.ink,
        '--muted': base.muted,
        '--line': base.line,
        '--brand': base.brand,
        '--warm': base.warm || base.line,
        '--soft': base.soft || `color-mix(in srgb, ${base.brand} 12%, ${base.surface})`,
        '--md-font': editorFontStack(),
        '--md-font-size': `${(mdPrefs.fontSize * (mdPrefs.zoom || 1)).toFixed(2)}px`,
        '--md-line-height': String(mdPrefs.lineHeight),
        '--md-width': `${mdPrefs.width}px`,
        '--md-padding-x': `${mdPrefs.paddingX}px`,
        '--md-fence-bg': fenceBg,
        '--md-fence-bar': fenceBar,
        '--md-fence-line': fenceLine,
        '--md-fence-ink': merged.fenceInk || base.ink,
        '--md-kw': merged.kw || '#7a5af8',
        '--md-str': merged.str || '#199a63',
        '--md-num': merged.num || '#c2691a',
    };
    return vars;
}

/**
 * 当前编辑器主题是否偏暗：Mermaid / 导出的图表配色需要它。
 * 以最终生效的 --canvas 亮度判断，因此自定义主题、代码块配色覆盖都不影响结论。
 */
export function editorThemeDark(): boolean {
    const raw = (editorCssVars()['--canvas'] || '').trim();
    const match = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(raw);
    if (!match) return mdAppDark.value;
    const hex = match[1].length === 3
        ? match[1].split('').map(ch => ch + ch).join('')
        : match[1];
    const r = parseInt(hex.slice(0, 2), 16);
    const g = parseInt(hex.slice(2, 4), 16);
    const b = parseInt(hex.slice(4, 6), 16);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 < 0.5;
}

/** 规范化并加入自定义主题；已存在同 id 时覆盖。 */
export function addCustomTheme(input: unknown): MdThemeDef {
    const theme = parseCommunityTheme(input);
    const existingIndex = mdPrefs.customThemes.findIndex(t => t.id === theme.id);
    if (existingIndex >= 0) {
        mdPrefs.customThemes.splice(existingIndex, 1, theme);
    } else {
        mdPrefs.customThemes.push(theme);
    }
    mdPrefs.themeId = theme.id;
    return theme;
}

export function removeCustomTheme(id: string) {
    const index = mdPrefs.customThemes.findIndex(t => t.id === id);
    if (index >= 0) mdPrefs.customThemes.splice(index, 1);
    if (mdPrefs.themeId === id) mdPrefs.themeId = 'auto';
}
