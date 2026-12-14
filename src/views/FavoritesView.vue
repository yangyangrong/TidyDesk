<script setup lang="ts">
import {useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {Star} from 'lucide-vue-next';

const {t} = useI18n();
const router = useRouter();
</script>

<template>
  <div class="page-content secondary-page">
    <div class="secondary-title">
      <div>
        <div class="crumb-line"><span>{{ t('nav.toolbox') }}</span></div>
        <h1>{{ t('favorites.title') }}</h1>
        <p>{{ t('favorites.desc') }}</p>
      </div>
    </div>
    <div class="history-card">
      <div class="history-empty">
        <div>
          <Star :size="25"/>
        </div>
        <b>{{ t('favorites.empty') }}</b>
        <p>{{ t('favorites.emptyDesc') }}</p>
        <button class="outline-btn" @click="router.push('/tools')">{{ t('favorites.go') }}</button>
      </div>
    </div>
  </div>
</template>
