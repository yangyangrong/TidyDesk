<script setup lang="ts">
import {
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode2,
  Folder,
  FolderOpen,
  MoreHorizontal,
  Pencil,
  Plus,
  Trash2
} from 'lucide-vue-next';
import type {ApiFolder, ApiSavedRequest} from '../../types/apiStudio';

const props = defineProps<{
    folder: ApiFolder;
    collectionId: string;
    depth: number;
    folders: ApiFolder[];
    requests: ApiSavedRequest[];
    expanded: Set<string>;
    query: string;
    menuFor: string | null;
    activeTabRequestId: string | null;
}>();
const emit = defineEmits<{
    (e: 'toggle', id: string): void;
    (e: 'toggle-menu', id: string, event?: Event): void;
    (e: 'close-menus'): void;
    (e: 'open-request', req: ApiSavedRequest): void;
    (e: 'new-request', folderId: string): void;
    (e: 'new-folder', parentId: string): void;
    (e: 'rename-folder', f: ApiFolder): void;
    (e: 'delete-folder', f: ApiFolder): void;
    (e: 'rename-request', r: ApiSavedRequest): void;
    (e: 'delete-request', r: ApiSavedRequest): void;
    (e: 'duplicate-request', r: ApiSavedRequest): void;
}>();

const isExpanded = (id: string) => props.expanded.has(id) || !!props.query.trim();
const children = () => props.folders.filter(f => f.collectionId === props.collectionId && f.parentId === props.folder.id);
const reqs = () => props.requests.filter(r => r.folderId === props.folder.id);
const methodTone = (m: string) => m.toLowerCase();
</script>

<template>
  <div class="folder-branch">
    <div class="tree-node folder-node" :style="{paddingLeft: (10 + depth * 12) + 'px'}" @click="emit('toggle', folder.id)">
      <ChevronDown v-if="isExpanded(folder.id)" :size="12"/>
      <ChevronRight v-else :size="12"/>
      <FolderOpen v-if="isExpanded(folder.id)" :size="13" class="folder-icon"/>
      <Folder v-else :size="13" class="folder-icon"/>
      <span class="node-name">{{ folder.name }}</span>
      <div class="node-menu-wrap">
        <button class="node-more" @click.stop="emit('toggle-menu', 'f-' + folder.id, $event)"><MoreHorizontal :size="12"/></button>
        <div v-if="menuFor === 'f-' + folder.id" class="context-menu" @click.stop>
          <button @click="emit('new-request', folder.id); emit('close-menus')"><Plus :size="12"/> 新建请求</button>
          <button @click="emit('new-folder', folder.id); emit('close-menus')"><Folder :size="12"/> 新建子文件夹</button>
          <button @click="emit('rename-folder', folder); emit('close-menus')"><Pencil :size="12"/> 重命名</button>
          <button class="danger" @click="emit('delete-folder', folder); emit('close-menus')"><Trash2 :size="12"/> 删除</button>
        </div>
      </div>
    </div>

    <template v-if="isExpanded(folder.id)">
      <FolderNode v-for="child in children()" :key="child.id"
                  :folder="child" :collection-id="collectionId" :depth="depth + 1"
                  :folders="folders" :requests="requests" :expanded="expanded" :query="query"
                  :menu-for="menuFor" :active-tab-request-id="activeTabRequestId"
                  @toggle="emit('toggle', $event)" @toggle-menu="(id: string, e?: Event) => emit('toggle-menu', id, e)"
                  @close-menus="emit('close-menus')" @open-request="emit('open-request', $event)"
                  @new-request="emit('new-request', $event)" @new-folder="emit('new-folder', $event)"
                  @rename-folder="emit('rename-folder', $event)" @delete-folder="emit('delete-folder', $event)"
                  @rename-request="emit('rename-request', $event)" @delete-request="emit('delete-request', $event)"
                  @duplicate-request="emit('duplicate-request', $event)"/>
      <div v-for="r in reqs()" :key="r.id" class="tree-node request-node"
           :class="{active: activeTabRequestId === r.id}" :style="{paddingLeft: (10 + (depth + 1) * 12) + 'px'}"
           @click="emit('open-request', r)">
        <FileCode2 :size="12" class="req-icon"/>
        <span class="method-tag" :class="methodTone(r.method)">{{ r.method }}</span>
        <span class="node-name">{{ r.name }}</span>
        <div class="node-menu-wrap">
          <button class="node-more" @click.stop="emit('toggle-menu', 'r-' + r.id, $event)"><MoreHorizontal :size="12"/></button>
          <div v-if="menuFor === 'r-' + r.id" class="context-menu" @click.stop>
            <button @click="emit('rename-request', r); emit('close-menus')"><Pencil :size="12"/> 重命名</button>
            <button @click="emit('duplicate-request', r); emit('close-menus')"><Copy :size="12"/> 复制请求</button>
            <button class="danger" @click="emit('delete-request', r); emit('close-menus')"><Trash2 :size="12"/> 删除</button>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.tree-node { display: flex; align-items: center; gap: 5px; min-height: 27px; padding-top: 3px; padding-bottom: 3px; border-radius: 6px; font-size: 10px; color: var(--ink); cursor: pointer; position: relative; }
.tree-node:hover { background: var(--soft); }
.tree-node.active { background: var(--soft); color: var(--brand); }
.node-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.folder-icon, .req-icon { color: var(--muted); flex: 0 0 auto; }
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
</style>
