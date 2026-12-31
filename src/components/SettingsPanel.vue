<script setup lang="ts">
import {useAppStore} from '../stores/app';
import {
  Check,
  ChevronDown,
  ChevronRight,
  Database,
  Info,
  Keyboard,
  Languages,
  Monitor,
  Moon,
  ShieldCheck,
  Sun,
  WandSparkles
} from 'lucide-vue-next';
import {computed, onBeforeUnmount, onMounted, ref, watch} from 'vue';
import {useI18n} from 'vue-i18n';
import {currentLocale, LOCALES, setLocale} from '../i18n';

const {t} = useI18n();
const s = useAppStore();
const safeDefault = ref(localStorage.getItem('tidydesk-safe-default') !== 'false'),
    keepHistory = ref(localStorage.getItem('tidydesk-keep-history') !== 'false');
watch(safeDefault, v => localStorage.setItem('tidydesk-safe-default', String(v)));
watch(keepHistory, v => localStorage.setItem('tidydesk-keep-history', String(v)));

function theme(v: string) {
  s.theme = v;
  document.documentElement.dataset.theme = v === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : v;
}

const activeTab = ref('general');
const navItems = computed(() => [
  {key: 'general', icon: Languages},
  {key: 'appearance', icon: Monitor},
  {key: 'privacy', icon: ShieldCheck},
  {key: 'data', icon: Database},
  {key: 'shortcuts', icon: Keyboard},
  {key: 'about', icon: Info}
]);

/* ---------- 界面语言 ---------- */
const langOpen = ref(false);
const activeLocale = computed(() => LOCALES.find(l => l.code === currentLocale()) || LOCALES[0]);

function pickLocale(code: string) {
  setLocale(code);
  langOpen.value = false;
}

function onDocClick() {
  langOpen.value = false
}

onMounted(() => document.addEventListener('click', onDocClick));
onBeforeUnmount(() => document.removeEventListener('click', onDocClick));
</script>

<template>
  <div class="settings-layout">
    <nav class="settings-nav">
      <a v-for="item in navItems" :key="item.key" :class="{current:activeTab===item.key}" @click="activeTab=item.key">
        <component :is="item.icon" :size="16"/>
        {{ t(`settings.nav.${item.key}`) }}
      </a>
    </nav>
    <div class="settings-content">
      <template v-if="activeTab==='general'">
        <section class="setting-section">
          <h2>{{ t('settings.general.languageTitle') }}</h2>
          <p>{{ t('settings.general.languageDesc') }}</p>
          <div class="setting-row">
            <span><b>{{ t('settings.general.languageLabel') }}</b><small>{{
                t('settings.general.languageHint')
              }}</small></span>
            <div class="lang-select" @click.stop>
              <button class="lang-trigger" :class="{open:langOpen}" :aria-expanded="langOpen" aria-haspopup="listbox"
                      :aria-label="t('settings.general.languageLabel')" @click="langOpen=!langOpen">
                <Languages :size="14"/>
                <span>{{ activeLocale.native }}</span>
                <ChevronDown :size="13" class="lang-caret"/>
              </button>
              <div v-if="langOpen" class="lang-menu" role="listbox">
                <button v-for="l in LOCALES" :key="l.code" role="option" :aria-selected="l.code===activeLocale.code"
                        :class="{chosen:l.code===activeLocale.code}" @click="pickLocale(l.code)">
                  <span class="lang-native">{{ l.native }}</span>
                  <small>{{ l.hint }}</small>
                  <Check v-if="l.code===activeLocale.code" :size="13" class="lang-check"/>
                </button>
              </div>
            </div>
          </div>
        </section>
      </template>

      <template v-else-if="activeTab==='appearance'">
        <section class="setting-section">
          <h2>{{ t('settings.appearance.themeTitle') }}</h2>
          <p>{{ t('settings.appearance.themeDesc') }}</p>
          <div class="theme-options">
            <button :class="{chosen:s.theme==='light'}" @click="theme('light')">
              <span class="theme-swatch light-swatch"><i></i><i></i><i></i></span>
              <b>
                <Sun :size="15"/>
                {{ t('settings.appearance.light') }}</b>
              <Check v-if="s.theme==='light'" class="theme-check" :size="16"/>
            </button>
            <button :class="{chosen:s.theme==='dark'}" @click="theme('dark')">
              <span class="theme-swatch dark-swatch"><i></i><i></i><i></i></span>
              <b>
                <Moon :size="15"/>
                {{ t('settings.appearance.dark') }}</b>
              <Check v-if="s.theme==='dark'" class="theme-check" :size="16"/>
            </button>
            <button :class="{chosen:s.theme==='system'}" @click="theme('system')">
              <span class="theme-swatch system-swatch"><i></i><i></i><i></i></span>
              <b>
                <Monitor :size="15"/>
                {{ t('settings.appearance.system') }}</b>
              <Check v-if="s.theme==='system'" class="theme-check" :size="16"/>
            </button>
          </div>
        </section>
        <section class="setting-section">
          <h2>{{ t('settings.appearance.fileTitle') }}</h2>
          <p>{{ t('settings.appearance.fileDesc') }}</p>
          <div class="setting-row">
            <span><b>{{ t('settings.appearance.safeDefault') }}</b><small>{{
                t('settings.appearance.safeDefaultDesc')
              }}</small></span>
            <button class="toggle" :class="{on:safeDefault}" :aria-label="t('settings.appearance.safeDefault')"
                    @click="safeDefault=!safeDefault"><i></i></button>
          </div>
          <div class="setting-row">
            <span><b>{{ t('settings.appearance.keepHistory') }}</b><small>{{
                t('settings.appearance.keepHistoryDesc')
              }}</small></span>
            <button class="toggle" :class="{on:keepHistory}" :aria-label="t('settings.appearance.keepHistory')"
                    @click="keepHistory=!keepHistory"><i></i></button>
          </div>
        </section>
      </template>

      <template v-else-if="activeTab==='privacy'">
        <section class="setting-section">
          <h2>{{ t('settings.privacy.title') }}</h2>
          <p>{{ t('settings.privacy.desc') }}</p>
          <div class="privacy-block">
            <ShieldCheck :size="18"/>
            {{ t('settings.privacy.body') }}
          </div>
        </section>
      </template>

      <template v-else-if="activeTab==='data'">
        <section class="setting-section">
          <h2>{{ t('settings.data.title') }}</h2>
          <p>{{ t('settings.data.desc') }}</p>
          <button class="setting-action" @click="s.tasks=[]">
            <span><b>{{ t('settings.data.clear') }}</b><small>{{ t('settings.data.clearDesc') }}</small></span>
            <ChevronRight :size="17"/>
          </button>
        </section>
      </template>

      <section v-else-if="activeTab==='shortcuts'" class="setting-section">
        <h2>{{ t('settings.shortcuts.title') }}</h2>
        <p>{{ t('settings.shortcuts.desc') }}</p>
        <div class="setting-row">
          <span><b>{{ t('settings.shortcuts.search') }}</b><small>{{
              t('settings.shortcuts.searchDesc')
            }}</small></span>
          <kbd class="setting-kbd">⌘ K</kbd>
        </div>
        <div class="setting-row">
          <span><b>{{ t('settings.shortcuts.open') }}</b><small>{{ t('settings.shortcuts.openDesc') }}</small></span>
          <kbd class="setting-kbd">⌘ ,</kbd>
        </div>
        <div class="setting-row">
          <span><b>{{ t('settings.shortcuts.close') }}</b><small>{{ t('settings.shortcuts.closeDesc') }}</small></span>
          <kbd class="setting-kbd">ESC</kbd>
        </div>
      </section>

      <template v-else-if="activeTab==='about'">
        <div class="about-card">
          <div class="about-logo">
            <WandSparkles :size="31"/>
          </div>
          <h2>{{ t('app.name') }}</h2>
          <p>{{ t('settings.about.tagline') }}</p>
          <span>{{ t('settings.about.version', {version: '0.1.0'}) }}</span>
          <div class="about-privacy">
            <ShieldCheck/>
            {{ t('settings.about.privacy') }}
          </div>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.settings-nav a {
  cursor: pointer
}

.settings-nav a:hover {
  color: var(--accent)
}

.setting-kbd {
  border: 1px solid var(--line);
  background: var(--canvas);
  border-radius: 6px;
  padding: 4px 9px;
  font-size: var(--fs-sm);
  color: var(--muted)
}

.privacy-block {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 16px 18px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  color: var(--status-success-fg);
  font-size: var(--fs-md);
  line-height: 1.6
}

.settings-content .about-card {
  width: auto;
  margin: 0;
  padding: 0;
  background: transparent;
  border: 0;
  border-radius: 0;
  box-shadow: none
}

/* 语言下拉 */
.lang-select {
  position: relative;
  flex: 0 0 auto
}

.lang-trigger {
  height: 32px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--surface);
  color: var(--ink);
  font-size: var(--fs-sm);
  cursor: pointer
}

.lang-trigger:hover {
  border-color: var(--line-brand)
}

.lang-trigger.open {
  border-color: var(--accent);
  box-shadow: var(--shadow-focus)
}

.lang-caret {
  color: var(--muted);
  transition: transform .15s
}

.lang-trigger.open .lang-caret {
  transform: rotate(180deg)
}

.lang-menu {
  position: absolute;
  right: 0;
  top: calc(100% + 5px);
  z-index: 30;
  min-width: 188px;
  padding: 4px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
  box-shadow: var(--shadow-card)
}

.lang-menu button {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  height: 34px;
  padding: 0 10px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--ink);
  font-size: var(--fs-sm);
  cursor: pointer;
  text-align: left
}

.lang-menu button:hover {
  background: var(--canvas)
}

.lang-menu button.chosen {
  color: var(--accent)
}

.lang-native {
  flex: 0 0 auto
}

.lang-menu small {
  margin-left: auto;
  font-size: var(--fs-xs);
  color: var(--muted);
  white-space: nowrap
}

.lang-check {
  flex: 0 0 auto
}
</style>
