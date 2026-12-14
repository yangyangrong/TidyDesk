<script setup lang="ts">
import {computed, ref, watch} from 'vue';
import {ChevronRight} from 'lucide-vue-next';
import {childCount, type JsonNode} from '../services/jsonTree';

const props = withDefaults(defineProps<{
  node: JsonNode;
  label?: string;
  index?: number;
  depth?: number;
  /** 展开到第几层（0 = 全部折叠，99 = 全部展开）。 */
  expandDepth?: number;
}>(), {depth: 0, expandDepth: 2});

const isContainer = computed(() => props.node.kind === 'object' || props.node.kind === 'array');
const count = computed(() => childCount(props.node));
const open = ref(props.depth < props.expandDepth);

watch(() => props.expandDepth, value => {
  open.value = props.depth < value;
});

function toggle() {
  if (isContainer.value && count.value > 0) open.value = !open.value;
}
</script>

<template>
  <div class="jt-node">
    <div class="jt-line" :class="{container: isContainer && count > 0}" @click="toggle">
      <span class="jt-caret-slot">
        <ChevronRight v-if="isContainer && count > 0" :size="11" class="jt-caret" :class="{open}"/>
      </span>

      <span v-if="label !== undefined" class="jt-key">"{{ label }}"<span class="jt-colon">: </span></span>
      <span v-else-if="index !== undefined" class="jt-index">{{ index }}</span>

      <template v-if="isContainer">
        <span class="jt-brace">{{ node.kind === 'object' ? '{' : '[' }}</span>
        <template v-if="count === 0">
          <span class="jt-brace">{{ node.kind === 'object' ? '}' : ']' }}</span>
        </template>
        <template v-else-if="!open">
          <span class="jt-summary">…</span>
          <span class="jt-brace">{{ node.kind === 'object' ? '}' : ']' }}</span>
          <span class="jt-count">{{ count }} 项</span>
        </template>
      </template>
      <span v-else class="jt-scalar" :class="node.kind">{{ node.raw }}</span>
    </div>

    <div v-if="isContainer && open && count > 0" class="jt-children">
      <JsonTree v-for="(entry, idx) in node.entries" :key="'k' + idx"
                :node="entry.value" :label="entry.key" :depth="depth + 1" :expand-depth="expandDepth"/>
      <JsonTree v-for="(item, idx) in node.items" :key="'i' + idx"
                :node="item" :index="idx" :depth="depth + 1" :expand-depth="expandDepth"/>
      <div class="jt-line jt-close">
        <span class="jt-caret-slot"/>
        <span class="jt-brace">{{ node.kind === 'object' ? '}' : ']' }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.jt-node {
  font: 10px/1.65 ui-monospace, SFMono-Regular, Menlo, monospace;
  color: var(--ink)
}

.jt-line {
  display: flex;
  align-items: baseline;
  gap: 2px;
  min-height: 16px
}

.jt-line.container {
  cursor: pointer;
  border-radius: 4px
}

.jt-line.container:hover {
  background: var(--soft)
}

.jt-caret-slot {
  flex: 0 0 12px;
  display: inline-flex;
  justify-content: center
}

.jt-caret {
  color: var(--muted);
  transform: translateY(2px);
  transition: transform .12s
}

.jt-caret.open {
  transform: translateY(2px) rotate(90deg)
}

.jt-key {
  color: #4179d1;
  white-space: pre
}

.jt-colon {
  color: var(--muted)
}

.jt-index {
  color: var(--muted);
  flex: 0 0 auto;
  min-width: 10px;
  text-align: right;
  font-size: 9px
}

.jt-index::after {
  content: ':';
  margin-left: 2px
}

.jt-brace {
  color: var(--muted)
}

.jt-summary {
  color: var(--muted)
}

.jt-count {
  color: var(--muted);
  font-size: 9px;
  margin-left: 4px
}

.jt-scalar {
  white-space: pre-wrap;
  word-break: break-all
}

.jt-scalar.string {
  color: #2f855a
}

.jt-scalar.number {
  color: #b9762f
}

.jt-scalar.boolean {
  color: #7a5af8
}

.jt-scalar.null {
  color: #8a94a6
}

.jt-children {
  margin-left: 5px;
  padding-left: 8px;
  border-left: 1px dashed var(--line)
}

.jt-close {
  color: var(--muted)
}

html[data-theme=dark] .jt-key {
  color: #9cc4ff
}

html[data-theme=dark] .jt-scalar.string {
  color: #7fd3a3
}

html[data-theme=dark] .jt-scalar.number {
  color: #e0b070
}

html[data-theme=dark] .jt-scalar.boolean {
  color: #b9a8ff
}
</style>
