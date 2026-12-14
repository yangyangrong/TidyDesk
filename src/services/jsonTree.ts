/**
 * JSON 结果的可折叠树。
 *
 * 为什么不用 `JSON.parse`：它会把超长整数转成 f64（丢精度）、把 `1.50`/`1e3` 变成规范数字、
 * 键顺序依赖引擎实现。这里直接扫描已格式化（或已校验）的 JSON 文本，**每个标量保留原文**，
 * 与后端格式化器「保真」的口径一致。输入必须已通过校验，因此不做错误恢复。
 */

export type JsonKind = 'object' | 'array' | 'string' | 'number' | 'boolean' | 'null';

export interface JsonEntry {
    /** 键的原文（不含两侧引号，转义保持原样）。 */
    key: string;
    value: JsonNode;
}

export interface JsonNode {
    kind: JsonKind;
    /** 标量原文；容器为空时是 `{}` / `[]`。 */
    raw: string;
    entries: JsonEntry[];
    items: JsonNode[];
}

/** 节点数上限：超过就不建树（前端渲染会很卡），由调用方退回文本视图。 */
const MAX_NODES = 60_000;
/** 递归深度上限，防止异常深的结构撑爆调用栈。 */
const MAX_DEPTH = 400;

export function parseJsonTree(text: string): JsonNode | null {
    let i = 0;
    let nodes = 0;
    let overflow = false;

    const skip = () => {
        while (i < text.length) {
            const c = text[i];
            if (c === ' ' || c === '\t' || c === '\n' || c === '\r') i += 1;
            else break;
        }
    };

    const readString = (): JsonNode => {
        const start = i;
        i += 1;
        while (i < text.length) {
            const c = text[i];
            if (c === '\\') { i += 2; continue; }
            if (c === '"') { i += 1; break; }
            i += 1;
        }
        nodes += 1;
        return {kind: 'string', raw: text.slice(start, i), entries: [], items: []};
    };

    const readScalar = (): JsonNode => {
        const start = i;
        while (i < text.length && !',]}: \t\n\r'.includes(text[i])) i += 1;
        const raw = text.slice(start, i);
        const kind: JsonKind = raw === 'true' || raw === 'false' ? 'boolean' : raw === 'null' ? 'null' : 'number';
        nodes += 1;
        return {kind, raw, entries: [], items: []};
    };

    const readValue = (depth: number): JsonNode => {
        if (depth > MAX_DEPTH || nodes > MAX_NODES) {
            overflow = true;
            throw new Error('json tree too large');
        }
        skip();
        const c = text[i];
        if (c === '"') return readString();
        if (c === '{') {
            i += 1;
            nodes += 1;
            const entries: JsonEntry[] = [];
            skip();
            if (text[i] === '}') { i += 1; return {kind: 'object', raw: '{}', entries, items: []}; }
            while (i < text.length) {
                skip();
                const key = readString().raw.slice(1, -1);
                skip();
                if (text[i] === ':') i += 1;
                entries.push({key, value: readValue(depth + 1)});
                skip();
                if (text[i] === ',') { i += 1; continue; }
                if (text[i] === '}') { i += 1; }
                break;
            }
            return {kind: 'object', raw: '{}', entries, items: []};
        }
        if (c === '[') {
            i += 1;
            nodes += 1;
            const items: JsonNode[] = [];
            skip();
            if (text[i] === ']') { i += 1; return {kind: 'array', raw: '[]', entries: [], items: []}; }
            while (i < text.length) {
                items.push(readValue(depth + 1));
                skip();
                if (text[i] === ',') { i += 1; continue; }
                if (text[i] === ']') { i += 1; }
                break;
            }
            return {kind: 'array', raw: '[]', entries: [], items};
        }
        return readScalar();
    };

    try {
        const node = readValue(0);
        return overflow ? null : node;
    } catch {
        return null;
    }
}

/** 容器里有多少直接成员，用于折叠态摘要。 */
export function childCount(node: JsonNode): number {
    return node.kind === 'object' ? node.entries.length : node.items.length;
}
