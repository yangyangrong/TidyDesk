<script setup lang="ts">
import {computed, onMounted, onUnmounted, ref} from 'vue';
import {useRouter} from 'vue-router';
import {AlertTriangle, Braces, ChevronRight, Info, LoaderCircle, Plus, Save, Send, Square, X,} from 'lucide-vue-next';
import CollectionTree from '../components/api-studio/CollectionTree.vue';
import RequestEditor from '../components/api-studio/RequestEditor.vue';
import ResponseViewer from '../components/api-studio/ResponseViewer.vue';
import EnvironmentPanel from '../components/api-studio/EnvironmentPanel.vue';
import VariablePanel from '../components/api-studio/VariablePanel.vue';
import HistoryPanel from '../components/api-studio/HistoryPanel.vue';
import type {
  ApiCollection,
  ApiEnvironment,
  ApiExecutionResult,
  ApiFolder,
  ApiRequestConfig,
  ApiSavedRequest,
  ApiTab,
  ApiVariable,
} from '../types/apiStudio';
import {defaultApiConfig} from '../types/apiStudio';
import * as api from '../services/apiStudio';

const router = useRouter();
const isDesktop = api.isDesktop();

/* ============ 数据 ============ */
const collections = ref<ApiCollection[]>([]);
const folders = ref<ApiFolder[]>([]);
const requests = ref<ApiSavedRequest[]>([]);
const environments = ref<ApiEnvironment[]>([]);
const variables = ref<ApiVariable[]>([]);

const tabs = ref<ApiTab[]>([]);
const activeTabId = ref<string | null>(null);
const activeTab = computed(() => tabs.value.find(t => t.tabId === activeTabId.value) ?? null);

const result = ref<ApiExecutionResult | null>(null);
const sendError = ref('');
const cancelled = ref(false);
const sidePanel = ref<'none' | 'history' | 'environments' | 'variables'>('none');
const activeEnv = computed(() => environments.value.find(e => e.isActive) ?? null);

/* ============ 加载 ============ */
async function loadAll() {
    if (!isDesktop) return;
    try {
        const [c, f, r, e, v] = await Promise.all([
            api.listCollections(), api.listFolders(), api.listRequests(),
            api.listEnvironments(), api.listVariables(),
        ]);
        collections.value = c; folders.value = f; requests.value = r; environments.value = e; variables.value = v;
    } catch (err) {
        sendError.value = '加载数据失败：' + String(err);
    }
}
/** requestId → tabId，事件回来时定位到发起的标签，避免切标签后串台。 */
const pendingTabs = new Map<string, string>();
let unlistenResult: (() => void) | null = null;

onMounted(async () => {
    await loadAll();
    if (isDesktop) {
        try {
            unlistenResult = await api.onRequestResult(res => {
                const tabId = pendingTabs.get(res.requestId);
                pendingTabs.delete(res.requestId);
                const tab = tabs.value.find(t => t.tabId === tabId);
                if (tab) { tab.sending = false; tab.activeRequestId = null; }
                // 只有事件属于当前激活标签时才更新展示区。
                if (tabId === activeTabId.value) {
                    result.value = res;
                    cancelled.value = !res.success && res.errorMessage.includes('取消');
                    if (!res.success && !cancelled.value) sendError.value = res.errorMessage;
                }
            });
        } catch { /* 监听失败不影响其余功能 */ }
    }
});
onUnmounted(() => { unlistenResult?.(); });

function newTabId() { return `tab-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`; }

function openNewTab(req?: ApiSavedRequest) {
    const tab: ApiTab = req ? {
        tabId: newTabId(), requestId: req.id, name: req.name, method: req.method,
        url: req.url, config: JSON.parse(JSON.stringify(req.config)), dirty: false, sending: false, activeRequestId: null,
    } : {
        tabId: newTabId(), requestId: null, name: '新建请求', method: 'GET', url: '',
        config: defaultApiConfig(), dirty: false, sending: false, activeRequestId: null,
    };
    tabs.value.push(tab);
    activeTabId.value = tab.tabId;
    result.value = null;
}

function openRequest(req: ApiSavedRequest) {
    const existing = tabs.value.find(t => t.requestId === req.id);
    if (existing) { activeTabId.value = existing.tabId; result.value = null; return; }
    openNewTab(req);
}

function closeTab(tabId: string) {
    const idx = tabs.value.findIndex(t => t.tabId === tabId);
    if (idx < 0) return;
    const tab = tabs.value[idx];
    if (tab.dirty && !confirm('该请求有未保存的修改，确定关闭？')) return;
    tabs.value.splice(idx, 1);
    if (activeTabId.value === tabId) {
        activeTabId.value = tabs.value[Math.max(0, idx - 1)]?.tabId ?? null;
        result.value = null;
    }
}

function markDirty() { if (activeTab.value) activeTab.value.dirty = true; }

function updateConfig(config: ApiRequestConfig) {
    if (activeTab.value) { activeTab.value.config = config; markDirty(); }
}

/* ============ 发送 / 取消 ============ */
const sending = computed(() => activeTab.value?.sending ?? false);

function patchTab(fn: (t: ApiTab) => void) { if (activeTab.value) fn(activeTab.value); }

async function send() {
    const tab = activeTab.value;
    if (!tab || tab.sending) return;
    if (!isDesktop) { sendError.value = '发送请求需要在桌面端运行（浏览器调试模式无法访问网络命令）'; return; }
    if (!tab.url.trim()) { sendError.value = '请填写请求地址'; return; }

    tab.sending = true;
    sendError.value = '';
    cancelled.value = false;
    result.value = null;

    try {
        const collectionId = tab.requestId ? (requests.value.find(r => r.id === tab.requestId)?.collectionId ?? null) : null;
        const ack = await api.executeRequest({
            name: tab.name, method: tab.method, url: tab.url, config: tab.config,
            collectionId: collectionId ?? undefined,
        });
        tab.activeRequestId = ack.requestId;
        pendingTabs.set(ack.requestId, tab.tabId);
        // 真正的响应由 api:request-result 事件推送，见 onMounted 监听。
    } catch (e) {
        tab.sending = false;
        tab.activeRequestId = null;
        sendError.value = String(e);
    }
}

async function cancel() {
    const tab = activeTab.value;
    if (!tab?.activeRequestId) return;
    try {
        const ok = await api.cancelRequest(tab.activeRequestId);
        if (!ok) sendError.value = '请求可能已结束，无法取消';
    } catch (e) { sendError.value = '取消失败：' + String(e); }
}

/* ============ 保存 ============ */
async function save() {
    const tab = activeTab.value;
    if (!tab) return;
    if (!collections.value.length) { alert('请先创建一个集合再保存请求'); return; }
    try {
        if (tab.requestId) {
            const existing = requests.value.find(r => r.id === tab.requestId);
            if (existing) {
                await api.updateRequest({...existing, name: tab.name, method: tab.method, url: tab.url, config: tab.config});
            }
        } else {
            const created = await api.createRequest(collections.value[0].id, null, tab.name, tab.method, tab.url, tab.config);
            patchTab(t => { t.requestId = created.id; });
        }
        patchTab(t => { t.dirty = false; });
        await loadAll();
    } catch (e) { alert('保存请求失败：' + String(e)); }
}

/* ============ 集合/文件夹/请求的 CRUD 交互 ============ */
async function promptName(title: string, defaultName = ''): Promise<string | null> {
    return window.prompt(title, defaultName);
}

async function newCollection() {
    const name = await promptName('集合名称', '新建集合');
    if (!name?.trim()) return;
    try { await api.createCollection(name.trim()); await loadAll(); }
    catch (e) { alert('创建集合失败：' + String(e)); }
}
async function newFolder(collectionId: string, parentId: string | null) {
    const name = await promptName('文件夹名称', '新建文件夹');
    if (!name?.trim()) return;
    try { await api.createFolder(collectionId, parentId, name.trim()); await loadAll(); }
    catch (e) { alert('创建文件夹失败：' + String(e)); }
}
async function newRequest(collectionId: string, folderId: string | null) {
    const name = await promptName('请求名称', '新建请求');
    if (!name?.trim()) return;
    try {
        const req = await api.createRequest(collectionId, folderId, name.trim());
        await loadAll();
        openRequest(req);
    } catch (e) { alert('创建请求失败：' + String(e)); }
}
async function renameCollection(c: ApiCollection) {
    const name = await promptName('重命名集合', c.name);
    if (!name?.trim() || name.trim() === c.name) return;
    try { await api.updateCollection({...c, name: name.trim()}); await loadAll(); }
    catch (e) { alert('重命名失败：' + String(e)); }
}
async function renameFolder(f: ApiFolder) {
    const name = await promptName('重命名文件夹', f.name);
    if (!name?.trim() || name.trim() === f.name) return;
    try { await api.updateFolder({...f, name: name.trim()}); await loadAll(); }
    catch (e) { alert('重命名失败：' + String(e)); }
}
async function renameRequest(r: ApiSavedRequest) {
    const name = await promptName('重命名请求', r.name);
    if (!name?.trim() || name.trim() === r.name) return;
    try { await api.updateRequest({...r, name: name.trim()}); await loadAll(); }
    catch (e) { alert('重命名失败：' + String(e)); }
}
async function deleteCollection(c: ApiCollection) {
    if (!confirm(`删除集合「${c.name}」及其下所有文件夹和请求？`)) return;
    try { await api.deleteCollection(c.id); await loadAll(); }
    catch (e) { alert('删除失败：' + String(e)); }
}
async function deleteFolder(f: ApiFolder) {
    if (!confirm(`删除文件夹「${f.name}」及其中的请求？`)) return;
    try { await api.deleteFolder(f.id); await loadAll(); }
    catch (e) { alert('删除失败：' + String(e)); }
}
async function deleteRequest(r: ApiSavedRequest) {
    if (!confirm(`删除请求「${r.name}」？`)) return;
    try {
        await api.deleteRequest(r.id);
        const tab = tabs.value.find(t => t.requestId === r.id);
        if (tab) closeTabSilently(tab.tabId);
        await loadAll();
    } catch (e) { alert('删除失败：' + String(e)); }
}
async function duplicateRequest(r: ApiSavedRequest) {
    try {
        const created = await api.createRequest(r.collectionId, r.folderId, r.name + ' 副本', r.method, r.url, r.config);
        await loadAll(); openRequest(created);
    } catch (e) { alert('复制失败：' + String(e)); }
}
function closeTabSilently(tabId: string) {
    const idx = tabs.value.findIndex(t => t.tabId === tabId);
    if (idx >= 0) tabs.value.splice(idx, 1);
    if (activeTabId.value === tabId) activeTabId.value = tabs.value[0]?.tabId ?? null;
}

function restoreFromHistory(config: ApiRequestConfig, method: string, url: string) {
    openNewTab();
    patchTab(t => { t.name = '从历史恢复'; t.method = method; t.url = url; t.config = config; t.dirty = true; });
}

async function refreshSideData() { await loadAll(); }
</script>

<template>
  <div class="page-content api-studio-page">
    <div class="studio-title">
      <div>
        <div class="crumb-line"><span>开发辅助</span><ChevronRight :size="14"/><b>API Studio</b></div>
        <h1>API Studio</h1>
        <p>本地 API 调试工作台：请求管理、环境变量、变量替换与历史记录，全部数据只存本机。</p>
      </div>
      <div class="title-actions">
        <span v-if="activeEnv" class="env-chip" :class="{prod: /prod|生产|product|online/i.test(activeEnv.name)}">
          当前环境：{{ activeEnv.name }}
        </span>
        <span v-else class="env-chip none">未选择环境</span>
      </div>
    </div>

    <div v-if="!isDesktop" class="desktop-warning">
      <AlertTriangle :size="16"/> 浏览器调试模式下无法访问网络与本地数据库命令，请在桌面端运行 API Studio。
    </div>

    <div class="studio-shell">
      <!-- 左侧：集合树 / 管理面板 -->
      <aside class="studio-sidebar">
        <template v-if="sidePanel === 'none'">
          <CollectionTree
              :collections="collections" :folders="folders" :requests="requests"
              :active-tab-request-id="activeTab?.requestId ?? null"
              @open-request="openRequest" @new-request="newRequest" @new-collection="newCollection"
              @new-folder="newFolder" @rename-collection="renameCollection" @rename-folder="renameFolder"
              @rename-request="renameRequest" @delete-collection="deleteCollection" @delete-folder="deleteFolder"
              @delete-request="deleteRequest" @duplicate-request="duplicateRequest"
              @show-history="sidePanel = 'history'" @show-environments="sidePanel = 'environments'"
              @show-variables="sidePanel = 'variables'"/>
        </template>
        <template v-else>
          <div class="panel-wrapper">
            <HistoryPanel v-if="sidePanel === 'history'" @close="sidePanel = 'none'" @restore="restoreFromHistory"/>
            <EnvironmentPanel v-else-if="sidePanel === 'environments'" :environments="environments" :variables="variables"
                              @changed="refreshSideData" @close="sidePanel = 'none'"/>
            <VariablePanel v-else :variables="variables" :collections="collections"
                           @changed="refreshSideData" @close="sidePanel = 'none'"/>
          </div>
        </template>
      </aside>

      <!-- 右侧：标签 + 编辑 + 响应 -->
      <main class="studio-main">
        <div class="tab-bar">
          <div class="tab-list">
            <div v-for="tab in tabs" :key="tab.tabId" class="req-tab" :class="{active: tab.tabId === activeTabId}"
                 @click="activeTabId = tab.tabId; result = null">
              <span class="tab-method" :class="tab.method.toLowerCase()">{{ tab.method }}</span>
              <span class="tab-name">{{ tab.name }}{{ tab.dirty ? ' •' : '' }}</span>
              <button class="tab-close" @click.stop="closeTab(tab.tabId)"><X :size="12"/></button>
            </div>
            <button class="tab-add" title="新建请求标签" @click="openNewTab()"><Plus :size="14"/></button>
          </div>
        </div>

        <template v-if="activeTab">
          <div class="request-bar">
            <select v-model="activeTab.method" class="method-select" aria-label="请求方法">
              <option v-for="m in ['GET','POST','PUT','PATCH','DELETE','HEAD','OPTIONS']" :key="m" :value="m">{{ m }}</option>
            </select>
            <input v-model="activeTab.url" class="url-input" spellcheck="false" autocomplete="off"
                   placeholder="{{baseUrl}}/api/users" @input="markDirty" @keyup.enter="send">
            <button class="send-btn" :disabled="sending || !activeTab.url.trim()" @click="send">
              <LoaderCircle v-if="sending" class="spin" :size="14"/>
              <Send v-else :size="14"/>
              {{ sending ? '发送中' : '发送' }}
            </button>
            <button v-if="sending" class="cancel-btn" @click="cancel"><Square :size="12"/> 取消</button>
            <button class="save-btn" @click="save"><Save :size="14"/> 保存</button>
          </div>

          <div class="editor-pane">
            <RequestEditor :config="activeTab.config" :collection-id="activeTab.requestId ? (requests.find(r=>r.id===activeTab!.requestId)?.collectionId ?? null) : null"
                           :variables="variables" :enabled="true" @update:config="updateConfig"/>
          </div>

          <div class="response-pane">
            <div class="pane-head"><span>响应结果</span><span class="pane-hint">变量替换后的地址：{{ result?.resolvedUrl || '—' }}</span></div>
            <ResponseViewer :result="result" :sending="sending" :error="sendError" :cancelled="cancelled" @copy="() => {}"/>
          </div>
        </template>

        <div v-else class="no-tab">
          <div class="no-tab-icon"><Braces :size="26"/></div>
          <b>开始调试接口</b>
          <span>从左侧选择一个请求，或点击 <Plus :size="11"/> 新建请求标签</span>
          <button @click="openNewTab()"><Plus :size="13"/> 新建请求</button>
        </div>
      </main>
    </div>

    <div class="studio-footnote">
      <Info :size="14"/>
      所有请求由本机 Rust 网络层直接发出，不受浏览器跨域限制；请求配置、环境变量与历史仅保存在本地数据库。
    </div>
  </div>
</template>

<style scoped>
.api-studio-page { display: flex; flex-direction: column; height: 100%; min-height: 0; }
/* 与其他工具页一致：工具名 + 描述压成单行，减少上方占位 */
.studio-title { display: flex; justify-content: space-between; align-items: center; gap: 12px; min-height: 32px; }
.studio-title > div:first-child { display: flex; align-items: baseline; gap: 10px; flex: 1 1 auto; min-width: 0; }
.studio-title h1 { flex: 0 0 auto; margin: 0; font-size: var(--fs-xl); white-space: nowrap; }
.studio-title p { flex: 1 1 auto; min-width: 0; margin: 0; color: var(--muted); font-size: var(--fs-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.title-actions { flex: 0 0 auto; display: flex; align-items: center; gap: 8px; }
.env-chip { display: inline-flex; align-items: center; padding: 5px 10px; border-radius: 14px; font-size: 10px; background: rgba(70,170,110,.12); color: var(--status-success-fg); }
.env-chip.prod { background: rgba(224,90,90,.12); color: var(--status-danger-fg); }
.env-chip.none { background: var(--soft); color: var(--muted); }
.desktop-warning { display: flex; align-items: center; gap: 8px; margin-top: 12px; padding: 10px 12px; border-radius: 8px; background: rgba(224,160,90,.12); color: var(--status-warning-fg); font-size: 11px; }

.studio-shell { display: grid; grid-template-columns: 250px 1fr; gap: 12px; flex: 1; min-height: 0; margin-top: 14px; }
.studio-sidebar { min-height: 0; border: 1px solid var(--line); border-radius: 10px; overflow: hidden; background: var(--surface); }
.panel-wrapper { padding: 12px; height: 100%; overflow: hidden; }
.studio-main { display: flex; flex-direction: column; min-height: 0; border: 1px solid var(--line); border-radius: 10px; background: var(--surface); overflow: hidden; }

.tab-bar { flex: 0 0 auto; border-bottom: 1px solid var(--line); background: var(--soft); }
.tab-list { display: flex; align-items: stretch; overflow-x: auto; min-height: 38px; }
.req-tab { display: inline-flex; align-items: center; gap: 6px; padding: 0 10px; border-right: 1px solid var(--line); font-size: 10px; color: var(--muted); cursor: pointer; white-space: nowrap; max-width: 180px; }
.req-tab:hover { background: var(--surface); }
.req-tab.active { background: var(--surface); color: var(--ink); border-top: 2px solid var(--brand); font-weight: 600; }
.tab-method { font-size: 8px; font-weight: 700; }
.tab-method.get { color: var(--status-success-fg); } .tab-method.post { color: var(--accent); } .tab-method.put, .tab-method.patch { color: var(--status-warning-fg); } .tab-method.delete { color: var(--status-danger-fg); }
.tab-name { overflow: hidden; text-overflow: ellipsis; }
.tab-close { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 2px; display: inline-flex; }
.tab-close:hover { color: var(--status-danger-fg); }
.tab-add { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 0 12px; display: inline-flex; align-items: center; }
.tab-add:hover { color: var(--brand); }

.request-bar { display: flex; gap: 6px; align-items: center; padding: 10px 12px; border-bottom: 1px solid var(--line); flex: 0 0 auto; }
.method-select { flex: 0 0 96px; height: 34px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--ink); font-size: 11px; padding: 0 8px; cursor: pointer; }
.url-input { flex: 1; min-width: 0; height: 34px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--ink); font: 11px ui-monospace, SFMono-Regular, Menlo, monospace; padding: 0 10px; }
.url-input:focus, .method-select:focus { outline: 0; border-color: var(--brand); }
.send-btn { display: inline-flex; align-items: center; gap: 6px; height: 34px; padding: 0 16px; border: 0; border-radius: 7px; background: var(--brand); color: var(--on-brand); font-size: 11px; font-weight: 700; cursor: pointer; }
.send-btn:hover:not(:disabled) { filter: brightness(.94); }
.send-btn:disabled { opacity: .5; cursor: not-allowed; }
.cancel-btn { display: inline-flex; align-items: center; gap: 5px; height: 34px; padding: 0 11px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--status-danger-fg); font-size: 10px; cursor: pointer; }
.save-btn { display: inline-flex; align-items: center; gap: 5px; height: 34px; padding: 0 12px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--ink); font-size: 11px; cursor: pointer; }
.save-btn:hover { color: var(--brand); border-color: var(--brand); }
.spin { animation: spin 1s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }

.editor-pane { flex: 0 0 auto; height: 44%; min-height: 240px; border-bottom: 1px solid var(--line); overflow: hidden; }
.response-pane { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow: hidden; }
.pane-head { display: flex; align-items: center; justify-content: space-between; padding: 9px 12px; font-size: 11px; font-weight: 700; color: var(--ink); border-bottom: 1px solid var(--line); }
.pane-hint { font-size: 9px; font-weight: 400; color: var(--muted); font-family: ui-monospace, monospace; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 60%; }
.response-pane > :last-child { flex: 1; min-height: 0; }

.no-tab { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 9px; color: var(--muted); }
.no-tab-icon { width: 60px; height: 60px; border-radius: 16px; background: var(--soft); color: var(--brand); display: flex; align-items: center; justify-content: center; }
.no-tab b { font-size: 13px; color: var(--ink); }
.no-tab span { display: inline-flex; align-items: center; gap: 3px; font-size: 10px; }
.no-tab button { display: inline-flex; align-items: center; gap: 5px; margin-top: 6px; border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 11px; padding: 7px 14px; border-radius: 7px; cursor: pointer; }
.studio-footnote { display: flex; align-items: center; gap: 7px; margin-top: 12px; font-size: 10px; color: var(--muted); }

@media (max-width: 1000px) {
  .studio-shell { grid-template-columns: 200px 1fr; }
}
</style>
