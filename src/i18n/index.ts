import { createI18n } from 'vue-i18n';
import zhCN from './zh-CN';
import enUS from './en-US';

/** 可选语言。新增语言：这里加一项 + 补一个字典文件，其它代码不用改。 */
export interface LocaleOption {
  /** BCP 47 语言标记，同时作为字典 key 与 localStorage 存储值 */
  code: string;
  /** 该语言自己的写法，用于语言选择器 */
  native: string;
  /** 给另一种语言的使用者看的说明 */
  hint: string;
}

export const LOCALES: LocaleOption[] = [
  { code: 'zh-CN', native: '简体中文', hint: 'Chinese (Simplified)' },
  { code: 'en-US', native: 'English', hint: 'English (United States)' }
];

export const DEFAULT_LOCALE = 'zh-CN';
export const LOCALE_STORAGE_KEY = 'tidydesk-locale';

const messages = { 'zh-CN': zhCN, 'en-US': enUS };

export function readStoredLocale(): string {
  try {
    const saved = localStorage.getItem(LOCALE_STORAGE_KEY);
    if (saved && LOCALES.some(l => l.code === saved)) return saved;
  } catch {
    /* localStorage 不可用时退回默认语言 */
  }
  return DEFAULT_LOCALE;
}

export const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: readStoredLocale(),
  fallbackLocale: DEFAULT_LOCALE,
  messages
});

/** 在组件外（如 toolsCatalog 的 getter）取文案用；读取 locale 时自带响应式依赖。 */
export function t(key: string, named?: Record<string, unknown>): string {
  return (i18n.global as any).t(key, named);
}

export function currentLocale(): string {
  return (i18n.global as any).locale.value as string;
}

/**
 * 带显式响应式依赖的取词：在 computed / getter 里使用时，
 * 会订阅 locale 变化，语言切换后自动重算（t() 本身不保证触发 track）。
 */
export function tx(key: string, named?: Record<string, unknown>): string {
  void (i18n.global as any).locale.value;
  return t(key, named);
}

/** 把语言同步到 <html lang>、窗口标题与任务栏标题。 */
export function applyLocale(code: string): void {
  document.documentElement.lang = code === 'en-US' ? 'en' : 'zh-CN';
  const title = t('app.windowTitle');
  document.title = title;
  if ('__TAURI_INTERNALS__' in window) {
    import('@tauri-apps/api/window')
      .then(m => m.getCurrentWindow().setTitle(title))
      .catch(() => {});
  }
}

export function setLocale(code: string): void {
  if (!LOCALES.some(l => l.code === code)) return;
  (i18n.global as any).locale.value = code;
  try {
    localStorage.setItem(LOCALE_STORAGE_KEY, code);
  } catch {
    /* 忽略写入失败，语言在本次会话内仍然生效 */
  }
  applyLocale(code);
}

/** 旧任务记录里的中文状态 → 当前语言文案；新记录请直接用 TaskStatus。 */
export function statusLabel(status: string): string {
  const map: Record<string, string> = {
    已完成: 'done',
    部分失败: 'partial',
    已取消: 'cancelled',
    处理中: 'running',
    succeeded: 'done', partial: 'partial', cancelled: 'cancelled', running: 'running', pending: 'running', failed: 'partial'
  };
  return t(`status.${map[status] || 'done'}`);
}
