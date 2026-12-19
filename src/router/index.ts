import {createRouter, createWebHashHistory} from 'vue-router';

export default createRouter({
    history: createWebHashHistory(),
    routes: [{
        path: '/',
        component: () => import('../views/ShellView.vue'),
        children: [
            {path: '', name: 'home', component: () => import('../views/HomeView.vue')},

            /* Markdown 编辑器：工作区型单页，不进工具中心（它不是批量任务） */
            {path: 'markdown', name: 'markdown', component: () => import('../views/MarkdownView.vue')},

            /* 工具中心：全部工具 / 我的收藏 / 分类（分类 id 与注册中心保持一致） */
            {path: 'tools', name: 'tools', component: () => import('../views/ToolCenterView.vue')},
            {path: 'tools/favorites', name: 'tool-favorites', component: () => import('../views/FavoritesView.vue')},
            {
                path: 'tools/:category(file|image|pdf|table|text|developer)',
                name: 'tool-category',
                component: () => import('../views/ToolCenterView.vue')
            },

            /* 自动化工作流 / 我的工具 / 扩展中心：结构与 PRD 一致，页面按阶段实现 */
            {path: 'workflows', redirect: '/workflows/all'},
            {
                path: 'workflows/:section(all|mine|create|runs)',
                name: 'workflows',
                component: () => import('../views/PlatformView.vue')
            },
            {path: 'my-tools', redirect: '/my-tools/custom'},
            {
                path: 'my-tools/:section(custom|python|imported|create)',
                name: 'my-tools',
                component: () => import('../views/PlatformView.vue')
            },
            {path: 'extensions', redirect: '/extensions/official'},
            {
                path: 'extensions/:section(official|installed|manage)',
                name: 'extensions',
                component: () => import('../views/PlatformView.vue')
            },

            /* 工具工作台 */
            {path: 'tool/organize', name: 'tool-organize', component: () => import('../views/OrganizeView.vue')},
            {path: 'tool/duplicates', name: 'tool-duplicates', component: () => import('../views/DuplicatesView.vue')},
            {path: 'tool/pdf-merge', name: 'tool-pdf-merge', component: () => import('../views/PdfMergeView.vue')},
            {path: 'tool/excel-merge', name: 'tool-excel-merge', component: () => import('../views/ExcelMergeView.vue')},
            {path: 'tool/text-dedupe', name: 'tool-text-dedupe', component: () => import('../views/TextDedupeView.vue')},
            {path: 'tool/text-json', name: 'tool-text-json', component: () => import('../views/TextJsonView.vue')},
            {path: 'tool/text-compare', name: 'tool-text-compare', component: () => import('../views/TextCompareView.vue')},
            {
                path: 'tool/image-compress',
                name: 'tool-image-compress',
                component: () => import('../views/ImageCompressView.vue')
            },
            {
                path: 'tool/image-convert',
                name: 'tool-image-convert',
                component: () => import('../views/ImageConvertView.vue')
            },
            {
                path: 'tool/image-watermark',
                name: 'tool-image-watermark',
                component: () => import('../views/WatermarkView.vue')
            },
            {
                path: 'tool/image-watermark-remove',
                name: 'tool-image-watermark-remove',
                component: () => import('../views/WatermarkRemoveView.vue')
            },
            {
                path: 'tool/image-portrait-bg',
                name: 'tool-image-portrait-bg',
                component: () => import('../views/PortraitBgView.vue')
            },
            {
                path: 'tool/api-studio',
                name: 'tool-api-studio',
                component: () => import('../views/ApiStudioView.vue')
            },
            {path: 'tool/:id', name: 'tool', component: () => import('../views/RenameView.vue')},

            /* 任务中心：正在运行 / 执行历史 / 失败任务 / 任务详情 */
            {path: 'tasks', redirect: '/tasks/history'},
            {path: 'tasks/detail/:id?', name: 'task-detail', component: () => import('../views/TaskDetailView.vue')},
            {
                path: 'tasks/:section(running|history|failed)',
                name: 'tasks',
                component: () => import('../views/TasksView.vue')
            },

            {path: 'about', name: 'about', component: () => import('../views/AboutView.vue')},
            {path: 'coming/:id', name: 'coming', component: () => import('../views/ComingView.vue')}
        ]
    }]
});
