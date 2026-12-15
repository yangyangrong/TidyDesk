import {ref} from 'vue';

/**
 * 系统要求打开的 Markdown 路径（文件关联双击 / 拖到应用图标 / 最近文档唤起）。
 * App.vue 负责接收后切到 /markdown，MarkdownView 挂载后消费它。
 */
export const pendingOpenPath = ref<string | null>(null);
