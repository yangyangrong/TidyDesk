<script setup lang="ts">
import {ShieldCheck, WandSparkles} from 'lucide-vue-next';
import {useI18n} from 'vue-i18n';

const {t} = useI18n();
</script>

<template>
  <div class="page-content secondary-page">
    <div class="secondary-title">
      <div>
        <div class="crumb-line">{{ t('about.crumb') }}</div>
        <h1>{{ t('about.title') }}</h1>
        <p>{{ t('about.desc') }}</p>
      </div>
    </div>
    <div class="about-card">
      <div class="about-logo">
        <WandSparkles :size="31"/>
      </div>
      <h2>{{ t('app.name') }}</h2>
      <p>{{ t('about.tagline') }}</p>
      <span>{{ t('about.version', {version: '0.1.0'}) }}</span>
      <div class="about-privacy">
        <ShieldCheck/>
        {{ t('about.privacy') }}
      </div>
    </div>
  </div>
</template>
