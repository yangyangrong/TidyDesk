/**
 * 文档内图片解析：把 Markdown 里的图片地址解析成可显示的本地 data URL。
 *
 * 支持三类写法（与编辑器偏好、平台集成一致）：
 * - 相对路径：按文档所在目录解析（`assets/x.png`、`../pic/x.png`）
 * - 绝对路径：`/Users/.../x.png`、`C:\...\x.png`
 * - file URL：`file:///...`（含 Windows `file:///C:/...` 与百分号编码）
 */
import {invoke} from '@tauri-apps/api/core';
import type {Ref} from 'vue';

export function dirOf(path: string): string {
  const index = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return index > 0 ? path.slice(0, index) : '';
}

/**
 * 图片地址 → 本地绝对路径：
 * - `file:///...` 解成文件路径；
 * - 已是绝对路径直接用，不要求与文档同目录；
 * - 其余按文档所在目录解析相对路径。
 */
export function resolveLocalImagePath(rel: string, filePath: string): string | null {
  let raw = rel.trim();
  if (!raw) return null;
  if (/^file:\/\//i.test(raw)) {
    try {
      const parsed = new URL(raw);
      raw = decodeURIComponent(parsed.pathname || '');
      if (parsed.host && parsed.host !== 'localhost') raw = `//${parsed.host}${raw}`;
      if (/^\/[A-Za-z]:[\\/]/.test(raw)) raw = raw.slice(1);
    } catch {
      return null;
    }
    if (!raw) return null;
  }
  if (raw.startsWith('/') || /^[A-Za-z]:[\\/]/.test(raw) || raw.startsWith('\\\\')) return raw;
  const base = filePath ? dirOf(filePath) : '';
  if (!base) return null;
  return `${base}/${raw.replace(/^\.\//, '')}`;
}

export function useMarkdownImages(filePath: Ref<string>) {
  const imageCache = new Map<string, string>();

  function resolvePath(rel: string): string | null {
    return resolveLocalImagePath(rel, filePath.value);
  }

  async function resolveImage(rel: string): Promise<string | null> {
    const abs = resolvePath(rel);
    if (!abs) return null;
    const cached = imageCache.get(abs);
    if (cached) return cached;
    try {
      const url = await invoke<string>('read_image_data_url', {path: abs});
      imageCache.set(abs, url);
      return url;
    } catch {
      return null;
    }
  }

  function clearImageCache() {
    imageCache.clear();
  }

  return {resolveImage, resolvePath, clearImageCache};
}
