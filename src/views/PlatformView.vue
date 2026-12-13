<script setup lang="ts">
import { computed } from 'vue';
import { useRoute } from 'vue-router';
import { Workflow, Wrench, Puzzle, Sparkles } from 'lucide-vue-next';
const route = useRoute();
const content = computed(() => ({
  workflows: { title: '自动化工作流', desc: '把多个工具按固定顺序组合，逐步自动化重复工作。', detail: '工作流编辑器将在工具注册与任务执行接口稳定后开放。', icon: Workflow },
  'my-tools': { title: '我的工具', desc: '管理通过可视化配置、脚本或导入创建的个人工具。', detail: '工具创建入口会沿用统一工具契约和任务执行适配器。', icon: Wrench },
  extensions: { title: '扩展中心', desc: '查看和管理经过审核的官方扩展。', detail: '当前仅提供结构预留；安全审核与权限隔离完成前不开放第三方代码安装。', icon: Puzzle }
}[String(route.name)] || { title: 'TidyDesk', desc: '', detail: '', icon: Sparkles }));
</script>
<template><div class="page-content secondary-page"><div class="platform-landing"><span><component :is="content.icon" :size="25"/></span><small>平台模块</small><h1>{{ content.title }}</h1><p>{{ content.desc }}</p><div>{{ content.detail }}</div></div></div></template>
