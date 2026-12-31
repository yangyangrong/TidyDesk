<script setup lang="ts">
import {computed, ref} from 'vue';
import {
  Braces,
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode2,
  Folder,
  History,
  Layers,
  MoreHorizontal,
  Pencil,
  Plus,
  Search,
  Settings2,
  Trash2
} from 'lucide-vue-next';
import FolderNode from './FolderNode.vue';
import type {ApiCollection, ApiFolder, ApiSavedRequest} from '../../types/apiStudio';

const props = defineProps<{
    collections: ApiCollection[];
    folders: ApiFolder[];
    requests: ApiSavedRequest[];
    activeTabRequestId: string | null;
}>();
const emit = defineEmits<{
    (e: 'open-request', req: ApiSavedRequest): void;
    (e: 'new-request', collectionId: string, folderId: string | null): void;
    (e: 'new-collection'): void;
    (e: 'new-folder', collectionId: string, parentId: string | null): void;
    (e: 'rename-collection', c: ApiCollection): void;
    (e: 'rename-folder', f: ApiFolder): void;
    (e: 'rename-request', r: ApiSavedRequest): void;
    (e: 'delete-collection', c: ApiCollection): void;
    (e: 'delete-folder', f: ApiFolder): void;
    (e: 'delete-request', r: ApiSavedRequest): void;
    (e: 'duplicate-request', r: ApiSavedRequest): void;
    (e: 'show-history'): void;
    (e: 'show-environments'): void;
    (e: 'show-variables'): void;
}>();

const query = ref('');
const expanded = ref<Set<string>>(new Set());
const menuFor = ref<string | null>(null);

const filteredRequests = computed(() => {
    const q = query.value.trim().toLowerCase();
    if (!q) return props.requests;
    return props.requests.filter(r =>
        r.name.toLowerCase().includes(q) || r.method.toLowerCase().includes(q) || r.url.toLowerCase().includes(q));
});

function isExpanded(id: string) { return expanded.value.has(id) || !!query.value.trim(); }
function toggle(id: string) {
    const next = new Set(expanded.value);
    if (next.has(id)) next.delete(id); else next.add(id);
    expanded.value = next;
}
function foldersOf(collectionId: string, parentId: string | null) {
    return props.folders.filter(f => f.collectionId === collectionId && f.parentId === parentId);
}
function requestsOf(collectionId: string, folderId: string | null) {
    return filteredRequests.value.filter(r => r.collectionId === collectionId && r.folderId === folderId);
}
function hasMatchingReq(folderId: string): boolean {
    return filteredRequests.value.some(r => r.folderId === folderId) ||
        props.folders.filter(f => f.parentId === folderId).some(f => hasMatchingReq(f.id));
}
function visibleCollection(c: ApiCollection) {
    if (!query.value.trim()) return true;
    if (requestsOf(c.id, null).length) return true;
    return props.folders.filter(f => f.collectionId === c.id && f.parentId === null).some(f => hasMatchingReq(f.id));
}
function toggleMenu(id: string, event?: Event) {
    event?.stopPropagation();
    menuFor.value = menuFor.value === id ? null : id;
}
function closeMenus() { menuFor.value = null; }
const methodTone = (m: string) => m.toLowerCase();
</script>

<template>
  <div class="collection-tree" @click="closeMenus">
    <div class="tree-title">
      <span><Layers :size="14"/> 集合管理</span>
      <button title="新建集合" @click="emit('new-collection')"><Plus :size="14"/></button>
    </div>

    <div class="tree-search">
      <Search :size="13"/>
      <input v-model="query" placeholder="搜索请求…" spellcheck="false">
    </div>

    <div class="tree-scroll">
      <div v-for="c in collections" :key="c.id" v-show="visibleCollection(c)" class="tree-group">
        <div class="tree-node collection-node" @click="toggle(c.id)">
          <ChevronDown v-if="isExpanded(c.id)" :size="13"/>
          <ChevronRight v-else :size="13"/>
          <span class="node-name">{{ c.name }}</span>
          <button class="node-add" title="新建文件夹" @click.stop="emit('new-folder', c.id, null)"><Folder :size="12"/></button>
          <div class="node-menu-wrap">
            <button class="node-more" @click.stop="toggleMenu('c-'+c.id)"><MoreHorizontal :size="13"/></button>
            <div v-if="menuFor === 'c-'+c.id" class="context-menu" @click.stop>
              <button @click="emit('new-request', c.id, null); closeMenus()"><Plus :size="12"/> 新建请求</button>
              <button @click="emit('new-folder', c.id, null); closeMenus()"><Folder :size="12"/> 新建文件夹</button>
              <button @click="emit('rename-collection', c); closeMenus()"><Pencil :size="12"/> 重命名</button>
              <button class="danger" @click="emit('delete-collection', c); closeMenus()"><Trash2 :size="12"/> 删除集合</button>
            </div>
          </div>
        </div>

        <template v-if="isExpanded(c.id)">
          <FolderNode v-for="f in foldersOf(c.id, null)" :key="f.id"
                      :folder="f" :collection-id="c.id" :depth="1"
                      :folders="folders" :requests="filteredRequests"
                      :expanded="expanded" :query="query" :menu-for="menuFor" :active-tab-request-id="activeTabRequestId"
                      @toggle="toggle" @toggle-menu="toggleMenu" @close-menus="closeMenus"
                      @open-request="emit('open-request', $event)"
                      @new-request="(folderId: string) => emit('new-request', c.id, folderId)"
                      @new-folder="(parentId: string) => emit('new-folder', c.id, parentId)"
                      @rename-folder="emit('rename-folder', $event)" @delete-folder="emit('delete-folder', $event)"
                      @rename-request="emit('rename-request', $event)" @delete-request="emit('delete-request', $event)"
                      @duplicate-request="emit('duplicate-request', $event)"/>
          <div v-for="r in requestsOf(c.id, null)" :key="r.id" class="tree-node request-node"
               :class="{active: activeTabRequestId === r.id}" @click="emit('open-request', r)">
            <FileCode2 :size="13" class="req-icon"/>
            <span class="method-tag" :class="methodTone(r.method)">{{ r.method }}</span>
            <span class="node-name">{{ r.name }}</span>
            <div class="node-menu-wrap">
              <button class="node-more" @click.stop="toggleMenu('r-'+r.id)"><MoreHorizontal :size="12"/></button>
              <div v-if="menuFor === 'r-'+r.id" class="context-menu" @click.stop>
                <button @click="emit('rename-request', r); closeMenus()"><Pencil :size="12"/> 重命名</button>
                <button @click="emit('duplicate-request', r); closeMenus()"><Copy :size="12"/> 复制请求</button>
                <button class="danger" @click="emit('delete-request', r); closeMenus()"><Trash2 :size="12"/> 删除</button>
              </div>
            </div>
          </div>
        </template>
      </div>

      <div v-if="!collections.length" class="tree-empty">
        <Layers :size="20"/>
        <span>还没有集合</span>
        <button @click="emit('new-collection')">创建第一个集合</button>
      </div>
    </div>

    <div class="tree-footer">
      <button @click="emit('show-history')"><History :size="13"/> 请求历史</button>
      <button @click="emit('show-environments')"><Settings2 :size="13"/> 环境管理</button>
      <button @click="emit('show-variables')"><Braces :size="13"/> 全局变量</button>
    </div>
  </div>
</template>

<style scoped>
.collection-tree { display: flex; flex-direction: column; height: 100%; min-height: 0; border-right: 1px solid var(--line); background: var(--surface); }
.tree-title { display: flex; align-items: center; justify-content: space-between; padding: 12px 12px 8px; font-size: 12px; font-weight: 700; color: var(--ink); }
.tree-title span { display: inline-flex; align-items: center; gap: 6px; }
.tree-title button, .node-add { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 3px; border-radius: 5px; }
.tree-title button:hover, .node-add:hover { color: var(--brand); background: var(--soft); }
.tree-search { display: flex; align-items: center; gap: 6px; margin: 0 10px 8px; padding: 0 8px; height: 30px; border: 1px solid var(--line); border-radius: 7px; color: var(--muted); }
.tree-search input { flex: 1; min-width: 0; border: 0; background: transparent; color: var(--ink); font-size: 10px; outline: 0; }
.tree-scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 2px 6px; }
.tree-node { display: flex; align-items: center; gap: 5px; min-height: 27px; padding: 3px 6px; border-radius: 6px; font-size: 10px; color: var(--ink); cursor: pointer; position: relative; }
.tree-node:hover { background: var(--soft); }
.tree-node.active { background: var(--soft); color: var(--brand); }
.node-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.collection-node { font-weight: 600; margin-top: 4px; }
.req-icon { color: var(--muted); flex: 0 0 auto; }
.node-more { border: 0; background: transparent; color: var(--muted); cursor: pointer; padding: 2px; opacity: 0; }
.tree-node:hover .node-more { opacity: 1; }
.node-menu-wrap { position: relative; flex: 0 0 auto; }
.context-menu { position: absolute; right: 0; top: 22px; z-index: 30; min-width: 130px; background: var(--surface); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 8px 24px rgba(20,40,80,.14); padding: 4px; }
.context-menu button { display: flex; align-items: center; gap: 7px; width: 100%; border: 0; background: transparent; color: var(--ink); font-size: 10px; padding: 7px 8px; border-radius: 5px; cursor: pointer; text-align: left; }
.context-menu button:hover { background: var(--soft); }
.context-menu button.danger { color: var(--status-danger-fg); }
.method-tag { font-size: 8px; font-weight: 700; padding: 1px 4px; border-radius: 3px; background: var(--soft); color: var(--muted); min-width: 34px; text-align: center; }
.method-tag.get { color: var(--status-success-fg); }
.method-tag.post { color: var(--accent); }
.method-tag.put, .method-tag.patch { color: var(--status-warning-fg); }
.method-tag.delete { color: var(--status-danger-fg); }
.tree-empty { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 30px 12px; color: var(--muted); font-size: 10px; text-align: center; }
.tree-empty button { border: 1px solid var(--line); background: var(--surface); color: var(--brand); font-size: 10px; padding: 6px 12px; border-radius: 6px; cursor: pointer; }
.tree-footer { display: flex; flex-direction: column; gap: 2px; padding: 8px; border-top: 1px solid var(--line); }
.tree-footer button { display: flex; align-items: center; gap: 8px; border: 0; background: transparent; color: var(--muted); font-size: 10px; padding: 7px 8px; border-radius: 6px; cursor: pointer; text-align: left; }
.tree-footer button:hover { background: var(--soft); color: var(--brand); }
</style>
