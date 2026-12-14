<script setup lang="ts">
import {computed} from 'vue';
import {useRoute, useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {useAppStore} from '../stores/app';
import {ArrowLeft, Sparkles} from 'lucide-vue-next';

const route = useRoute(), router = useRouter();
const {t} = useI18n();
const store = useAppStore();
const tool = computed(() => store.tools.find(x => x.id === route.params.id));
</script>

<template>
  <div class="page-content coming-page">
    <div class="coming-card">
      <div class="coming-icon">
        <Sparkles :size="27"/>
      </div>
      <span>{{ t('coming.badge') }}</span>
      <h1>{{ tool?.name || t('coming.fallbackName') }}</h1>
      <p>{{ tool?.description || t('coming.fallbackDesc') }}</p>
      <button @click="router.push('/')">
        <ArrowLeft :size="15"/>
        {{ t('coming.back') }}
      </button>
    </div>
  </div>
</template>
