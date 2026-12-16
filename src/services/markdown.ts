/**
 * 自包含 Markdown 渲染器（零依赖，桌面端与浏览器端行为一致）。
 *
 * 取舍说明：
 * - **不解析裸 HTML**：所有原文先转义，只输出白名单标签。本地文档也按不可信内容对待，
 *   避免 Markdown 里夹一段 `<script>` 就被执行。
 * - 支持 GitHub 常用子集：标题、围栏代码（带轻量高亮）、引用、有序/无序/任务列表（可嵌套）、
 *   GFM 表格、分隔线、段落与硬换行；行内支持代码跨度、粗体、斜体、删除线、高亮、链接、图片。
 * - 相对图片不直接给 src，输出 `data-rel` 由页面按文档目录解析（走 Rust 命令转 data URL，
 *   不依赖 Tauri 的 asset 协议与 fs scope）。
 */

export interface OutlineItem {
    level: number;
    text: string;
    id: string;
}

export interface RenderResult {
    html: string;
    outline: OutlineItem[];
}

/* ============================ 转义 ============================ */

const ESCAPES: Record<string, string> = {
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
};

function esc(text: string): string {
    return text.replace(/[&<>"']/g, ch => ESCAPES[ch]);
}

/* ============================ 渲染选项 ============================ */

/** Markdown 扩展开关（对应编辑器偏好设置）：缺省全开。 */
export interface RenderOptions {
    mermaid?: boolean;
    math?: boolean;
    footnotes?: boolean;
    highlight?: boolean;
}

const DEFAULT_OPTIONS: Required<RenderOptions> = {mermaid: true, math: true, footnotes: true, highlight: true};
let activeOptions: Required<RenderOptions> = {...DEFAULT_OPTIONS};

function withOptions<T>(options: RenderOptions | undefined, run: () => T): T {
    if (!options) return run();
    const prev = activeOptions;
    activeOptions = {...DEFAULT_OPTIONS, ...options};
    try {
        return run();
    } finally {
        activeOptions = prev;
    }
}

/* ============================ 行内解析 ============================ */

/** 只放行常见协议与相对路径，其他（如 javascript:）按纯文本处理。 */
function safeUrl(raw: string): string | null {
    const url = raw.trim();
    if (!url) return null;
    if (/^(https?:|mailto:|data:image\/|file:)/i.test(url)) return url;
    if (/^[a-z][a-z0-9+.-]*:/i.test(url)) return null;
    return url; // 相对路径：assets/x.png、./a.md、#anchor → 由页面按文档目录解析
}

interface InlineContext {
    tokens: string[];
}

function inline(text: string): string {
    const ctx: InlineContext = {tokens: []};
    const stash = (html: string) => {
        ctx.tokens.push(html);
        return `\u0000${ctx.tokens.length - 1}\u0000`;
    };

    let working = text;

    // 1) 代码跨度先抽走，里面不再做任何行内解析（前面紧跟反斜杠的不算代码）
    working = working.replace(/(^|[^\\])(`+)([^`]|[^`][\s\S]*?[^`])\2(?!`)/g, (_m, lead: string, _fence, code: string) => {
        const trimmed = code.replace(/^ | $/g, '');
        return lead + stash(`<code class="md-code">${esc(trimmed)}</code>`);
    });

    // 1.5) 行内公式与脚注引用先抽走，避免后面的转义/链接规则拆坏它们（受扩展开关控制）
    if (activeOptions.math) {
        working = working.replace(/(^|[^\\$])\$([^$\n]+)\$(?!\$)/g, (_m, lead: string, expr: string) =>
            lead + stash(`<span class="md-math-inline" data-math="${esc(expr)}">${esc(expr)}</span>`),
        );
    }
    if (activeOptions.footnotes) {
        working = working.replace(/\[\^([^\]]+)\]/g, (_m, id: string) =>
            stash(`<sup class="md-fn-ref" data-fn="${esc(id)}">[^${esc(id)}]</sup>`),
        );
    }

    // 2) 反斜杠转义
    working = working.replace(/\\([\\`*_{}[\]()#+\-.!>~|=])/g, (_m, ch: string) => stash(esc(ch)));

    // 3) 整体转义，之后只拼我们自己的标签
    working = esc(working);

    // 4) 图片与链接
    working = working.replace(
        /!\[([^\]]*)\]\(\s*(&lt;[^)]*&gt;|[^)\s]+)?\s*(?:&quot;([^&]*)&quot;)?\s*\)/g,
        (match, alt: string, src: string | undefined, title: string | undefined) => {
            const raw = (src || '').replace(/^&lt;|&gt;$/g, '');
            const url = safeUrl(raw);
            if (!url) return match;
            const titleAttr = title ? ` title="${title}"` : '';
            if (/^(https?:|data:image\/)/i.test(url)) {
                return `<img class="md-img" src="${url}" alt="${alt}"${titleAttr} loading="lazy">`;
            }
            // 相对路径 / 绝对路径 / file://：推迟到页面按文档位置解析成本地 data URL
            return `<img class="md-img" data-rel="${url}" alt="${alt}"${titleAttr} loading="lazy">`;
        },
    );

    working = working.replace(
        /\[([^\]]*)\]\(\s*(&lt;[^)]*&gt;|[^)\s]+)?\s*(?:&quot;([^&]*)&quot;)?\s*\)/g,
        (match, label: string, href: string | undefined, title: string | undefined) => {
            const raw = (href || '').replace(/^&lt;|&gt;$/g, '');
            const url = safeUrl(raw);
            if (!url) return match;
            const titleAttr = title ? ` title="${title}"` : '';
            const external = /^https?:/i.test(url);
            return `<a href="${url}"${titleAttr}${external ? ' target="_blank" rel="noreferrer noopener"' : ''}>${label}</a>`;
        },
    );

    // 5) 自动链接
    working = working.replace(/&lt;(https?:\/\/[^\s]+?)&gt;/g, (_m, url: string) => {
        const safe = safeUrl(url);
        return safe ? `<a href="${safe}" target="_blank" rel="noreferrer noopener">${safe}</a>` : url;
    });

    // 6) 强调（顺序：粗体 → 删除线 → 高亮 → 斜体）
    working = working.replace(/\*\*(\S[\s\S]*?\S|\S)\*\*/g, '<strong>$1</strong>');
    working = working.replace(/__(\S[\s\S]*?\S|\S)__/g, '<strong>$1</strong>');
    working = working.replace(/~~(\S[\s\S]*?\S|\S)~~/g, '<del>$1</del>');
    if (activeOptions.highlight) working = working.replace(/==(\S[\s\S]*?\S|\S)==/g, '<mark class="md-mark">$1</mark>');
    working = working.replace(/(^|[^*])\*(\S[\s\S]*?\S|\S)\*(?!\*)/g, '$1<em>$2</em>');
    working = working.replace(/(^|[\s(])_(\S[\s\S]*?\S|\S)_(?![\w])/g, '$1<em>$2</em>');

    // 7) 还原占位
    return working.replace(/\u0000(\d+)\u0000/g, (_m, index: string) => ctx.tokens[Number(index)] ?? '');
}

/** 去掉行内标记，用于大纲与标题锚点文字。 */
function plain(text: string): string {
    return text
        .replace(/`+([^`]*)`+/g, '$1')
        .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/[*_~=]{1,3}/g, '')
        .replace(/<[^>]+>/g, '')
        .trim();
}

/* ============================ 代码高亮（轻量） ============================ */

const KEYWORDS: Record<string, Set<string>> = {
    js: new Set('const let var function return if else for while class new await async import export from default try catch finally throw typeof instanceof of in null undefined true false extends super this switch case break continue delete void yield static get set'.split(' ')),
    json: new Set('true false null'.split(' ')),
    css: new Set('important media supports keyframes from to'.split(' ')),
    html: new Set('div span a img pre code html head body script style link meta'.split(' ')),
    bash: new Set('if then else fi for do done while case esac function return export local echo cd ls cp mv rm mkdir sudo git npm node'.split(' ')),
    rust: new Set('fn let mut const static struct enum impl trait pub use mod match if else for while loop return break continue where self Self as move ref dyn async await unsafe crate super'.split(' ')),
    python: new Set('def class return if elif else for while import from as with try except finally raise pass lambda yield global nonlocal assert del in is not and or None True False self'.split(' ')),
    sql: new Set('select from where insert update delete join left right inner outer on group by order limit offset as and or not null'.split(' ')),
};

function familyOf(lang: string): string {
    const key = lang.toLowerCase();
    if (['js', 'jsx', 'javascript', 'ts', 'tsx', 'typescript', 'java', 'c', 'cpp', 'c++', 'go', 'swift', 'kotlin', 'php'].includes(key)) return 'js';
    if (['json', 'jsonc'].includes(key)) return 'json';
    if (['css', 'scss', 'less'].includes(key)) return 'css';
    if (['html', 'xml', 'vue', 'svg'].includes(key)) return 'html';
    if (['sh', 'bash', 'zsh', 'shell', 'console'].includes(key)) return 'bash';
    if (['rs', 'rust'].includes(key)) return 'rust';
    if (['py', 'python'].includes(key)) return 'python';
    if (['sql'].includes(key)) return 'sql';
    return '';
}

/** 逐字符扫描着色：只认字符串、注释、数字、关键字四类，够读即可，不追求语法完整。 */
function highlight(code: string, lang: string): string {
    const family = familyOf(lang);
    if (!family) return esc(code);
    const keywords = KEYWORDS[family] || new Set<string>();
    const hashComment = family === 'python' || family === 'bash';
    const sqlComment = family === 'sql';
    const out: string[] = [];
    let i = 0;

    const push = (cls: string, text: string) => out.push(`<span class="tok-${cls}">${esc(text)}</span>`);

    while (i < code.length) {
        const ch = code[i];
        const next = code[i + 1];

        // 注释
        if (hashComment && ch === '#') {
            const end = code.indexOf('\n', i);
            const stop = end === -1 ? code.length : end;
            push('com', code.slice(i, stop));
            i = stop;
            continue;
        }
        if (sqlComment && ch === '-' && next === '-') {
            const end = code.indexOf('\n', i);
            const stop = end === -1 ? code.length : end;
            push('com', code.slice(i, stop));
            i = stop;
            continue;
        }
        if (!hashComment && ch === '/' && next === '/') {
            const end = code.indexOf('\n', i);
            const stop = end === -1 ? code.length : end;
            push('com', code.slice(i, stop));
            i = stop;
            continue;
        }
        if (!hashComment && ch === '/' && next === '*') {
            const end = code.indexOf('*/', i + 2);
            const stop = end === -1 ? code.length : end + 2;
            push('com', code.slice(i, stop));
            i = stop;
            continue;
        }

        // 字符串
        if (ch === '"' || ch === "'" || ch === '`') {
            let j = i + 1;
            while (j < code.length) {
                if (code[j] === '\\') {
                    j += 2;
                    continue;
                }
                if (code[j] === ch) {
                    j += 1;
                    break;
                }
                if (code[j] === '\n' && ch !== '`') break;
                j += 1;
            }
            push('str', code.slice(i, j));
            i = j;
            continue;
        }

        // 数字
        if (/[0-9]/.test(ch) && !/[\w$]/.test(code[i - 1] || '')) {
            let j = i;
            while (j < code.length && /[0-9a-fA-FxX._]/.test(code[j])) j += 1;
            push('num', code.slice(i, j));
            i = j;
            continue;
        }

        // 标识符 / 关键字
        if (/[A-Za-z_$]/.test(ch)) {
            let j = i;
            while (j < code.length && /[\w$]/.test(code[j])) j += 1;
            const word = code.slice(i, j);
            if (keywords.has(word)) push('kw', word);
            else out.push(esc(word));
            i = j;
            continue;
        }

        out.push(esc(ch));
        i += 1;
    }

    return out.join('');
}

/* ============================ 块级解析 ============================ */

const RE_FENCE = /^\s{0,3}(`{3,}|~{3,})\s*([^\s`]*)/;
/** 块公式：可单行 `$$ x $$`，也可独立开合两行。 */
const RE_MATH = /^\s{0,3}\$\$\s*(.*)$/;
const RE_MATH_CLOSE = /^\s{0,3}\$\$\s*$/;
const RE_FN_DEF = /^\s{0,3}\[\^([^\]]+)\]:\s*(.*)$/;
const RE_HEADING = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const RE_HR = /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/;
const RE_QUOTE = /^\s{0,3}>\s?/;
const RE_LIST = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
const RE_TABLE_SEP = /^\s*\|?\s*:?-{1,}:?\s*(\|\s*:?-{1,}:?\s*)*\|?\s*$/;

function leadingSpaces(line: string): number {
    const match = line.match(/^ */);
    return match ? match[0].length : 0;
}

/** 表格按未转义的竖线切分，去掉首尾空单元。 */
function splitRow(line: string): string[] {
    const trimmed = line.trim().replace(/^\|/, '').replace(/\|$/, '');
    const cells: string[] = [];
    let buffer = '';
    for (let i = 0; i < trimmed.length; i += 1) {
        const ch = trimmed[i];
        if (ch === '\\' && trimmed[i + 1] === '|') {
            buffer += '|';
            i += 1;
            continue;
        }
        if (ch === '|') {
            cells.push(buffer.trim());
            buffer = '';
            continue;
        }
        buffer += ch;
    }
    cells.push(buffer.trim());
    return cells;
}

function isBlockStart(line: string, next: string | undefined): boolean {
    if (!line.trim()) return true;
    if (RE_FENCE.test(line) || RE_HEADING.test(line) || RE_HR.test(line) || RE_QUOTE.test(line)) return true;
    if (activeOptions.math && RE_MATH.test(line)) return true;
    if (activeOptions.footnotes && RE_FN_DEF.test(line)) return true;
    if (RE_LIST.test(line)) return true;
    if (line.includes('|') && next !== undefined && RE_TABLE_SEP.test(next) && next.includes('-')) return true;
    return false;
}

interface ListItem {
    ordered: boolean;
    text: string;
    children: string;
}

/** 解析一个同层的列表块；子层递归成嵌套 <ul>/<ol> 挂到上一项末尾。 */
function parseList(lines: string[], start: number): {html: string; next: number} {
    const first = lines[start].match(RE_LIST)!;
    const baseIndent = first[1].length;
    const ordered = /\d/.test(first[2]);
    const items: ListItem[] = [];
    let i = start;

    while (i < lines.length) {
        const match = lines[i].match(RE_LIST);
        if (!match) break;
        const indent = match[1].length;
        if (indent < baseIndent) break;
        if (indent > baseIndent) {
            const nested = parseList(lines, i);
            if (items.length) items[items.length - 1].children += nested.html;
            i = nested.next;
            continue;
        }
        let text = match[3];
        let cursor = i + 1;
        // 续行：非列表行且比标记缩进更深；遇到任何列表项都交回外层，由缩进决定是否嵌套
        while (cursor < lines.length) {
            const line = lines[cursor];
            if (!line.trim()) break;
            if (RE_LIST.test(line)) break;
            if (leadingSpaces(line) <= baseIndent) break;
            text += `\n${line.trim()}`;
            cursor += 1;
        }
        items.push({ordered, text, children: ''});
        i = cursor;
    }

    const tag = ordered ? 'ol' : 'ul';
    const body = items
        .map(item => {
            const task = item.text.match(/^\[([ xX])\]\s+([\s\S]*)$/);
            const content = task
                ? `<label class="md-task"><input type="checkbox" disabled${/[xX]/.test(task[1]) ? ' checked' : ''}><span>${inline(task[2])}</span></label>`
                : inline(item.text).replace(/\n/g, '<br>');
            const cls = task ? ' class="md-li-task"' : '';
            return `<li${cls}>${content}${item.children}</li>`;
        })
        .join('');
    return {html: `<${tag}>${body}</${tag}>`, next: i};
}

interface FootnoteDef { id: string; text: string }

function renderBlocks(lines: string[], outline: OutlineItem[], footnotes: FootnoteDef[] = []): string {
    const out: string[] = [];
    let i = 0;
    let headingIndex = 0;

    while (i < lines.length) {
        const line = lines[i];
        const next = lines[i + 1];

        if (!line.trim()) {
            i += 1;
            continue;
        }

        // 块公式（数学扩展关闭时按普通段落处理）
        const math = activeOptions.math ? line.match(RE_MATH) : null;
        if (math) {
            let expr = '';
            let cursor = i + 1;
            const oneLine = math[1].match(/^(.*?)\$\$\s*$/);
            if (oneLine) {
                expr = oneLine[1];
            } else {
                expr = math[1];
                const body: string[] = [];
                while (cursor < lines.length && !RE_MATH_CLOSE.test(lines[cursor])) {
                    body.push(lines[cursor]);
                    cursor += 1;
                }
                expr = expr ? [expr, ...body].join('\n') : body.join('\n');
                cursor = Math.min(cursor + 1, lines.length);
            }
            out.push(`<div class="md-math-block" data-math="${esc(expr)}">${esc(expr)}</div>`);
            i = cursor;
            continue;
        }

        // 脚注定义：正文里不占位，统一沉到文末的脚注区
        const fnDef = activeOptions.footnotes ? line.match(RE_FN_DEF) : null;
        if (fnDef) {
            footnotes.push({id: fnDef[1], text: fnDef[2]});
            i += 1;
            continue;
        }

        // 围栏代码
        const fence = line.match(RE_FENCE);
        if (fence) {
            const marker = fence[1];
            const lang = (fence[2] || '').trim();
            const body: string[] = [];
            let cursor = i + 1;
            while (cursor < lines.length) {
                const closing = lines[cursor].trim();
                if (closing.startsWith(marker[0].repeat(marker.length)) && closing.replace(/[`~]/g, '') === '') break;
                body.push(lines[cursor]);
                cursor += 1;
            }
            const code = body.join('\n');
            const mermaidCls = activeOptions.mermaid && lang.toLowerCase() === 'mermaid' ? ' md-mermaid-fence' : '';
            out.push(
                `<div class="md-fence${mermaidCls}" data-lang="${esc(lang || 'text')}"><div class="md-fence-bar"><span>${esc(lang || 'text')}</span></div>` +
                    `<pre class="md-pre"><code class="lang-${esc(lang || 'text')}">${highlight(code, lang)}</code></pre></div>`,
            );
            i = cursor + 1;
            continue;
        }

        // 标题
        const heading = line.match(RE_HEADING);
        if (heading) {
            const level = heading[1].length;
            const text = heading[2];
            const id = `md-h-${headingIndex}`;
            headingIndex += 1;
            outline.push({level, text: plain(text), id});
            out.push(`<h${level} id="${id}">${inline(text)}</h${level}>`);
            i += 1;
            continue;
        }

        // 分隔线
        if (RE_HR.test(line)) {
            out.push('<hr class="md-hr">');
            i += 1;
            continue;
        }

        // 引用（内部递归）
        if (RE_QUOTE.test(line)) {
            const body: string[] = [];
            let cursor = i;
            while (cursor < lines.length && (RE_QUOTE.test(lines[cursor]) || (!lines[cursor].trim() && RE_QUOTE.test(lines[cursor + 1] || '')))) {
                body.push(lines[cursor].replace(RE_QUOTE, ''));
                cursor += 1;
            }
            out.push(`<blockquote class="md-quote">${renderBlocks(body, [], footnotes)}</blockquote>`);
            i = cursor;
            continue;
        }

        // 表格
        if (line.includes('|') && next !== undefined && RE_TABLE_SEP.test(next) && next.includes('-')) {
            const header = splitRow(line);
            const aligns = splitRow(next).map(cell => {
                const left = cell.startsWith(':');
                const right = cell.endsWith(':');
                if (left && right) return 'center';
                if (right) return 'right';
                if (left) return 'left';
                return '';
            });
            const rows: string[][] = [];
            let cursor = i + 2;
            while (cursor < lines.length && lines[cursor].includes('|') && lines[cursor].trim()) {
                rows.push(splitRow(lines[cursor]));
                cursor += 1;
            }
            const style = (index: number) => (aligns[index] ? ` style="text-align:${aligns[index]}"` : '');
            const head = header.map((cell, index) => `<th${style(index)}>${inline(cell)}</th>`).join('');
            const body = rows
                .map(
                    row =>
                        `<tr>${header
                            .map((_c, index) => `<td${style(index)}>${inline(row[index] ?? '')}</td>`)
                            .join('')}</tr>`,
                )
                .join('');
            out.push(`<div class="md-table-wrap"><table class="md-table"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`);
            i = cursor;
            continue;
        }

        // 列表
        if (RE_LIST.test(line)) {
            const list = parseList(lines, i);
            out.push(list.html);
            i = list.next;
            continue;
        }

        // 段落：连续行合并；行尾两个空格或反斜杠记作硬换行（先占位，过完行内再还原）
        const paragraph: string[] = [line];
        let cursor = i + 1;
        while (cursor < lines.length && !isBlockStart(lines[cursor], lines[cursor + 1])) {
            paragraph.push(lines[cursor]);
            cursor += 1;
        }
        const raw = paragraph.join('\n').replace(/ {2,}\n/g, '\u0001').replace(/\\\n/g, '\u0001');
        out.push(`<p>${inline(raw).replace(/\u0001/g, '<br>').replace(/\n/g, ' ')}</p>`);
        i = cursor;
    }

    return out.join('');
}

/* ============================ 块切分（所见即所得编辑器用） ============================ */

export interface TopBlock {
    /** 块本身（不含尾部空行），原样保留：没被改动的块保存时逐字节不变 */
    src: string;
    /** 块后到下一块之间的回车/空行，同样原样保留 */
    sep: string;
}

export interface SplitResult {
    /** 第一个块之前的内容（文档开头的空行等） */
    lead: string;
    blocks: TopBlock[];
}

/**
 * 把源码切成顶层块，切分规则与 renderBlocks 一致（同一套正则）。
 * 编辑器只回写「被改过的块」，其余块的 src/sep 直接原样拼回，
 * 这样打开文件保存一遍不会把表格分隔线、任务列表、缩进全规范化掉。
 */
export function splitTopBlocks(source: string, options?: RenderOptions): SplitResult {
    return withOptions(options, () => splitTopBlocksInner(source));
}

function splitTopBlocksInner(source: string): SplitResult {
    const normalized = source.replace(/\r\n?/g, '\n');
    const lines = normalized.split('\n');
    const starts: number[] = [];
    let offset = 0;
    for (const line of lines) {
        starts.push(offset);
        offset += line.length + 1;
    }
    const lineStart = (index: number) => (index < lines.length ? starts[index] : normalized.length);
    const lineEnd = (index: number) => (index < lines.length ? starts[index] + lines[index].length : normalized.length);

    const blocks: TopBlock[] = [];
    let i = 0;
    let lead = '';
    let seen = false;

    while (i < lines.length) {
        if (!lines[i].trim()) {
            i += 1;
            continue;
        }
        const from = i;
        let to = i;

        let fence: RegExpMatchArray | null = null;
        const math = activeOptions.math ? lines[i].match(RE_MATH) : null;
        if (math) {
            if (/\$\$\s*$/.test(math[1])) {
                to = i;
            } else {
                let cursor = i + 1;
                while (cursor < lines.length && !RE_MATH_CLOSE.test(lines[cursor])) cursor += 1;
                to = Math.min(cursor, lines.length - 1);
            }
        } else if (activeOptions.footnotes && RE_FN_DEF.test(lines[i])) {
            to = i;
        } else if (fence = lines[i].match(RE_FENCE)) {
            const marker = fence[1];
            let cursor = i + 1;
            while (cursor < lines.length) {
                const closing = lines[cursor].trim();
                if (closing.startsWith(marker[0].repeat(marker.length)) && closing.replace(/[`~]/g, '') === '') break;
                cursor += 1;
            }
            to = Math.min(cursor, lines.length - 1);
        } else if (RE_HEADING.test(lines[i]) || RE_HR.test(lines[i])) {
            to = i;
        } else if (RE_QUOTE.test(lines[i])) {
            let cursor = i;
            while (cursor < lines.length && (RE_QUOTE.test(lines[cursor]) || (!lines[cursor].trim() && RE_QUOTE.test(lines[cursor + 1] || '')))) {
                cursor += 1;
            }
            to = cursor - 1;
            while (to > from && !lines[to].trim()) to -= 1;
        } else if (lines[i].includes('|') && lines[i + 1] !== undefined && RE_TABLE_SEP.test(lines[i + 1]) && lines[i + 1].includes('-')) {
            let cursor = i + 2;
            while (cursor < lines.length && lines[cursor].includes('|') && lines[cursor].trim()) cursor += 1;
            to = cursor - 1;
        } else if (RE_LIST.test(lines[i])) {
            const baseIndent = leadingSpaces(lines[i]);
            let cursor = i + 1;
            while (cursor < lines.length) {
                const line = lines[cursor];
                if (!line.trim()) break;
                if (RE_LIST.test(line)) {
                    cursor += 1;
                    continue;
                }
                if (leadingSpaces(line) <= baseIndent) break;
                cursor += 1;
            }
            to = cursor - 1;
        } else {
            let cursor = i + 1;
            while (cursor < lines.length && !isBlockStart(lines[cursor], lines[cursor + 1])) cursor += 1;
            to = cursor - 1;
        }

        let j = to + 1;
        while (j < lines.length && !lines[j].trim()) j += 1;
        const sepEnd = j < lines.length ? lineStart(j) : normalized.length;

        if (!seen) {
            lead = normalized.slice(0, lineStart(from));
            seen = true;
        }
        blocks.push({src: normalized.slice(lineStart(from), lineEnd(to)), sep: normalized.slice(lineEnd(to), sepEnd)});
        i = j;
    }

    return {lead, blocks};
}

/* ============================ 对外接口 ============================ */

export function renderMarkdown(source: string, options?: RenderOptions): RenderResult {
    return withOptions(options, () => {
        const normalized = source.replace(/\r\n?/g, '\n');
        const outline: OutlineItem[] = [];
        const footnotes: FootnoteDef[] = [];
        const body = renderBlocks(normalized.split('\n'), outline, footnotes);
        const tail = footnotes.length
            ? `<section class="md-footnotes">` +
              footnotes
                  .map(fn => `<div class="md-fn-item" data-fn="${esc(fn.id)}"><span class="md-fn-label">[^${esc(fn.id)}]:</span> ${inline(fn.text)}</div>`)
                  .join('') +
              `</section>`
            : '';
        return {html: body + tail, outline};
    });
}

export interface DocStats {
    words: number;
    chars: number;
    lines: number;
    /** 中文按 350 字/分钟、英文按 200 词/分钟粗估 */
    minutes: number;
}

export function countStats(source: string): DocStats {
    const chars = source.replace(/\s/g, '').length;
    const cjk = (source.match(/[\u4e00-\u9fa5]/g) || []).length;
    const latin = (source.match(/[A-Za-z0-9_'-]+/g) || []).length;
    const words = cjk + latin;
    const minutes = Math.max(1, Math.round(cjk / 350 + latin / 200));
    return {words, chars, lines: source ? source.split('\n').length : 0, minutes};
}
