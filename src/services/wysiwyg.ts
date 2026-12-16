/**
 * 所见即所得（WYSIWYG）编辑层的 DOM ⇄ Markdown 双向转换。
 *
 * 设计要点（参考 Vditor 的 IR 模式与 Milkdown 的取舍后自己定的）：
 * - **块级缓存原文**：文档被切成若干顶层块，每块记住自己的 md 源码；编辑时只重写
 *   被改过的那一块，其余块原样拼回。整篇回写那种做法会把表格分隔线、`- [X]`、
 *   行尾两个空格、缩进代码全规范化掉——用户只改一个错别字却动了整份文件。
 * - **块内用 DOM 当模型**：块里就是富文本（标题就是 <h2>，列表就是 <ul><li>），
 *   语法符号一律不显示；只在写回时生成 markdown。
 * - 不再依赖 execCommand（WebKit/WebView2 下行为不一），格式命令由组件自己包节点。
 */

import {renderMarkdown, splitTopBlocks, type RenderOptions, type TopBlock} from './markdown';

export interface BuiltBlock {
    html: string;
    /** p / h1..h6 / list / quote / fence / table / hr */
    kind: string;
}

const RE_FENCE_LINE = /^\s{0,3}(`{3,}|~{3,})\s*([^\s`]*)/;
const RE_MATH_LINE = /^\s{0,3}\$\$\s*(.*)$/;
const RE_FN_LINE = /^\s{0,3}\[\^([^\]]+)\]:\s*(.*)$/;
const BLOCK_TAGS = new Set(['P', 'DIV', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'UL', 'OL', 'LI', 'PRE', 'BLOCKQUOTE', 'TABLE', 'HR']);

/* ============================ HTML 转义 ============================ */

const ESCAPES: Record<string, string> = {'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'};

export function escHtml(text: string): string {
    return text.replace(/[&<>"']/g, ch => ESCAPES[ch]);
}

/* ============================ 源码 → 编辑用 DOM ============================ */

function fenceParts(src: string): {lang: string; code: string} {
    const lines = src.replace(/\r\n?/g, '\n').split('\n');
    const open = lines[0].match(RE_FENCE_LINE);
    const lang = (open?.[2] || '').trim();
    let body = lines.slice(1);
    if (body.length && /^\s{0,3}(`{3,}|~{3,})\s*$/.test(body[body.length - 1])) body = body.slice(0, -1);
    return {lang, code: body.join('\n')};
}

/**
 * 代码正文：换行一律用 <br>。
 * 裸 `\n` 文本节点在 contenteditable 里会被 Chrome 的编辑命令当成行尾空白推到后面，
 * 打一行代码就把上一行拼没了；<br> 是元素，innerText 又会还原成 `\n`，往返都安全。
 */
function codeToHtml(code: string): string {
    // 末尾补一个零宽字符：块尾只有 <br> 时浏览器会把光标放到 br 前面，敲字就跑到上一行去了
    if (!code) return '\u200b';
    return escHtml(code).replace(/\n/g, '<br>') + '\u200b';
}

export function buildBlock(src: string, options?: RenderOptions): BuiltBlock {
    if (!src.trim()) return {html: '<p><br></p>', kind: 'p'};

    const first = src.split('\n')[0];

    const math = options?.math !== false ? first.match(RE_MATH_LINE) : null;
    if (math) {
        const lines = src.replace(/\r\n?/g, '\n').split('\n');
        let expr: string;
        if (/\$\$\s*$/.test(math[1])) {
            expr = math[1].replace(/\$\$\s*$/, '');
        } else {
            let body = lines.slice(1);
            if (body.length && /^\s{0,3}\$\$\s*$/.test(body[body.length - 1])) body = body.slice(0, -1);
            expr = [math[1], ...body].join('\n');
        }
        return {
            kind: 'math',
            html:
                `<div class="wb-fence wb-math" data-lang="math" data-view="preview">` +
                `<div class="wb-fence-bar" contenteditable="false"><span>公式</span>` +
                `<button type="button" class="wb-math-toggle" contenteditable="false">源码</button></div>` +
                `<pre class="wb-code wb-math-source" spellcheck="false">${codeToHtml(expr)}</pre>` +
                `<div class="wb-math-preview" contenteditable="false"><span class="wb-math-loading">正在渲染公式…</span></div>` +
                `</div>`,
        };
    }

    const fn = options?.footnotes !== false ? first.match(RE_FN_LINE) : null;
    if (fn) {
        const rest = [fn[2], ...src.split('\n').slice(1)].join('\n');
        const inner = renderMarkdown(rest, options).html.replace(/^<p>/, '').replace(/<\/p>$/, '');
        return {
            kind: 'fn',
            html:
                `<div class="wb-fn-def" data-fn="${escHtml(fn[1])}">` +
                `<span class="wb-fn-label" contenteditable="false">[^${escHtml(fn[1])}]:</span> ` +
                `<span class="wb-fn-text">${inner}</span></div>`,
        };
    }

    if (RE_FENCE_LINE.test(first)) {
        const {lang, code} = fenceParts(src);
        if (options?.mermaid !== false && lang.toLowerCase() === 'mermaid') {
            // 图形是非编辑区；源码一直留在 <pre> 里，隐藏时也能被 serializeFence 原样读回。
            return {
                kind: 'fence',
                html:
                    `<div class="wb-fence wb-mermaid" data-lang="mermaid" data-view="preview">` +
                    `<div class="wb-fence-bar" contenteditable="false"><span>mermaid</span>` +
                    `<button type="button" class="wb-mermaid-toggle" contenteditable="false">源码</button></div>` +
                    `<pre class="wb-code wb-mermaid-source" spellcheck="false">${codeToHtml(code)}</pre>` +
                    `<div class="wb-mermaid-preview" contenteditable="false"><span class="wb-mermaid-loading">正在渲染图表…</span></div>` +
                    `</div>`,
            };
        }
        return {
            kind: 'fence',
            html:
                `<div class="wb-fence" data-lang="${escHtml(lang)}">` +
                `<div class="wb-fence-bar" contenteditable="false"><span>${escHtml(lang || 'text')}</span></div>` +
                `<pre class="wb-code" spellcheck="false">${codeToHtml(code)}</pre></div>`,
        };
    }

    const {html} = renderMarkdown(src, options);
    if (/^<h([1-6])/.test(html)) return {html, kind: `h${html[2]}`};
    if (html.startsWith('<div class="md-table-wrap">')) return {html, kind: 'table'};
    if (html.startsWith('<hr')) return {html, kind: 'hr'};
    if (html.startsWith('<ul') || html.startsWith('<ol')) return {html, kind: 'list'};
    if (html.startsWith('<blockquote')) return {html, kind: 'quote'};
    return {html, kind: 'p'};
}

/** 渲染器输出的任务项是 `<label><input disabled>`，编辑态换成可点的 span（input 没法点也序列化不了） */
function convertTaskLabels(root: HTMLElement) {
    for (const label of Array.from(root.querySelectorAll('label.md-task'))) {
        const input = label.querySelector('input');
        const span = label.querySelector('span');
        const check = document.createElement('span');
        check.className = 'wb-check';
        check.contentEditable = 'false';
        check.setAttribute('data-checked', input && input.hasAttribute('checked') ? '1' : '0');
        const rest = span ? Array.from(span.childNodes) : Array.from(label.childNodes).filter(node => node !== input);
        label.replaceWith(check, ...rest);
    }
}

/** 行内节点对应的 Markdown 标记，供编辑器在光标进入时露出源码提示。 */
const INLINE_MARK: Record<string, string> = {STRONG: '**', EM: '*', CODE: '`', DEL: '~~', MARK: '=='};

/** 生成一个块外壳：`.wb-b` 与缓存里的块一一对应，回车在壳内换行也不会丢映射。 */
export function renderBlockElement(src: string, options?: RenderOptions): HTMLElement {
    const built = buildBlock(src, options);
    const wrap = document.createElement('div');
    wrap.className = 'wb-b';
    wrap.dataset.kind = built.kind;
    wrap.innerHTML = built.html;
    wrap.querySelectorAll<HTMLElement>('strong, em, code, del, mark').forEach(el => {
        el.dataset.md = INLINE_MARK[el.tagName] || '';
    });
    // 公式由源码属性驱动，正文里不直接编辑渲染出来的节点
    wrap.querySelectorAll<HTMLElement>('.md-math-inline, .md-fn-ref').forEach(el => {
        el.contentEditable = 'false';
    });
    convertTaskLabels(wrap);
    return wrap;
}

/* ============================ 编辑用 DOM → 源码 ============================ */

/** 文字里的语法字符要转义，否则 `2 * 3 * 4` 会被当成斜体。 */
function escapeText(text: string): string {
    return text
        .replace(/\u200b/g, '')
        .replace(/\\/g, '\\\\')
        .replace(/([`*_[\]~=])/g, '\\$1');
}

/** 行首形如标题/引用/列表文字的，补一个反斜杠，保证写完再读还是同一行。 */
function guardLineStarts(text: string): string {
    return text
        .split('\n')
        .map(line => (/^\s{0,3}(#{1,6}\s|>\s?|[-+*]\s)/.test(line) ? line.replace(/^(\s*)/, '$1\\') : line))
        .join('\n');
}

function hasBlockChildren(el: Element): boolean {
    for (const child of Array.from(el.children)) {
        if (BLOCK_TAGS.has(child.tagName) || child.classList.contains('wb-fence') || child.classList.contains('md-table-wrap')) return true;
    }
    return false;
}

function textOf(el: Element): string {
    return (el as HTMLElement).innerText ?? el.textContent ?? '';
}

/* ---------- 行内 ---------- */

function inlineOf(node: Node): string {
    let out = '';
    for (const child of Array.from(node.childNodes)) out += inlineNode(child);
    return out;
}

function inlineNode(node: Node): string {
    if (node.nodeType === 3) return escapeText(node.textContent || '');
    if (node.nodeType !== 1) return '';
    const el = node as HTMLElement;
    const tag = el.tagName;

    // 空文档提示是编辑器自己插的展示节点，绝不能进 Markdown
    if (el.classList.contains('wb-ghost')) return '';
    // 空文档提示是编辑器自己插的展示节点，绝不能进 Markdown
    if (el.classList.contains('wb-ghost')) return '';
    if (el.classList.contains('wb-check') || el.classList.contains('wb-fence-bar')) return '';
    // 行内公式与脚注引用在渲染态是带 data 的节点，必须按原文标记写回，否则会丢 $ 或被转义
    if (el.classList.contains('md-math-inline')) return `$${el.dataset.math || (el.textContent || '').replace(/\u200b/g, '')}$`;
    if (el.classList.contains('md-fn-ref')) return `[^${el.dataset.fn || ''}]`;
    if (tag === 'INPUT') return '';
    if (tag === 'BR') return '  \n';
    if (tag === 'STRONG' || tag === 'B') return `**${inlineOf(el)}**`;
    if (tag === 'EM' || tag === 'I') return `*${inlineOf(el)}*`;
    if (tag === 'DEL' || tag === 'S' || tag === 'STRIKE') return `~~${inlineOf(el)}~~`;
    if (tag === 'MARK') return `==${inlineOf(el)}==`;
    if (tag === 'CODE') {
        const body = (el.textContent || '').replace(/\u200b/g, '');
        const ticks = body.includes('`') ? '``' : '`';
        return body ? `${ticks}${body}${ticks}` : '';
    }
    if (tag === 'A') {
        const href = el.getAttribute('href') || '';
        const label = inlineOf(el);
        if (!label) return '';
        const target = /[\s()]/.test(href) ? `<${href}>` : href;
        return `[${label}](${target})`;
    }
    if (tag === 'IMG') {
        const src = el.dataset.rel || el.getAttribute('src') || '';
        const alt = el.getAttribute('alt') || '';
        return src.startsWith('data:') ? '' : `![${alt}](${src})`;
    }
    // li 里被浏览器包了一层的 div/p：当作软换行
    if (tag === 'P' || tag === 'DIV') return `\n${inlineOf(el)}`;
    return inlineOf(el);
}

/* ---------- 块 ---------- */

function serializeList(list: Element, depth: number): string {
    const ordered = list.tagName === 'OL';
    const indent = '  '.repeat(depth);
    const lines: string[] = [];
    let index = 1;

    for (const child of Array.from(list.children)) {
        if (child.tagName !== 'LI') {
            const extra = serializeNode(child);
            if (extra) lines.push(extra);
            continue;
        }
        const nested: Element[] = [];
        let body = '';
        for (const node of Array.from(child.childNodes)) {
            if (node.nodeType === 1 && ((node as HTMLElement).tagName === 'UL' || (node as HTMLElement).tagName === 'OL')) {
                nested.push(node as Element);
                continue;
            }
            body += inlineNode(node);
        }
        const check = child.querySelector(':scope > .wb-check');
        const marker = check ? (check.getAttribute('data-checked') === '1' ? '[x] ' : '[ ] ') : '';
        const chunks = body.replace(/\u200b/g, '').split('\n');
        const head = chunks[0].replace(/^\s+/, '');
        lines.push(`${indent}${ordered ? `${index}. ` : '- '}${marker}${head.trimEnd()}`);
        for (const cont of chunks.slice(1)) {
            if (cont.trim()) lines.push(`${indent}  ${cont.trim()}`);
        }
        for (const item of nested) lines.push(serializeList(item, depth + 1));
        index += 1;
    }
    return lines.join('\n');
}

function serializeQuote(el: Element): string {
    const inner = Array.from(el.childNodes)
        .map(serializeNode)
        .filter((piece): piece is string => piece !== null)
        .join('\n\n');
    return inner
        .split('\n')
        .map(line => (line.trim() ? `> ${line}` : '>'))
        .join('\n');
}

/** <pre> 里的 <br> 在隐藏状态下 innerText 不一定还原成换行，直接按节点读最稳。 */
function preTextOf(pre: Element | null): string {
    if (!pre) return '';
    let out = '';
    const walk = (node: Node) => {
        if (node.nodeType === Node.TEXT_NODE) out += node.textContent || '';
        else if (node.nodeType === Node.ELEMENT_NODE) {
            const el = node as HTMLElement;
            if (el.tagName === 'BR') out += '\n';
            else Array.from(el.childNodes).forEach(walk);
        }
    };
    Array.from(pre.childNodes).forEach(walk);
    return out;
}

function serializeFence(el: Element): string {
    const lang = el.getAttribute('data-lang') || '';
    const pre = el.querySelector('pre');
    const code = preTextOf(pre).replace(/\u00a0/g, ' ').replace(/\u200b/g, '').replace(/\n+$/, '');
    return `\`\`\`${lang}\n${code}\n\`\`\``;
}

/** 单元格走行内序列化，粗体/斜体/代码/链接都能写回；<br> 在表格一行里放不下，退化成空格。 */
function cellMarkdown(cell: Element): string {
    let out = '';
    for (const node of Array.from(cell.childNodes)) {
        if (node.nodeType === 1 && (node as HTMLElement).tagName === 'BR') {
            if (out && !/\s$/.test(out)) out += ' ';
            continue;
        }
        out += inlineNode(node);
    }
    return out
        .replace(/\u00a0/g, ' ')
        .replace(/\u200b/g, '')
        .replace(/\s*\n\s*/g, ' ')
        .replace(/\|/g, '\\|')
        .trim();
}

/** 表头单元格的对齐样式（渲染器用 inline style，也兼容 align 属性）。 */
function alignOf(cell: Element | undefined): '' | 'left' | 'center' | 'right' {
    if (!cell) return '';
    const inline = ((cell as HTMLElement).style?.textAlign || cell.getAttribute('align') || '').toLowerCase();
    if (inline === 'left' || inline === 'center' || inline === 'right') return inline;
    return '';
}

function serializeTable(el: Element): string {
    const table = el.querySelector('table');
    if (!table) return '';
    const rows = Array.from(table.querySelectorAll('tr'));
    if (!rows.length) return '';
    const cellsOf = (row: Element) => Array.from(row.children).map(cellMarkdown);
    const header = cellsOf(rows[0]);
    // 分隔行按表头单元格原样回写对齐：:--- / :---: / ---: / ---，避免保存后对齐丢失
    const headerCells = Array.from(rows[0].children);
    const sep = header.map((_cell, index) => {
        const align = alignOf(headerCells[index]);
        if (align === 'center') return ':---:';
        if (align === 'right') return '---:';
        if (align === 'left') return ':---';
        return '---';
    });
    const lines = [`| ${header.join(' | ')} |`, `| ${sep.join(' | ')} |`];
    for (const row of rows.slice(1)) {
        const cells = cellsOf(row);
        while (cells.length < header.length) cells.push('');
        lines.push(`| ${cells.join(' | ')} |`);
    }
    return lines.join('\n');
}

/** 单个块节点 → markdown；无法识别的节点按行内文本兜底。 */
function serializeNode(node: Node): string | null {
    if (node.nodeType === 3) {
        const text = (node.textContent || '').trim();
        return text ? guardLineStarts(escapeText(text)) : '';
    }
    if (node.nodeType !== 1) return null;
    const el = node as HTMLElement;

    if (el.classList.contains('wb-math')) {
        const pre = el.querySelector('pre');
        const code = preTextOf(pre).replace(/\u00a0/g, ' ').replace(/\u200b/g, '').replace(/\n+$/, '');
        return code.includes('\n') ? `$$\n${code}\n$$` : `$$${code}$$`;
    }
    if (el.classList.contains('wb-fn-def')) {
        const text = el.querySelector('.wb-fn-text') || el;
        return `[^${el.dataset.fn || ''}]: ${inlineOf(text).trim()}`;
    }
    if (el.classList.contains('wb-fence')) return serializeFence(el);
    if (el.classList.contains('wb-raw')) return el.dataset.raw || '';
    if (el.classList.contains('md-table-wrap') || el.classList.contains('wb-table')) return serializeTable(el);

    const tag = el.tagName;
    if (/^H[1-6]$/.test(tag)) {
        const body = inlineOf(el).trim();
        return `${'#'.repeat(Number(tag[1]))} ${body}`.trimEnd();
    }
    if (tag === 'HR') return '---';
    if (tag === 'UL' || tag === 'OL') return serializeList(el, 0);
    if (tag === 'BLOCKQUOTE') return serializeQuote(el);
    if (tag === 'PRE') return `\`\`\`\n${textOf(el).replace(/\n+$/, '')}\n\`\`\``;
    if (tag === 'P' || tag === 'DIV' || tag === 'LI') {
        if (hasBlockChildren(el)) {
            return Array.from(el.childNodes)
                .map(serializeNode)
                .filter((piece): piece is string => piece !== null)
                .join('\n\n');
        }
        return guardLineStarts(inlineOf(el).trim());
    }
    return inlineOf(el);
}

/** 一个 `.wb-b` 外壳 → 该块的 markdown 源码。 */
export function serializeBlockEl(wrap: HTMLElement): string {
    const parts: string[] = [];
    for (const child of Array.from(wrap.childNodes)) {
        const piece = serializeNode(child);
        if (piece !== null) parts.push(piece);
    }
    while (parts.length && !parts[0].trim()) parts.shift();
    while (parts.length && !parts[parts.length - 1].trim()) parts.pop();
    return parts.join('\n\n').replace(/\n{3,}/g, '\n\n');
}

/* ============================ 拼接整篇 ============================ */

export function joinBlocks(lead: string, blocks: TopBlock[]): string {
    let out = lead;
    for (const block of blocks) out += block.src + block.sep;
    return out;
}

export function emptyDocBlocks(): TopBlock[] {
    return [{src: '', sep: '\n'}];
}

export {splitTopBlocks};
export type {TopBlock};
