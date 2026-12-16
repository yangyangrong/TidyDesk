/**
 * Markdown 工作台共享类型：文档会话、编辑器桥接、查找替换与平台集成共用。
 */

export type EditorMode = 'wysiwyg' | 'source';

export type InlineKind = 'bold' | 'italic' | 'strike' | 'mark' | 'code';

export type ListKind = 'ul' | 'ol' | 'task';

/** 编辑器（可视化 / 源码）抛给页面层的通用命令，两种模式保持一致。 */
export type EditorCommand = 'save' | 'save-as' | 'open' | 'new' | 'focus' | 'find';

export type SaveState = 'draft' | 'saved' | 'pending' | 'saving' | 'failed';

export interface MarkdownDoc {
  path: string;
  name: string;
  content: string;
  bytes: number;
  modified: string | null;
}

export interface SavedMarkdown {
  path: string;
  name: string;
  bytes: number;
}

export interface SavedImage {
  relPath: string;
  absPath: string;
  bytes: number;
}

export interface FileStamp {
  modifiedMs: number;
  size: number;
  modified: string;
}

export interface RecentDoc {
  path: string;
  name: string;
  openedAt: number;
}

export interface FindInfo {
  current: number;
  total: number;
}

/** 页面层统一动作名：原生菜单、右键菜单、快捷键都落到这一套动作上。 */
export type EditorAction =
  | 'new'
  | 'open'
  | 'save'
  | 'save-as'
  | 'export-html'
  | 'export-pdf'
  | 'find'
  | 'prefs'
  | 'undo'
  | 'redo'
  | 'cut'
  | 'copy'
  | 'paste'
  | 'bold'
  | 'italic'
  | 'strike'
  | 'mark'
  | 'code'
  | 'link'
  | 'quote'
  | 'ul'
  | 'ol'
  | 'task'
  | 'table'
  | 'code-block'
  | 'hr'
  | 'toggle-mode'
  | 'toggle-focus'
  | 'toggle-outline'
  | 'h1'
  | 'h2'
  | 'h3'
  | 'h4'
  | 'h5'
  | 'h6';
