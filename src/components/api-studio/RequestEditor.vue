<script setup lang="ts">
import {computed, ref} from 'vue';
import {Braces, Info, Plus, Trash2, WandSparkles} from 'lucide-vue-next';
import type {
  ApiAuthConfig,
  ApiBodyType,
  ApiFormField,
  ApiKeyValue,
  ApiRequestConfig,
  ApiVariable,
} from '../../types/apiStudio';

const props = defineProps<{
    config: ApiRequestConfig;
    collectionId: string | null;
    variables: ApiVariable[];
    enabled: boolean;
}>();
const emit = defineEmits<{
    (e: 'update:config', value: ApiRequestConfig): void;
}>();

const editorTab = ref<'params' | 'headers' | 'body' | 'auth' | 'settings'>('params');

function patch(fn: (c: ApiRequestConfig) => void) {
    const next: ApiRequestConfig = JSON.parse(JSON.stringify(props.config));
    fn(next);
    emit('update:config', next);
}

/* ---------- Params / Headers 通用键值表 ---------- */
const currentRows = computed<ApiKeyValue[]>(() =>
    editorTab.value === 'params' ? props.config.params : props.config.headers);
const rowKey = computed(() => editorTab.value === 'params' ? 'params' as const : 'headers' as const);

function addRow() {
    patch(c => { c[rowKey.value].push({key: '', value: '', description: '', enabled: true}); });
}
function removeRow(index: number) {
    patch(c => { c[rowKey.value].splice(index, 1); });
}
function updateRow(index: number, field: keyof ApiKeyValue, value: string | boolean) {
    patch(c => { (c[rowKey.value][index] as any)[field] = value; });
}

/* ---------- Body ---------- */
const bodyTypes: {value: ApiBodyType; label: string}[] = [
    {value: 'none', label: '无'},
    {value: 'json', label: 'JSON'},
    {value: 'text', label: '文本'},
    {value: 'xml', label: 'XML'},
    {value: 'form-urlencoded', label: '表单'},
    {value: 'form-data', label: 'Form-Data'},
    {value: 'binary', label: '二进制'},
];
const bodyPlaceholders: Record<ApiBodyType, string> = {
    none: '',
    json: '{\n  "name": "TidyDesk"\n}',
    text: '原始文本内容',
    xml: '<?xml version="1.0"?><root></root>',
    'form-urlencoded': 'a=1&b=2',
    'form-data': '',
    binary: '选择本地文件路径作为请求体',
};

function formatJson() {
    try {
        const pretty = JSON.stringify(JSON.parse(props.config.body.content), null, 2);
        patch(c => { c.body.content = pretty; });
    } catch (e) {
        alert('JSON 格式无效，无法格式化：' + String(e));
    }
}

function addFormField() {
    patch(c => { c.body.formData.push({key: '', value: '', enabled: true, isFile: false, fileName: ''}); });
}
function removeFormField(index: number) {
    patch(c => { c.body.formData.splice(index, 1); });
}
function updateFormField(index: number, field: keyof ApiFormField, value: string | boolean) {
    patch(c => { (c.body.formData[index] as any)[field] = value; });
}
async function pickFile(index: number) {
    if (!('__TAURI_INTERNALS__' in window)) return;
    try {
        const {open} = await import('@tauri-apps/plugin-dialog');
        const picked = await open({title: '选择上传文件', multiple: false});
        if (picked && typeof picked === 'string') {
            updateFormField(index, 'value', picked);
            const name = picked.split(/[\\/]/).pop() || '';
            updateFormField(index, 'fileName', name);
            updateFormField(index, 'isFile', true);
        }
    } catch (e) {
        alert('选择文件失败：' + String(e));
    }
}

/* ---------- Auth ---------- */
function updateAuth(field: keyof ApiAuthConfig, value: string) {
    patch(c => { (c.auth as any)[field] = value; });
}

/* ---------- 变量提示 ---------- */
const availableKeys = computed(() => props.variables.filter(v => v.enabled).map(v => v.key));
const VAR_HINT = '{{变量名}}';
function isVarRef(text: string): boolean {
    return /\{\{.+\}\}/.test(text);
}
</script>

<template>
  <div class="request-editor">
    <div class="editor-tabs">
      <button v-for="t in (['params','headers','body','auth','settings'] as const)" :key="t"
              :class="{active: editorTab === t}" @click="editorTab = t">
        {{ t === 'params' ? 'Params' : t === 'headers' ? 'Headers' : t === 'body' ? 'Body' : t === 'auth' ? 'Auth' : 'Settings' }}
        <em v-if="t === 'params' && config.params.filter(p=>p.enabled&&p.key).length">{{ config.params.filter(p=>p.enabled&&p.key).length }}</em>
        <em v-if="t === 'headers' && config.headers.filter(h=>h.enabled&&h.key).length">{{ config.headers.filter(h=>h.enabled&&h.key).length }}</em>
      </button>
    </div>

    <div class="editor-body">
      <!-- Params / Headers -->
      <div v-if="editorTab === 'params' || editorTab === 'headers'" class="kv-section">
        <div class="kv-head">
          <span class="col-chk"></span><span class="col-key">Key</span>
          <span class="col-val">Value</span><span class="col-desc">说明</span><span class="col-act"></span>
        </div>
        <div v-for="(row, i) in currentRows" :key="i" class="kv-row">
          <label class="col-chk chk"><input type="checkbox" :checked="row.enabled" @change="updateRow(i,'enabled',($event.target as HTMLInputElement).checked)"></label>
          <input class="col-key" :value="row.key" spellcheck="false" placeholder="Key"
                 @input="updateRow(i,'key',($event.target as HTMLInputElement).value)">
          <input class="col-val" :value="row.value" spellcheck="false" placeholder="Value"
                 @input="updateRow(i,'value',($event.target as HTMLInputElement).value)">
          <input class="col-desc" :value="row.description" placeholder="可选说明"
                 @input="updateRow(i,'description',($event.target as HTMLInputElement).value)">
          <button class="col-act row-del" title="删除" @click="removeRow(i)"><Trash2 :size="13"/></button>
        </div>
        <button class="add-row" @click="addRow"><Plus :size="13"/> 添加一行</button>
        <div class="var-tip"><Info :size="12"/> 值支持 <code>{{ VAR_HINT }}</code> 引用；可用变量：{{ availableKeys.length ? availableKeys.slice(0,8).join('、') : '暂无' }}</div>
      </div>

      <!-- Body -->
      <div v-else-if="editorTab === 'body'" class="body-section">
        <div class="body-type-tabs">
          <button v-for="bt in bodyTypes" :key="bt.value" :class="{chosen: config.body.bodyType === bt.value}"
                  @click="patch(c => { c.body.bodyType = bt.value; })">{{ bt.label }}</button>
        </div>

        <template v-if="config.body.bodyType === 'none'">
          <div class="body-empty">当前请求不带请求体。</div>
        </template>

        <template v-else-if="config.body.bodyType === 'form-data'">
          <div class="kv-head form-head">
            <span class="col-chk"></span><span class="col-key">Key</span>
            <span class="col-val">Value / 文件</span><span class="col-act"></span>
          </div>
          <div v-for="(f, i) in config.body.formData" :key="i" class="kv-row form-row">
            <label class="col-chk chk"><input type="checkbox" :checked="f.enabled" @change="updateFormField(i,'enabled',($event.target as HTMLInputElement).checked)"></label>
            <input class="col-key" :value="f.key" placeholder="字段名" @input="updateFormField(i,'key',($event.target as HTMLInputElement).value)">
            <div class="col-val form-val">
              <input :value="f.value" :placeholder="f.isFile ? '已选择文件' : '字段值'" spellcheck="false"
                     @input="updateFormField(i,'value',($event.target as HTMLInputElement).value)">
              <button class="mini-btn" @click="pickFile(i)">{{ f.isFile ? '换文件' : '选文件' }}</button>
            </div>
            <button class="col-act row-del" @click="removeFormField(i)"><Trash2 :size="13"/></button>
          </div>
          <button class="add-row" @click="addFormField"><Plus :size="13"/> 添加字段</button>
        </template>

        <template v-else>
          <div class="body-toolbar">
            <span class="body-label">{{ bodyTypes.find(b => b.value === config.body.bodyType)?.label }} 内容</span>
            <button v-if="config.body.bodyType === 'json'" class="mini-btn" @click="formatJson">
              <WandSparkles :size="12"/> 格式化
            </button>
          </div>
          <textarea class="body-area" :value="config.body.content" spellcheck="false"
                    :placeholder="bodyPlaceholders[config.body.bodyType]"
                    @input="patch(c => { c.body.content = ($event.target as HTMLTextAreaElement).value; })"></textarea>
          <div class="var-tip"><Braces :size="12"/> 支持变量替换；JSON 可点击格式化校验语法。</div>
        </template>
      </div>

      <!-- Auth -->
      <div v-else-if="editorTab === 'auth'" class="auth-section">
        <label class="field-label">认证方式</label>
        <select class="field-select" :value="config.auth.authType"
                @change="updateAuth('authType',($event.target as HTMLSelectElement).value)">
          <option value="none">No Auth</option>
          <option value="basic">Basic Auth</option>
          <option value="bearer">Bearer Token</option>
          <option value="api-key">API Key</option>
        </select>

        <template v-if="config.auth.authType === 'basic'">
          <label class="field-label">用户名</label>
          <input class="field-input" :value="config.auth.username" @input="updateAuth('username',($event.target as HTMLInputElement).value)">
          <label class="field-label">密码</label>
          <input class="field-input" type="password" :value="config.auth.password" @input="updateAuth('password',($event.target as HTMLInputElement).value)">
        </template>
        <template v-else-if="config.auth.authType === 'bearer'">
          <label class="field-label">Token</label>
          <input class="field-input" :value="config.auth.token" placeholder="{{token}}" @input="updateAuth('token',($event.target as HTMLInputElement).value)">
        </template>
        <template v-else-if="config.auth.authType === 'api-key'">
          <label class="field-label">添加到</label>
          <select class="field-select" :value="config.auth.keyIn" @change="updateAuth('keyIn',($event.target as HTMLSelectElement).value)">
            <option value="header">Header</option>
            <option value="query">Query</option>
          </select>
          <label class="field-label">Key 名称</label>
          <input class="field-input" :value="config.auth.keyName" placeholder="X-API-Key" @input="updateAuth('keyName',($event.target as HTMLInputElement).value)">
          <label class="field-label">Key 值</label>
          <input class="field-input" :value="config.auth.keyValue" placeholder="{{apiKey}}" @input="updateAuth('keyValue',($event.target as HTMLInputElement).value)">
        </template>
        <div v-else class="body-empty">该请求不使用认证。</div>
        <div class="var-tip"><Info :size="12"/> 认证字段支持 <code>{{ VAR_HINT }}</code> 引用环境变量，敏感值不会写入历史快照。</div>
      </div>

      <!-- Settings -->
      <div v-else class="settings-section">
        <label class="field-label">超时时间（毫秒）</label>
        <input class="field-input short" type="number" min="1000" max="120000" step="1000"
               :value="config.settings.timeoutMs"
               @input="patch(c => { c.settings.timeoutMs = Number(($event.target as HTMLInputElement).value) || 30000; })">
        <label class="check-row"><input type="checkbox" :checked="config.settings.followRedirects"
               @change="patch(c => { c.settings.followRedirects = ($event.target as HTMLInputElement).checked; })"> 跟随 3xx 重定向</label>
        <label class="check-row"><input type="checkbox" :checked="config.settings.verifyTls"
               @change="patch(c => { c.settings.verifyTls = ($event.target as HTMLInputElement).checked; })"> 校验 TLS 证书（默认开启）</label>
        <div class="warn-line"><Info :size="13"/> 关闭证书校验仅用于本地自签名调试，存在安全风险。</div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.request-editor { display: flex; flex-direction: column; min-height: 0; height: 100%; }
.editor-tabs { display: flex; gap: 2px; border-bottom: 1px solid var(--line); padding: 0 12px; flex: 0 0 auto; }
.editor-tabs button { border: 0; background: transparent; color: var(--muted); font-size: 11px; padding: 10px 12px; cursor: pointer; border-bottom: 2px solid transparent; }
.editor-tabs button.active { color: var(--brand); border-bottom-color: var(--brand); font-weight: 700; }
.editor-tabs em { font-style: normal; font-size: 9px; margin-left: 4px; padding: 1px 5px; border-radius: 8px; background: var(--soft); }
.editor-body { flex: 1; min-height: 0; overflow: auto; padding: 12px; }

.kv-head, .kv-row { display: grid; grid-template-columns: 22px 1fr 1.2fr 1fr 24px; gap: 6px; align-items: center; }
.kv-head { font-size: 9px; color: var(--muted); padding: 0 2px 5px; }
.kv-row { margin-bottom: 6px; }
.kv-head span, .kv-row > * { min-width: 0; }
.col-chk { display: flex; justify-content: center; }
.kv-row input:not([type=checkbox]) { height: 30px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); color: var(--ink); font: 10px ui-monospace, SFMono-Regular, Menlo, monospace; padding: 0 7px; width: 100%; }
.kv-row input:focus { outline: 0; border-color: var(--brand); }
.row-del { display: flex; align-items: center; justify-content: center; border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 4px; border-radius: 5px; }
.row-del:hover { color: var(--status-danger-fg); background: var(--soft); }
.add-row { display: inline-flex; align-items: center; gap: 5px; border: 0; background: transparent; color: var(--brand); font-size: 10px; cursor: pointer; padding: 4px 2px; margin-top: 2px; }
.var-tip { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; font-size: 9px; color: var(--muted); margin-top: 10px; line-height: 1.6; }
.var-tip code { background: var(--soft); color: var(--brand); padding: 1px 4px; border-radius: 4px; }

.body-type-tabs { display: flex; flex-wrap: wrap; gap: 5px; margin-bottom: 10px; }
.body-type-tabs button { height: 27px; padding: 0 10px; border: 1px solid var(--line); background: var(--soft); color: var(--muted); border-radius: 6px; font-size: 10px; cursor: pointer; }
.body-type-tabs button.chosen { border-color: var(--brand); background: var(--soft); color: var(--brand); font-weight: 600; }
.body-toolbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 6px; }
.body-label { font-size: 10px; color: var(--muted); }
.body-area { width: 100%; height: 220px; resize: vertical; padding: 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--surface); color: var(--ink); font: 11px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace; tab-size: 2; }
.body-area:focus { outline: 0; border-color: var(--brand); }
.body-empty { border: 1px dashed var(--line); border-radius: 8px; padding: 28px; text-align: center; font-size: 11px; color: var(--muted); }
.mini-btn { display: inline-flex; align-items: center; gap: 4px; height: 26px; padding: 0 9px; border: 1px solid var(--line); background: var(--surface); color: var(--ink); border-radius: 6px; font-size: 10px; cursor: pointer; }
.mini-btn:hover { border-color: var(--brand); color: var(--brand); }
.form-head, .form-row { grid-template-columns: 22px 1fr 1.6fr 24px; }
.form-val { display: flex; gap: 5px; }
.form-val input { flex: 1; }

.field-label { display: block; font-size: 10px; color: var(--muted); margin: 12px 0 5px; }
.field-label:first-child { margin-top: 2px; }
.field-select, .field-input { width: 100%; height: 32px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--ink); font-size: 11px; padding: 0 9px; }
.field-input.short { width: 160px; }
.field-select:focus, .field-input:focus { outline: 0; border-color: var(--brand); }
.check-row { display: flex; align-items: center; gap: 7px; font-size: 11px; color: var(--ink); margin: 12px 0; cursor: pointer; }
.warn-line { display: flex; align-items: flex-start; gap: 6px; font-size: 10px; color: var(--status-warning-fg); background: rgba(224,160,90,.1); padding: 8px 10px; border-radius: 7px; }
</style>
