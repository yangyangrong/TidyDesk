<script setup lang="ts">
import {computed, ref} from 'vue';
import {AlertTriangle, Braces, Check, Pencil, Plus, Trash2, X} from 'lucide-vue-next';
import type {ApiEnvironment, ApiVariable} from '../../types/apiStudio';
import * as api from '../../services/apiStudio';

const props = defineProps<{environments: ApiEnvironment[]; variables: ApiVariable[]}>();
const emit = defineEmits<{(e: 'changed'): void; (e: 'close'): void}>();

const selectedId = ref<string | null>(props.environments.find(e => e.isActive)?.id ?? props.environments[0]?.id ?? null);
const editingId = ref<string | null>(null);
const editName = ref('');
const newName = ref('');
const varKey = ref('');
const varValue = ref('');
const varSecret = ref(false);

const selected = computed(() => props.environments.find(e => e.id === selectedId.value) ?? null);
const selectedVars = computed(() => props.variables.filter(v => v.scopeType === 'environment' && v.scopeId === selectedId.value));
const isProd = (name: string) => /prod|生产|product|online/i.test(name);

async function addEnvironment() {
    const name = newName.value.trim();
    if (!name) return;
    try {
        const env = await api.createEnvironment(name, '');
        newName.value = '';
        selectedId.value = env.id;
        emit('changed');
    } catch (e) { alert('创建环境失败：' + String(e)); }
}
async function activate(env: ApiEnvironment) {
    try {
        await api.activateEnvironment(env.id);
        emit('changed');
    } catch (e) { alert('切换环境失败：' + String(e)); }
}
async function removeEnv(env: ApiEnvironment) {
    if (!confirm(`删除环境「${env.name}」？该环境下的变量也会一并删除。`)) return;
    try {
        await api.deleteEnvironment(env.id);
        if (selectedId.value === env.id) selectedId.value = null;
        emit('changed');
    } catch (e) { alert('删除环境失败：' + String(e)); }
}
function startRename(env: ApiEnvironment) { editingId.value = env.id; editName.value = env.name; }
async function saveRename(env: ApiEnvironment) {
    const name = editName.value.trim();
    if (name && name !== env.name) {
        try { await api.updateEnvironment({...env, name}); emit('changed'); }
        catch (e) { alert('重命名失败：' + String(e)); }
    }
    editingId.value = null;
}
async function addVariable() {
    if (!selectedId.value || !varKey.value.trim()) return;
    try {
        await api.createVariable('environment', selectedId.value, varKey.value.trim(), varValue.value, varSecret.value);
        varKey.value = ''; varValue.value = ''; varSecret.value = false;
        emit('changed');
    } catch (e) { alert('添加变量失败：' + String(e)); }
}
async function removeVariable(v: ApiVariable) {
    try { await api.deleteVariable(v.id); emit('changed'); }
    catch (e) { alert('删除变量失败：' + String(e)); }
}
</script>

<template>
  <div class="panel">
    <div class="panel-head">
      <div><span class="kicker">环境管理</span><h2>环境与环境变量</h2><p>切换环境后，请求中的变量占位符会自动替换</p></div>
      <button class="close-btn" @click="emit('close')"><X :size="16"/></button>
    </div>

    <div class="env-layout">
      <div class="env-list">
        <div v-for="env in environments" :key="env.id" class="env-item" :class="{selected: selectedId === env.id}"
             @click="selectedId = env.id">
          <div class="env-item-main">
            <Check v-if="env.isActive" :size="12" class="active-mark"/>
            <span class="env-name">{{ env.name }}</span>
            <span v-if="isProd(env.name)" class="prod-badge"><AlertTriangle :size="10"/> 生产</span>
          </div>
          <div class="env-item-actions">
            <button title="激活" @click.stop="activate(env)"><Check :size="12"/></button>
            <button title="重命名" @click.stop="startRename(env)"><Pencil :size="12"/></button>
            <button title="删除" @click.stop="removeEnv(env)"><Trash2 :size="12"/></button>
          </div>
        </div>
        <div class="add-env">
          <input v-model="newName" placeholder="新环境名称" @keyup.enter="addEnvironment">
          <button @click="addEnvironment"><Plus :size="13"/> 添加</button>
        </div>
      </div>

      <div class="env-detail" v-if="selected">
        <div class="detail-head">
          <div>
            <template v-if="editingId === selected.id">
              <input v-model="editName" class="rename-input" @keyup.enter="saveRename(selected)">
            </template>
            <h3 v-else>{{ selected.name }}</h3>
            <span class="active-hint">{{ selected.isActive ? '当前激活环境' : '点击左侧勾选可激活' }}</span>
          </div>
        </div>
        <div v-if="isProd(selected.name)" class="prod-warn"><AlertTriangle :size="13"/> 这是生产环境，发请求前请确认地址与数据，避免误操作。</div>

        <div class="var-block">
          <div class="var-title"><Braces :size="13"/> 环境变量 <em>{{ selectedVars.length }}</em></div>
          <div class="var-head"><span>Key</span><span>Value</span><span></span></div>
          <div v-for="v in selectedVars" :key="v.id" class="var-row">
            <input :value="v.key" disabled>
            <input :value="v.isSecret ? '••••••••' : v.value" disabled>
            <button class="row-del" @click="removeVariable(v)"><Trash2 :size="12"/></button>
          </div>
          <div class="var-add">
            <input v-model="varKey" placeholder="变量名" spellcheck="false">
            <input v-model="varValue" placeholder="值" spellcheck="false">
            <label class="secret-chk" title="敏感变量：UI 隐藏，导出时排除"><input type="checkbox" v-model="varSecret"/> 敏感</label>
            <button @click="addVariable"><Plus :size="12"/> 添加</button>
          </div>
        </div>
      </div>
      <div class="env-detail empty-detail" v-else>
        <Braces :size="24"/>
        <span>选择或创建一个环境</span>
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
.close-btn:hover { color: var(--ink); }
.env-layout { display: grid; grid-template-columns: 220px 1fr; gap: 14px; flex: 1; min-height: 0; margin-top: 12px; }
.env-list { border-right: 1px solid var(--line); padding-right: 12px; overflow-y: auto; }
.env-item { display: flex; align-items: center; justify-content: space-between; padding: 8px; border-radius: 7px; cursor: pointer; }
.env-item:hover { background: var(--soft); }
.env-item.selected { background: var(--soft); }
.env-item-main { display: flex; align-items: center; gap: 5px; min-width: 0; }
.active-mark { color: var(--status-success-fg); }
.env-name { font-size: 11px; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.prod-badge { display: inline-flex; align-items: center; gap: 2px; font-size: 8px; color: var(--status-danger-fg); background: rgba(224,90,90,.12); padding: 1px 4px; border-radius: 4px; }
.env-item-actions { display: flex; gap: 1px; opacity: 0; }
.env-item:hover .env-item-actions { opacity: 1; }
.env-item-actions button { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; }
.env-item-actions button:hover { color: var(--brand); }
.add-env { display: flex; gap: 4px; margin-top: 10px; }
.add-env input { flex: 1; min-width: 0; height: 28px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); color: var(--ink); font-size: 10px; padding: 0 7px; }
.add-env button { display: inline-flex; align-items: center; gap: 3px; border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 10px; border-radius: 6px; padding: 0 8px; cursor: pointer; }
.env-detail { overflow-y: auto; }
.detail-head h3 { font-size: 14px; margin: 0 0 2px; color: var(--ink); }
.rename-input { font-size: 14px; border: 1px solid var(--brand); border-radius: 6px; padding: 4px 8px; background: var(--surface); color: var(--ink); }
.active-hint { font-size: 9px; color: var(--muted); }
.prod-warn { display: flex; align-items: center; gap: 6px; margin-top: 10px; padding: 8px 10px; border-radius: 7px; background: rgba(224,90,90,.1); color: var(--status-danger-fg); font-size: 10px; }
.var-block { margin-top: 16px; }
.var-title { display: flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 700; color: var(--ink); margin-bottom: 8px; }
.var-title em { font-style: normal; color: var(--muted); font-weight: 400; }
.var-head, .var-row, .var-add { display: grid; grid-template-columns: 1fr 1.4fr 24px; gap: 6px; align-items: center; }
.var-head { font-size: 9px; color: var(--muted); }
.var-row { margin-bottom: 5px; }
.var-row input, .var-add input { height: 28px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); color: var(--ink); font: 10px ui-monospace, monospace; padding: 0 7px; min-width: 0; }
.var-row input:disabled { opacity: .7; }
.var-add { grid-template-columns: 1fr 1.4fr auto auto; margin-top: 8px; }
.secret-chk { display: inline-flex; align-items: center; gap: 3px; font-size: 9px; color: var(--muted); white-space: nowrap; }
.var-add button { display: inline-flex; align-items: center; gap: 3px; height: 28px; border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 10px; border-radius: 6px; padding: 0 8px; cursor: pointer; }
.row-del { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; }
.row-del:hover { color: var(--status-danger-fg); }
.empty-detail { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: var(--muted); font-size: 11px; }
</style>
