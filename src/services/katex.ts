/**
 * KaTeX 公式渲染入口。
 *
 * - 按需加载：只有文档里真的出现公式时才把 katex 和其样式拉进来，不拖慢普通文档。
 * - 本地依赖：桌面端离线可用，不走 CDN。
 * - 不信任公式内容：strict/trust 保持默认关闭，渲染失败给可读提示而不是异常。
 */

type KatexModule = typeof import('katex');

let loading: Promise<KatexModule> | null = null;

async function loadKatex(): Promise<KatexModule> {
  if (!loading) {
    loading = Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([mod]) => mod);
  }
  return loading;
}

function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, ch => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'}[ch] || ch));
}

/** 把一段 TeX 渲染成 HTML；失败时返回可读错误，绝不把异常抛回编辑流程。 */
export async function renderMath(tex: string, displayMode: boolean): Promise<string> {
  const source = tex.replace(/\u200b/g, '').trim();
  if (!source) return `<span class="md-math-error">空公式</span>`;
  try {
    const katex = (await loadKatex()).default;
    return katex.renderToString(source, {
      displayMode,
      throwOnError: false,
      strict: false,
      output: 'html',
      macros: {},
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return `<span class="md-math-error">${escapeHtml(message)}</span>`;
  }
}
