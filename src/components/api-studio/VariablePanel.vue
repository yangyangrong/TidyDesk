<script setup lang="ts">
import {computed, ref, watch} from 'vue';
import {Braces, Eye, EyeOff, Globe2, Layers, Plus, Trash2, X} from 'lucide-vue-next';
import type {ApiCollection, ApiVariable, ApiVarScope} from '../../types/apiStudio';
import * as api from '../../services/apiStudio';

const props = defineProps<{variables: ApiVariable[]; collections: ApiCollection[]}>();
const emit = defineEmits<{(e: 'changed'): void; (e: 'close'): void}>();

const scope = ref<ApiVarScope | 'all'>('global');
const scopeId = ref('');
const key = ref('');
const value = ref('');
const isSecret = ref(false);
const revealed = ref<Set<string>>(new Set());

watch(scope, () => { scopeId.value = ''; });

const list = computed(() => {
    if (scope.value === 'all') return props.variables;
    if (scope.value === 'global') return props.variables.filter(v => v.scopeType === 'global');
    return props.variables.filter(v => v.scopeType === scope.value && v.scopeId === scopeId.value);
});
const scopeLabel = computed(() => ({
    global: '全局变量', collection: '集合变量', environment: '环境变量', local: '临时变量', all: '全部变量',
}[scope.value]));

function effectiveScopeId(): string {
    if (scope.value === 'global') return '';
    if (scope.value === 'collection') return scopeId.value;
    return '';
}

async function addVariable() {
    if (!key.value.trim()) return;
    const s = scope.value;
    if (s !== 'global' && s !== 'collection' && s !== 'environment') {
        alert('请选择具体作用域后再添加变量');
        return;
    }
    if ((s === 'collection' || s === 'environment') && !scopeId.value) {
        alert('请先选择所属集合/环境');
        return;
    }
    try {
        await api.createVariable(s, effectiveScopeId(), key.value.trim(), value.value, isSecret.value);
        key.value = ''; value.value = ''; isSecret.value = false;
        emit('changed');
    } catch (e) { alert('添加变量失败：' + String(e)); }
}
async function removeVariable(v: ApiVariable) {
    try { await api.deleteVariable(v.id); emit('changed'); }
    catch (e) { alert('删除变量失败：' + String(e)); }
}
function toggleReveal(id: string) {
    const next = new Set(revealed.value);
    if (next.has(id)) next.delete(id); else next.add(id);
    revealed.value = next;
}
function scopeName(v: ApiVariable): string {
    if (v.scopeType === 'global') return '全局';
    if (v.scopeType === 'collection') return props.collections.find(c => c.id === v.scopeId)?.name ?? v.scopeId;
    if (v.scopeType === 'environment') return v.scopeId;
    return '临时';
}
</script>

<template>
  <div class="panel">
    <div class="panel-head">
      <div><span class="kicker">变量管理</span><h2>变量作用域</h2><p>优先级：临时 &gt; 环境 &gt; 集合 &gt; 全局；敏感值默认隐藏、导出排除</p></div>
      <button class="close-btn" @click="emit('close')"><X :size="16"/></button>
    </div>

    <div class="scope-tabs">
      <button v-for="s in (['global','collection','all'] as const)" :key="s" :class="{active: scope === s}" @click="scope = s">
        {{ s === 'global' ? '全局' : s === 'collection' ? '集合' : '全部' }}
      </button>
    </div>

    <div v-if="scope === 'collection'" class="scope-select">
      <label>所属集合</label>
      <select v-model="scopeId">
        <option value="">请选择集合…</option>
        <option v-for="c in collections" :key="c.id" :value="c.id">{{ c.name }}</option>
      </select>
    </div>

    <div class="var-table">
      <div class="var-head"><span>变量名</span><span>值</span><span>作用域</span><span>类型</span><span></span></div>
      <div v-for="v in list" :key="v.id" class="var-row">
        <code>{{ v.key }}</code>
        <div class="val-cell">
          <span :class="{masked: v.isSecret && !revealed.has(v.id)}">{{ v.isSecret && !revealed.has(v.id) ? '••••••••' : v.value }}</span>
          <button v-if="v.isSecret" class="eye-btn" :title="revealed.has(v.id) ? '隐藏' : '显示'" @click="toggleReveal(v.id)">
            <EyeOff v-if="revealed.has(v.id)" :size="12"/><Eye v-else :size="12"/>
          </button>
        </div>
        <span class="scope-name"><Layers v-if="v.scopeType === 'collection'" :size="11"/><Globe2 v-else-if="v.scopeType === 'global'" :size="11"/> {{ scopeName(v) }}</span>
        <span class="type-tag" :class="{secret: v.isSecret}">{{ v.isSecret ? '敏感' : '普通' }}</span>
        <button class="row-del" @click="removeVariable(v)"><Trash2 :size="12"/></button>
      </div>
      <div v-if="!list.length" class="var-empty"><Braces :size="18"/> 当前作用域暂无变量</div>
    </div>

    <div class="var-add" v-if="scope === 'global' || scope === 'collection'">
      <div class="add-title">添加变量</div>
      <div class="add-grid">
        <input v-model="key" placeholder="变量名（如 baseUrl）" spellcheck="false">
        <input v-model="value" placeholder="变量值" spellcheck="false">
        <label class="secret-chk"><input type="checkbox" v-model="isSecret"/> 敏感变量</label>
        <button @click="addVariable"><Plus :size="12"/> 添加</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.panel { display: flex; flex-direction: column; height: 100%; }
.panel-head { display: flex; justify-content: space-between; align-items: flex-start; padding-bottom: 12px; border-bottom: 1px solid var(--line); }
.kicker { font-size: 9px; color: var(--brand); text-transform: uppercase; letter-spacing: .08em; }
.panel-head h2 { font-size: 15px; margin: 3px 0; color: var(--ink); }
.panel-head p { font-size: 10px; color: var(--muted); margin: 0; }
.close-btn { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 4px; }
.scope-tabs { display: flex; gap: 4px; margin-top: 12px; }
.scope-tabs button { border: 1px solid var(--line); background: var(--soft); color: var(--muted); font-size: 10px; padding: 5px 14px; border-radius: 6px; cursor: pointer; }
.scope-tabs button.active { background: var(--brand); color: var(--on-brand); border-color: var(--brand); }
.scope-select { display: flex; align-items: center; gap: 8px; margin-top: 10px; }
.scope-select label { font-size: 10px; color: var(--muted); }
.scope-select select { height: 28px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); color: var(--ink); font-size: 10px; padding: 0 8px; }
.var-table { margin-top: 12px; flex: 1; min-height: 0; overflow-y: auto; border: 1px solid var(--line); border-radius: 8px; }
.var-head, .var-row { display: grid; grid-template-columns: 1fr 1.6fr 1fr 60px 24px; gap: 8px; align-items: center; padding: 7px 10px; }
.var-head { font-size: 9px; color: var(--muted); background: var(--soft); position: sticky; top: 0; }
.var-row { border-top: 1px solid var(--line); font-size: 10px; }
.var-row code { color: var(--brand); font-family: ui-monospace, monospace; word-break: break-all; }
.val-cell { display: flex; align-items: center; gap: 5px; min-width: 0; }
.val-cell span { color: var(--ink); word-break: break-all; }
.val-cell span.masked { color: var(--muted); letter-spacing: 2px; }
.eye-btn { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 2px; }
.scope-name { display: inline-flex; align-items: center; gap: 3px; color: var(--muted); }
.type-tag { font-size: 9px; padding: 2px 6px; border-radius: 4px; background: var(--soft); color: var(--muted); text-align: center; }
.type-tag.secret { background: rgba(224,160,90,.14); color: var(--status-warning-fg); }
.row-del { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; }
.row-del:hover { color: var(--status-danger-fg); }
.var-empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 24px; color: var(--muted); font-size: 10px; }
.var-add { margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--line); }
.add-title { font-size: 11px; font-weight: 700; color: var(--ink); margin-bottom: 8px; }
.add-grid { display: grid; grid-template-columns: 1fr 1.4fr auto auto; gap: 6px; align-items: center; }
.add-grid input { height: 30px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); color: var(--ink); font-size: 10px; padding: 0 8px; min-width: 0; }
.secret-chk { display: inline-flex; align-items: center; gap: 4px; font-size: 9px; color: var(--muted); white-space: nowrap; }
.add-grid button { display: inline-flex; align-items: center; gap: 4px; height: 30px; border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 10px; border-radius: 6px; padding: 0 10px; cursor: pointer; }
</style>
