/**
 * Mermaid 图表渲染（按需加载）。
 *
 * - 只有文档里真的出现 ```mermaid 时才 import mermaid，避免拖慢整个工具箱启动。
 * - securityLevel 固定为 strict；Mermaid 默认的 secure 列表也禁止图内指令改写安全配置，
 *   本地文档按不可信内容对待，不执行图里的脚本。
 * - 亮/暗主题跟随应用主题的 data-theme；渲染失败时给出可读错误，而不是把异常 SVG 塞进页面。
 */

type MermaidInstance = typeof import('mermaid')['default'];

let mermaidPromise: Promise<MermaidInstance> | null = null;
let configuredTheme = '';
let renderSeq = 0;

const FONT_FAMILY =
    '"PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", "Source Han Sans SC", system-ui, sans-serif';

function esc(text: string): string {
    return text.replace(/[&<>"']/g, ch => ({
        '&': '&amp;',
        '<': '&lt;',
        '>': '&gt;',
        '"': '&quot;',
        "'": '&#39;',
    })[ch] || ch);
}

function currentTheme(): 'default' | 'dark' {
    return document.documentElement.dataset.theme === 'dark' ? 'dark' : 'default';
}

/** 供调用方把主题并进缓存 key：切换亮/暗后需要重新出图。 */
export function mermaidThemeKey(): string {
    return currentTheme();
}

async function instanceFor(theme: 'default' | 'dark'): Promise<MermaidInstance> {
    mermaidPromise ??= import('mermaid').then(mod => mod.default);
    const mermaid = await mermaidPromise;
    if (configuredTheme !== theme) {
        mermaid.initialize({
            startOnLoad: false,
            securityLevel: 'strict',
            suppressErrorRendering: true,
            theme,
            fontFamily: FONT_FAMILY,
            logLevel: 'error',
        });
        configuredTheme = theme;
    }
    return mermaid;
}

function errorMessage(error: unknown): string {
    const raw = error instanceof Error ? error.message : String(error || '未知错误');
    // Mermaid 的错误里常带大段堆栈/坐标，截一行就够定位语法问题
    const line = raw.split('\n').map(part => part.trim()).find(Boolean) || '未知错误';
    return line.length > 220 ? `${line.slice(0, 220)}…` : line;
}

/** 把一段 mermaid 源码渲染成 SVG 字符串；失败时返回带错误提示的 HTML。 */
export async function renderMermaidDiagram(code: string): Promise<string> {
    const source = code.replace(/\u200b/g, '').trim();
    if (!source) {
        return '<div class="md-mermaid-error">Mermaid 图为空</div>';
    }

    try {
        const theme = currentTheme();
        const mermaid = await instanceFor(theme);
        const id = `md-mermaid-${Date.now().toString(36)}-${(renderSeq += 1)}`;
        const {svg} = await mermaid.render(id, source);
        return svg;
    } catch (error) {
        return `<div class="md-mermaid-error">Mermaid 渲染失败：${esc(errorMessage(error))}</div>`;
    }
}
