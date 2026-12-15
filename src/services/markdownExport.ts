/**
 * Markdown 导出：把当前文档渲染成完全自包含的 HTML（图、公式、样式、字体都内嵌）。
 *
 * - 普通预览只在源码模式存在；导出必须不依赖模式、不依赖应用外壳，所以这里自己走一遍渲染。
 * - 样式复用应用里同一份 style.css 与文档主题 CSS，避免“预览好看、导出变样”。
 * - KaTeX 字体转换为 data URI，导出的单个 HTML 离线打开也能正确显示公式。
 */

import appCss from '../style.css?raw';
import katexCss from 'katex/dist/katex.min.css?raw';
import {renderMarkdown} from './markdown';
import {renderMermaidDiagram} from './mermaid';
import {renderMath} from './katex';
import {currentMdThemeId, mdThemeCss, type MdThemeId, themeVarsFor} from './mdTheme';

export type ImageResolver = (rel: string) => Promise<string | null>;

const fontModules = import.meta.glob<string>('../../node_modules/katex/dist/fonts/*.woff2', {
    eager: true,
    query: '?url',
    import: 'default',
});

let exportCssPromise: Promise<string> | null = null;

function toBase64(buffer: ArrayBuffer): string {
    const bytes = new Uint8Array(buffer);
    let binary = '';
    const chunk = 0x8000;
    for (let i = 0; i < bytes.length; i += chunk) {
        binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
    }
    return btoa(binary);
}

async function inlineKatexFonts(): Promise<string> {
    const replacement = new Map<string, string>();
    await Promise.all(Object.entries(fontModules).map(async ([key, url]) => {
        const name = key.split('/').pop() || '';
        try {
            const response = await fetch(url);
            if (!response.ok) return;
            const data = await response.arrayBuffer();
            replacement.set(name, `url(data:font/woff2;base64,${toBase64(data)}) format("woff2")`);
        } catch {
            // 单个字体读不到就保持原样，退化成系统字体，不影响其它内容导出
        }
    }));
    return katexCss.replace(/src:([^;}]+)/g, (whole, sources: string) => {
        const match = sources.match(/url\((['"]?)fonts\/([^)'"]+)\1\)/);
        if (!match) return whole;
        const dataUri = replacement.get(match[2]);
        return dataUri ? `src:${dataUri}` : whole;
    });
}

/** 应用样式 + 文档主题 + 带字体的 KaTeX 样式，只算一次。 */
async function exportCss(): Promise<string> {
    exportCssPromise ??= inlineKatexFonts().then(css => [appCss, mdThemeCss(), css].join('\n'));
    return exportCssPromise;
}

/** 生成一份已解析图片 / Mermaid / 公式的 .md-doc，不挂到页面上。 */
export async function prepareExportDoc(
    source: string,
    imageResolver?: ImageResolver,
    options?: {lightMermaid?: boolean},
): Promise<HTMLElement> {
    const root = document.createElement('article');
    root.className = 'md-doc';
    root.innerHTML = renderMarkdown(source.replace(/\r\n?/g, '\n')).html;

    if (imageResolver) {
        for (const img of Array.from(root.querySelectorAll<HTMLImageElement>('img[data-rel]'))) {
            const rel = img.dataset.rel || '';
            if (!rel) continue;
            try {
                const url = await imageResolver(rel);
                if (url) {
                    img.src = url;
                    delete img.dataset.rel;
                } else {
                    img.classList.add('md-img-missing');
                }
            } catch {
                img.classList.add('md-img-missing');
            }
        }
    }

    for (const fence of Array.from(root.querySelectorAll<HTMLElement>('.md-fence[data-lang="mermaid"]'))) {
        const code = (fence.querySelector('pre')?.textContent || '').replace(/\u200b/g, '');
        const holder = document.createElement('div');
        holder.className = 'md-mermaid';
        holder.innerHTML = await renderMermaidDiagram(code, options?.lightMermaid ? 'default' : undefined);
        fence.replaceWith(holder);
    }

    for (const node of Array.from(root.querySelectorAll<HTMLElement>('[data-math]'))) {
        const tex = node.dataset.math || '';
        node.innerHTML = await renderMath(tex, node.classList.contains('md-math-block'));
    }

    return root;
}

const PAGE_CSS = `
body{margin:0;min-width:0;min-height:0;padding:0;font-family:'DM Sans','Noto Sans SC',-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;color:var(--ink);background:var(--canvas)}
.md-doc{margin:0 auto;padding:36px 32px 80px}
.md-doc .md-fence-bar{user-select:none}
@media print{@page{size:A4;margin:18mm}body{background:#fff}.md-doc{padding:0;max-width:none;font-size:11pt}.md-doc .md-fence-bar{display:none}.md-doc .md-fence,.md-doc .md-mermaid,.md-doc .md-table-wrap,.md-doc .md-math-block{break-inside:avoid}.md-doc pre{white-space:pre-wrap;word-break:break-word}}
`;

function escapeHtml(text: string): string {
    return text.replace(/[&<>"']/g, ch => ({
        '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
    })[ch] || ch);
}

/** 把渲染好的正文包成一个离线可打开的 HTML 文件。 */
export async function buildStandaloneHtml(root: HTMLElement, title: string, themeId: MdThemeId = currentMdThemeId()): Promise<string> {
    const css = await exportCss();
    const appDark = document.documentElement.dataset.theme === 'dark';
    const vars = themeVarsFor(themeId);
    const varText = Object.entries(vars).map(([k, v]) => `${k}:${v}`).join(';');
    const name = escapeHtml(title || 'TidyDesk 文档');
    return `<!doctype html>
<html lang="zh-CN" data-theme="${appDark ? 'dark' : 'light'}">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${name}</title>
<style>${css}</style>
<style>${themeId === 'app' ? `body{${varText};background:var(--canvas)}` : ''}${PAGE_CSS}</style>
</head>
<body data-md-theme="${themeId}">
<article class="md-doc">${root.innerHTML}</article>
</body>
</html>`;
}

/** 打印用的离线副本：挂到 body 上，页面样式会把除它以外的内容全部隐藏。 */
export function mountPrintRoot(root: HTMLElement): HTMLElement {
    const holder = document.createElement('div');
    holder.className = 'md-print-root';
    holder.dataset.mdTheme = currentMdThemeId();
    holder.appendChild(root);
    document.body.appendChild(holder);
    return holder;
}
