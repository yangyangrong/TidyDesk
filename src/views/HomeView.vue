<script setup lang="ts">
import {computed} from 'vue';
import {useAppStore} from '../stores/app';
import {useRouter} from 'vue-router';
import {useI18n} from 'vue-i18n';
import {
  ArrowRight,
  ArrowUpRight,
  CheckCircle2,
  ChevronRight,
  Clock3,
  Files,
  FileText,
  Image,
  ShieldCheck,
  Sparkles,
  Table2,
  Type
} from 'lucide-vue-next';
import {statusLabel} from '../i18n';

const store = useAppStore(), router = useRouter();
const {t} = useI18n();
const icon: any = {Files, Image, FileText, Table2, Type};

function open(id: string) {
  store.openTool(id);
  router.push(store.page === 'tool' ? `/tool/${id}` : `/coming/${id}`)
}

const popular = computed(() => ['rename', 'image-compress', 'pdf-merge', 'excel-merge', 'text-dedupe', 'duplicates'].map(id => store.tools.find(x => x.id === id)).filter((tool): tool is NonNullable<typeof tool> => Boolean(tool)));
</script>

<template>
  <div class="page-content home-page">
    <section class="hero-banner">
      <div class="hero-copy">
        <div class="eyebrow">
          <Sparkles :size="14"/>
          {{ t('home.eyebrow') }}
        </div>
        <h1>{{ t('home.heroTitle1') }}<br><span>{{ t('home.heroTitle2') }}</span></h1>
        <p>{{ t('home.heroDesc') }}</p>
        <button class="hero-button" @click="open('rename')">{{ t('home.getStarted') }}
          <ArrowRight :size="16"/>
        </button>
        <div class="hero-trust"><span><CheckCircle2 :size="14"/> {{
            t('home.trustLocal')
          }}</span><i></i><span>{{ t('home.trustNoUpload') }}</span></div>
      </div>
      <div class="hero-art">
        <div class="sun-disc"></div>
        <div class="art-cloud cloud-a"></div>
        <div class="art-cloud cloud-b"></div>
        <div class="back-folder"></div>
        <div class="paper paper-a">
          <div></div>
          <div></div>
          <div></div>
        </div>
        <div class="paper paper-b">
          <div></div>
          <div></div>
          <div></div>
        </div>
        <div class="front-folder">
          <div class="folder-tab"></div>
          <div class="folder-shine"></div>
          <div class="folder-star">✦</div>
        </div>
        <div class="art-orbit orbit-a"></div>
        <div class="art-orbit orbit-b"></div>
        <div class="spark s1">✦</div>
        <div class="spark s2">✧</div>
      </div>
      <div class="hero-label"><span></span> {{ t('home.artLabel') }}</div>
    </section>

    <div class="section-heading">
      <div><h2>{{ t('home.popular') }}</h2>
        <p>{{ t('home.popularDesc') }}</p></div>
      <button class="text-link" @click="store.expanded='file'">{{ t('home.viewAll') }}
        <ArrowUpRight :size="15"/>
      </button>
    </div>
    <div class="tool-grid">
      <button v-for="(tool,i) in popular" :key="tool.id" class="tool-card" @click="open(tool.id)">
        <div class="tool-icon" :class="'icon-'+i">
          <component :is="icon[tool.icon]||Files" :size="21" :stroke-width="1.8"/>
        </div>
        <div class="tool-meta"><b>{{ tool.name }}</b><small>{{ tool.description }}</small></div>
        <ArrowUpRight class="tool-arrow" :size="16"/>
      </button>
    </div>

    <section class="home-lower">
      <div class="recent-panel">
        <div class="panel-heading">
          <div><h3>{{ t('home.recent') }}</h3>
            <p>{{ t('home.recentDesc') }}</p></div>
          <button class="text-link" @click="router.push('/tasks')">{{ t('home.allRecords') }}
            <ChevronRight :size="14"/>
          </button>
        </div>
        <div v-if="!store.tasks.length" class="empty-recent">
          <div class="empty-icon">
            <Clock3 :size="19"/>
          </div>
          <div><b>{{ t('home.emptyRecent') }}</b><small>{{ t('home.emptyRecentDesc') }}</small></div>
          <button @click="open('rename')">{{ t('home.tryRename') }}
            <ArrowRight :size="14"/>
          </button>
        </div>
        <div v-else class="recent-list">
          <button v-for="task in store.tasks.slice(0,3)" :key="task.id" class="recent-row"
                  @click="router.push('/tasks')">
            <span class="recent-task-icon"><Files :size="17"/></span>
            <span class="recent-info">
              <b>{{ store.tools.find(tool => tool.id === task.toolId)?.name || task.toolId }}</b>
              <small>{{ new Date(task.createdAt).toLocaleString() }} · {{
                  t('common.filesCount', {n: task.total})
                }}</small>
            </span>
            <span class="task-state" :class="task.failed ? 'partial' : ''"><CheckCircle2
                :size="14"/>{{ statusLabel(task.status) }}</span>
            <ChevronRight :size="15" class="recent-chevron"/>
          </button>
        </div>
      </div>
      <div class="local-card">
        <div class="local-card-icon">
          <ShieldCheck/>
        </div>
        <div class="local-chip">{{ t('home.privacyChip') }}</div>
        <h3>{{ t('home.privacyTitle1') }}<br>{{ t('home.privacyTitle2') }}</h3>
        <p>{{ t('home.privacyDesc') }}</p>
        <div class="local-card-bottom">
          <span><i></i> {{ t('home.localRun') }}</span>
          <ShieldCheck :size="19"/>
        </div>
      </div>
    </section>

    <div class="footer-note">{{ t('home.footer') }} <span>·</span> {{ t('home.footerNote') }}</div>
  </div>
</template>
