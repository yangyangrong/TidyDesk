<script setup lang="ts">
import {onBeforeUnmount, onMounted} from 'vue';
import {useI18n} from 'vue-i18n';
import {X} from 'lucide-vue-next';
import SettingsPanel from './SettingsPanel.vue';

const props = defineProps<{ open: boolean }>(), emit = defineEmits<{ (e: 'close'): void }>();
const {t} = useI18n();

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && props.open) {
    e.preventDefault();
    emit('close')
  }
}

onMounted(() => window.addEventListener('keydown', onKey));
onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="settings-shade" @click.self="emit('close')">
      <div class="settings-dialog" role="dialog" aria-modal="true" :aria-label="t('settings.title')">
        <header class="settings-dialog-head">
          <b>{{ t('settings.title') }}</b>
          <button class="dialog-close" :title="t('common.close')" :aria-label="t('common.close')"
                  @click="emit('close')">
            <X :size="16"/>
          </button>
        </header>
        <SettingsPanel/>
      </div>
    </div>
  </Teleport>
</template>
