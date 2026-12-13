<script setup lang="ts">
import {useRoute,useRouter} from 'vue-router';import {toolsCatalog} from '../stores/app';import {ArrowLeft,Sparkles} from 'lucide-vue-next';const route=useRoute(),router=useRouter();const tool=toolsCatalog.find(t=>t.id===route.params.id)
</script>

<template><div class="page-content coming-page"><div class="coming-card"><div class="coming-icon"><Sparkles :size="27"/></div><span>工具规划中</span><h1>{{tool?.name||'更多工具'}}</h1><p>{{tool?.description||'更多实用工具即将推出。'}}</p><button @click="router.push('/')"><ArrowLeft :size="15"/> 返回工作台</button></div></div></template>
