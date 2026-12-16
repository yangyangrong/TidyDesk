<script setup lang="ts">
/**
 * 编辑器偏好抽屉：主题模板（内置 + 导入 JSON 社区主题）、排版、代码块与保存、扩展开关。
 * 直接读写全局 mdPrefs（useMdThemes 持久化到 localStorage），不依赖页面层状态。
 */
import {computed, ref} from 'vue';
import {Check, RotateCcw, SlidersHorizontal, Upload, X} from 'lucide-vue-next';
import {
  addCustomTheme,
  allThemes,
  currentTheme,
  mdAppDark,
  mdPrefs,
  removeCustomTheme,
  resetMdPrefs,
  type MdThemeDef,
} from '../../services/mdThemes';

const emit = defineEmits<{
  close: [];
  notify: [message: string, ms?: number];
}>();

const themeFileInput = ref<HTMLInputElement | null>(null);
const themes = computed(() => allThemes());

function themePalette(theme: MdThemeDef) {
  return theme.auto && mdAppDark.value && theme.dark ? theme.dark : theme.light;
}

function isDarkTheme(theme: MdThemeDef): boolean {
  const hex = themePalette(theme).canvas.replace('#', '');
  if (!/^[0-9a-f]{6}$/i.test(hex)) return false;
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  return r * 0.299 + g * 0.587 + b * 0.114 < 128;
}

function themeCardStyle(theme: MdThemeDef) {
  const p = themePalette(theme);
  return {background: p.canvas, color: p.ink, borderColor: p.line};
}

function themeDotStyle(theme: MdThemeDef) {
  return {background: themePalette(theme).brand};
}

async function onThemeFile(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  try {
    const text = await file.text();
    const theme = addCustomTheme(text);
    emit('notify', `已导入并应用主题「${theme.name}」`, 3200);
  } catch (e) {
    emit('notify', '导入主题失败：' + (e instanceof Error ? e.message : String(e)), 6000);
  }
}

function dropCustomTheme(id: string) {
  removeCustomTheme(id);
  emit('notify', '已移除自定义主题', 2500);
}

function restorePrefs() {
  resetMdPrefs();
  emit('notify', '已恢复默认编辑器偏好', 2500);
}
</script>

<template>
  <aside class="md-prefs" data-prefs-panel>
    <header class="md-prefs-head">
      <b><SlidersHorizontal :size="15"/>编辑器偏好</b>
      <span class="md-prefs-actions">
        <button type="button" title="恢复默认（保留已导入主题）" @click="restorePrefs"><RotateCcw :size="13"/></button>
        <button type="button" title="关闭（Esc）" @click="emit('close')"><X :size="14"/></button>
      </span>
    </header>
    <div class="md-prefs-body">
      <section class="md-pref-group">
        <h4>主题模板</h4>
        <div class="md-theme-grid">
          <button
            v-for="theme in themes"
            :key="theme.id"
            type="button"
            class="md-theme-card"
            :class="{on: mdPrefs.themeId === theme.id}"
            :style="themeCardStyle(theme)"
            @click="mdPrefs.themeId = theme.id">
            <span class="md-theme-dot" :style="themeDotStyle(theme)"></span>
            <span class="md-theme-name">{{ theme.name }}</span>
            <small>{{ theme.auto ? '自动' : (isDarkTheme(theme) ? '深色' : '浅色') }}</small>
            <span v-if="theme.custom" class="md-theme-del" title="移除该主题" @click.stop="dropCustomTheme(theme.id)"><X :size="11"/></span>
            <Check v-if="mdPrefs.themeId === theme.id" class="md-theme-check" :size="13"/>
          </button>
        </div>
        <div class="md-pref-row">
          <span>导入社区主题（JSON）</span>
          <button type="button" class="md-pref-btn" @click="themeFileInput?.click()"><Upload :size="12"/>选择文件</button>
          <input ref="themeFileInput" type="file" accept=".json,application/json" hidden @change="onThemeFile"/>
        </div>
        <p class="md-pref-tip">主题 JSON 含 name，可选 dark，配色 vars（canvas、surface、ink、muted、line、brand、fenceBg、kw 等）；也支持 light / dark 两套与可选 css 追加样式。</p>
      </section>

      <section class="md-pref-group">
        <h4>排版</h4>
        <label class="md-pref-field">
          <span>正文字体</span>
          <select v-model="mdPrefs.fontKey">
            <option value="sans">无衬线（默认）</option>
            <option value="source">思源黑体 / 苹方</option>
            <option value="serif">衬线（宋体）</option>
            <option value="mono">等宽</option>
            <option value="custom">自定义…</option>
          </select>
        </label>
        <label v-if="mdPrefs.fontKey === 'custom'" class="md-pref-field">
          <span>字体栈</span>
          <input v-model="mdPrefs.fontCustom" type="text" placeholder="'LXGW WenKai', serif" spellcheck="false"/>
        </label>
        <label class="md-pref-field">
          <span>字号 <em>{{ mdPrefs.fontSize }}px</em></span>
          <input v-model.number="mdPrefs.fontSize" type="range" min="12" max="22" step="1"/>
        </label>
        <label class="md-pref-field">
          <span>行高 <em>{{ mdPrefs.lineHeight.toFixed(2) }}</em></span>
          <input v-model.number="mdPrefs.lineHeight" type="range" min="1.4" max="2.4" step="0.05"/>
        </label>
        <label class="md-pref-field">
          <span>正文行宽 <em>{{ mdPrefs.width }}px</em></span>
          <input v-model.number="mdPrefs.width" type="range" min="560" max="1200" step="20"/>
        </label>
        <label class="md-pref-field">
          <span>左右边距 <em>{{ mdPrefs.paddingX }}px</em></span>
          <input v-model.number="mdPrefs.paddingX" type="range" min="12" max="80" step="2"/>
        </label>
        <label class="md-pref-field">
          <span>正文缩放 <em>{{ Math.round((mdPrefs.zoom ?? 1) * 100) }}%</em></span>
          <input v-model.number="mdPrefs.zoom" type="range" min="0.8" max="1.5" step="0.05"/>
        </label>
      </section>

      <section class="md-pref-group">
        <h4>代码块与保存</h4>
        <label class="md-pref-field">
          <span>代码块样式</span>
          <select v-model="mdPrefs.codeStyle">
            <option value="auto">跟随主题</option>
            <option value="light">浅色</option>
            <option value="dark">深色</option>
          </select>
        </label>
        <label class="md-pref-field">
          <span>自动保存间隔 <em>{{ mdPrefs.autoSaveSec > 0 ? `${mdPrefs.autoSaveSec} 秒` : '已关闭' }}</em></span>
          <input v-model.number="mdPrefs.autoSaveSec" type="range" min="0" max="10" step="0.5"/>
        </label>
        <label class="md-pref-check">
          <input v-model="mdPrefs.spellcheck" type="checkbox"/>
          <span>源码模式拼写检查</span>
        </label>
        <p class="md-pref-tip">自动保存只作用于已经保存过路径的文件；设为 0 后只保留手动 ⌘S。</p>
      </section>

      <section class="md-pref-group">
        <h4>Markdown 扩展</h4>
        <label class="md-pref-check">
          <input v-model="mdPrefs.ext.mermaid" type="checkbox"/>
          <span>Mermaid 图表（mermaid 围栏）</span>
        </label>
        <label class="md-pref-check">
          <input v-model="mdPrefs.ext.math" type="checkbox"/>
          <span>KaTeX 数学公式（行内与块公式）</span>
        </label>
        <label class="md-pref-check">
          <input v-model="mdPrefs.ext.footnotes" type="checkbox"/>
          <span>脚注（[^id]）</span>
        </label>
        <label class="md-pref-check">
          <input v-model="mdPrefs.ext.highlight" type="checkbox"/>
          <span>高亮（==文字==）</span>
        </label>
        <p class="md-pref-tip">关闭后对应语法按原文显示，不改动文件内容。</p>
      </section>
    </div>
  </aside>
</template>
