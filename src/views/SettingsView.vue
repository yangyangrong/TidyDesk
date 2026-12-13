<script setup lang="ts">
import {useAppStore} from '../stores/app';
import {Sun,Moon,Monitor,ShieldCheck,Database,Keyboard,ChevronRight,Check,Info,WandSparkles} from 'lucide-vue-next';
import {ref,watch} from 'vue';
const s=useAppStore();
const safeDefault=ref(localStorage.getItem('tidydesk-safe-default')!=='false'),
      keepHistory=ref(localStorage.getItem('tidydesk-keep-history')!=='false');
watch(safeDefault,v=>localStorage.setItem('tidydesk-safe-default',String(v)));
watch(keepHistory,v=>localStorage.setItem('tidydesk-keep-history',String(v)));
function theme(v:string){s.theme=v;document.documentElement.dataset.theme=v==='system'?(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'):v}
const activeTab=ref('外观');
const navItems=[{name:'外观',icon:Monitor},{name:'隐私与安全',icon:ShieldCheck},{name:'数据与记录',icon:Database},{name:'快捷键',icon:Keyboard},{name:'关于 TidyDesk',icon:Info}];
</script>

<template>
<div class="page-content secondary-page">
  <div class="secondary-title">
    <div>
      <div class="crumb-line">偏好设置</div>
      <h1>设置</h1>
      <p>让 TidyDesk 更贴合你的工作习惯</p>
    </div>
  </div>
  <div class="settings-layout">
    <nav class="settings-nav">
      <a v-for="item in navItems" :key="item.name" :class="{current:activeTab===item.name}" @click="activeTab=item.name"><component :is="item.icon" :size="16"/> {{item.name}}</a>
    </nav>
    <div class="settings-content">
      <template v-if="activeTab==='外观'">
        <section class="setting-section">
          <h2>主题外观</h2>
          <p>选择应用的显示主题</p>
          <div class="theme-options">
            <button :class="{chosen:s.theme==='light'}" @click="theme('light')"><span class="theme-swatch light-swatch"><i></i><i></i><i></i></span><b><Sun :size="15"/>浅色</b><Check v-if="s.theme==='light'" class="theme-check" :size="16"/></button>
            <button :class="{chosen:s.theme==='dark'}" @click="theme('dark')"><span class="theme-swatch dark-swatch"><i></i><i></i><i></i></span><b><Moon :size="15"/>深色</b><Check v-if="s.theme==='dark'" class="theme-check" :size="16"/></button>
            <button :class="{chosen:s.theme==='system'}" @click="theme('system')"><span class="theme-swatch system-swatch"><i></i><i></i><i></i></span><b><Monitor :size="15"/>跟随系统</b><Check v-if="s.theme==='system'" class="theme-check" :size="16"/></button>
          </div>
        </section>
        <section class="setting-section">
          <h2>文件处理</h2>
          <p>批量操作时的默认行为</p>
          <div class="setting-row">
            <span><b>默认输出到新文件夹</b><small>保留原文件，避免误覆盖</small></span>
            <button class="toggle" :class="{on:safeDefault}" aria-label="默认输出到新文件夹" @click="safeDefault=!safeDefault"><i></i></button>
          </div>
          <div class="setting-row">
            <span><b>完成后保留任务记录</b><small>任务记录仅保存文件名、状态和输出位置</small></span>
            <button class="toggle" :class="{on:keepHistory}" aria-label="保留任务记录" @click="keepHistory=!keepHistory"><i></i></button>
          </div>
        </section>
      </template>

      <template v-else-if="activeTab==='隐私与安全'">
        <section class="setting-section">
          <h2>隐私与安全</h2>
          <p>你的文件始终留在本地</p>
          <div class="privacy-block"><ShieldCheck :size="18"/> TidyDesk 默认在本机处理文件，不会上传你的文件内容。</div>
        </section>
      </template>

      <template v-else-if="activeTab==='数据与记录'">
        <section class="setting-section">
          <h2>本地数据</h2>
          <p>应用偏好和任务记录保存在此设备</p>
          <button class="setting-action" @click="s.tasks=[]">
            <span><b>清除任务记录</b><small>删除本机保存的历史记录</small></span>
            <ChevronRight :size="17"/>
          </button>
        </section>
      </template>

      <section v-else-if="activeTab==='快捷键'" class="setting-section">
        <h2>快捷键</h2>
        <p>常用操作的键盘快捷方式</p>
        <div class="setting-row"><span><b>搜索工具</b><small>快速打开任意工具</small></span><kbd class="setting-kbd">⌘ K</kbd></div>
        <div class="setting-row"><span><b>关闭弹窗</b><small>关闭搜索或对话框</small></span><kbd class="setting-kbd">ESC</kbd></div>
      </section>

      <template v-else-if="activeTab==='关于 TidyDesk'">
        <div class="about-card">
          <div class="about-logo"><WandSparkles :size="31"/></div>
          <h2>TidyDesk</h2>
          <p>轻办公工具箱 · 本地优先的桌面效率工具</p>
          <span>版本 0.1.0 · 个人版</span>
          <div class="about-privacy"><ShieldCheck/>文件在本地处理，安心又简单</div>
        </div>
      </template>
    </div>
  </div>
</div>
</template>
<style scoped>
.settings-nav a{cursor:pointer}
.settings-nav a:hover{color:#4179d1}
.setting-kbd{border:1px solid var(--line);background:var(--canvas);border-radius:5px;padding:3px 7px;font-size:11px;color:var(--muted)}
.privacy-block{display:flex;align-items:center;gap:9px;padding:14px 16px;border:1px solid var(--line);border-radius:10px;background:var(--surface);color:#67a07e;font-size:11px}
.settings-content .about-card{width:auto;margin:0;padding:0;background:transparent;border:0;border-radius:0;box-shadow:none}
</style>
