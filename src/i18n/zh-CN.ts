export default {
  app: {
    name: 'TidyDesk',
    tagline: '轻办公',
    windowTitle: 'TidyDesk'
  },

  common: {
    close: '关闭',
    filesCount: '{n} 个文件',
    successCount: '成功 {n}',
    failedCount: '失败 {n}'
  },

  nav: {
    home: '首页',
    toolbox: '工具中心',
    markdown: 'Markdown',
    personal: '个人',
    tasks: '任务中心',
    settings: '设置',
    searchTools: '搜索工具',
    moreSoon: '更多工具即将推出',
    collapse: '收起侧栏',
    expand: '展开侧栏',
    allTools: '全部工具',
    favorites: '我的收藏',
    workflows: '自动化工作流',
    myTools: '我的工具',
    extensions: '扩展中心'
  },

  topbar: {
    root: '轻办公',
    home: '工作台',
    tool: '工具',
    tasks: '任务中心',
    about: '关于',
    localMode: '本地模式',
    help: '帮助',
    switchTheme: '切换浅色/深色'
  },

  sidebar: {
    workspace: '本地工作空间',
    edition: '个人版'
  },

  focus: {
    enter: '专注模式',
    exit: '退出专注',
    enterTooltip: '进入专注模式（{shortcut}）',
    exitTooltip: '退出专注模式（{shortcut}）'
  },

  groups: {
    file: '文件处理',
    image: '图片处理',
    pdf: 'PDF 与文档',
    table: '表格与数据',
    text: '文本处理',
    developer: '开发辅助',
    more: '更多工具'
  },

  platform: {
    badge: '平台模块'
  },

  sections: {
    myTools: {
      custom: { title: '自定义配置工具', desc: '用可视化配置组合已有能力，不用写代码。' },
      python: { title: 'Python 脚本工具', desc: '用脚本处理复杂文件任务，由统一 Runner 执行。' },
      imported: { title: '导入的工具', desc: '导入他人分享的工具配置，经权限检查后使用。' },
      create: { title: '创建工具', desc: '从模板开始，创建一个属于自己的工具。' },
      note: '该模块按阶段规划推进，当前先提供结构与入口。'
    },
    workflows: {
      all: { title: '全部工作流', desc: '浏览本机可用的自动化工作流。' },
      mine: { title: '我的工作流', desc: '管理你创建和保存的工作流。' },
      create: { title: '创建工作流', desc: '把多个工具按顺序串起来，一次完成整套操作。' },
      runs: { title: '工作流运行记录', desc: '查看每次工作流执行的结果与耗时。' },
      note: '该模块按阶段规划推进，当前先提供结构与入口。'
    },
    extensions: {
      official: { title: '官方扩展', desc: '由官方维护并审核的能力扩展。' },
      installed: { title: '已安装扩展', desc: '查看本机已安装的扩展及其版本。' },
      manage: { title: '扩展管理', desc: '启用、停用或卸载扩展，并查看权限声明。' },
      note: '该模块按阶段规划推进，当前先提供结构与入口。'
    }
  },

  tools: {
    rename: { name: '批量重命名', description: '按规则批量整理文件名，保留原始文件' },
    organize: { name: '文件分类整理', description: '按类型和规则快速整理文件' },
    duplicates: { name: '重复文件查找', description: '查找文件夹中的重复内容' },
    'image-compress': { name: '图片压缩', description: '批量压缩图片并控制输出质量' },
    'image-convert': { name: '图片格式转换', description: '在常用图片格式之间转换' },
    'image-watermark': { name: '图片加水印', description: '给图片批量添加文字水印并控制样式' },
    'image-watermark-remove': { name: '图片去水印', description: '框选水印区域，本地修复背景，批量处理' },
    'image-portrait-bg': { name: '证件照换背景', description: '给单色背景证件照换成白/蓝/红底' },
    'pdf-merge': { name: 'PDF 合并', description: '将多个 PDF 合并为一个文件' },
    'pdf-split': { name: 'PDF 拆分', description: '按页码拆分 PDF 文件' },
    'excel-merge': { name: 'Excel 合并', description: '合并多个工作簿或工作表' },
    'csv-clean': { name: '表格数据清洗', description: '清理空行、重复项与格式' },
    'text-dedupe': { name: '文本去重', description: '快速去除重复行并整理文本' },
    'text-json': { name: 'JSON 工具', description: '美化、压缩并校验 JSON，支持保存文件' },
    'text-compare': { name: '文本比较', description: '左右对照，找出两份文本的差异' },
    'text-replace': { name: '批量查找替换', description: '在文本中批量查找和替换' },
    'api-studio': { name: 'API Studio', description: '接口调试工作台：请求管理、环境变量、变量替换与历史记录' }
  },

  search: {
    placeholder: '搜索工具，例如：批量重命名、图片压缩…',
    noResults: '没有找到匹配工具',
    hintSelect: '↑↓ 选择',
    hintOpen: '↵ 打开',
    hintClose: 'ESC 关闭',
    poweredBy: 'TidyDesk 搜索'
  },

  home: {
    eyebrow: 'TIDYDESK · LOCAL TOOLBOX',
    heroTitle1: '把琐碎工作，',
    heroTitle2: '交给轻办公。',
    heroDesc: '让日常文件处理简单一点。轻松整理、批量操作，重要文件始终留在你的电脑里。',
    getStarted: '开始使用',
    trustLocal: '本地处理',
    trustNoUpload: '无需上传文件',
    artLabel: '文件在本地，安心又简单',
    popular: '常用工具',
    popularDesc: '挑一个工具，让繁琐工作变简单',
    viewAll: '查看全部',
    recent: '最近使用',
    recentDesc: '你的工作足迹',
    allRecords: '全部记录',
    emptyRecent: '还没有最近任务',
    emptyRecentDesc: '完成一次工具操作后会显示在这里',
    tryRename: '试试批量重命名',
    privacyChip: '隐私优先',
    privacyTitle1: '你的文件，',
    privacyTitle2: '只属于你。',
    privacyDesc: '所有处理都在本机完成，不上传、不经过云端。安心整理每一份重要文件。',
    localRun: '100% 本地运行',
    footer: 'TidyDesk 轻办公工具箱',
    footerNote: '让工作轻一点'
  },

  tasks: {
    title: '任务中心',
    desc: '查看你在本机完成的文件处理任务',
    clear: '清除记录',
    clearConfirm: '清除全部本地任务记录？',
    summaryAll: '全部任务',
    summarySuccess: '成功处理',
    summaryLocal: '本地执行',
    recentTitle: '最近记录',
    recentDesc: '只保存在此设备',
    empty: '还没有任务记录',
    emptyDesc: '完成批量重命名等操作后，记录会出现在这里。',
    openOutput: '打开输出目录',
    footTitle: '任务记录保存在本机',
    footDesc: '这些信息不会上传到任何服务器，你可以随时清除。',
    sections: {
      running: { title: '正在运行', desc: '当前正在执行的工具任务，可随时取消。' },
      history: { title: '执行历史', desc: '查看你在本机完成的文件处理任务。' },
      failed: { title: '失败任务', desc: '执行失败的任务，可查看失败原因后重试。' },
      detail: { title: '任务详情', desc: '查看单个任务的逐项处理结果。' }
      ,
      note: '该模块按阶段规划推进，当前先提供结构与入口。'
    },
    detailPick: '选择一条任务查看详情',
    detailPickDesc: '从下方最近任务中选择，或回到执行历史点击「详情」。',
    detailNoItems: '没有逐项记录',
    detailBack: '返回执行历史',
    detailTask: '任务',
    detailCreated: '创建时间',
    detailStatus: '状态',
    detailFiles: '文件数',
    detailOutput: '输出目录'
  },

  favorites: {
    title: '我的收藏',
    desc: '收藏常用工具，随时快速打开。',
    empty: '还没有收藏的工具',
    emptyDesc: '收藏功能会随工具中心完善一起开放，现在可以先从工具中心直接使用全部工具。',
    go: '去工具中心'
  },

  about: {
    crumb: '关于',
    title: '关于 TidyDesk',
    desc: '轻办公工具箱，让日常工作轻一点',
    tagline: '轻办公工具箱 · 本地优先的桌面效率工具',
    version: '版本 {version} · 个人版',
    privacy: '文件在本地处理，安心又简单'
  },

  coming: {
    badge: '工具规划中',
    fallbackName: '更多工具',
    fallbackDesc: '更多实用工具即将推出。',
    back: '返回工作台'
  },

  settings: {
    title: '设置',
    nav: {
      general: '通用',
      appearance: '外观',
      privacy: '隐私与安全',
      data: '数据与记录',
      shortcuts: '快捷键',
      about: '关于 TidyDesk'
    },
    general: {
      languageTitle: '界面语言',
      languageDesc: '选择 TidyDesk 的显示语言，切换后立即生效。',
      languageLabel: '显示语言',
      languageHint: '系统菜单与安装包文案暂不随界面语言变化。',
      current: '当前语言'
    },
    appearance: {
      themeTitle: '主题外观',
      themeDesc: '选择应用的显示主题',
      light: '浅色',
      dark: '深色',
      system: '跟随系统',
      fileTitle: '文件处理',
      fileDesc: '批量操作时的默认行为',
      safeDefault: '默认输出到新文件夹',
      safeDefaultDesc: '保留原文件，避免误覆盖',
      keepHistory: '完成后保留任务记录',
      keepHistoryDesc: '任务记录仅保存文件名、状态和输出位置'
    },
    privacy: {
      title: '隐私与安全',
      desc: '你的文件始终留在本地',
      body: 'TidyDesk 默认在本机处理文件，不会上传你的文件内容。'
    },
    data: {
      title: '本地数据',
      desc: '应用偏好和任务记录保存在此设备',
      clear: '清除任务记录',
      clearDesc: '删除本机保存的历史记录'
    },
    shortcuts: {
      title: '快捷键',
      desc: '常用操作的键盘快捷方式',
      search: '搜索工具',
      searchDesc: '快速打开任意工具',
      open: '打开设置',
      openDesc: '菜单栏「TidyDesk → 设置…」',
      close: '关闭弹窗',
      closeDesc: '关闭搜索、设置或对话框'
    },
    about: {
      tagline: '轻办公 · 本地优先的桌面效率工具',
      version: '版本 {version} · 个人版',
      privacy: '文件在本地处理，安心又简单'
    }
  },

  status: {
    done: '已完成',
    partial: '部分失败',
    cancelled: '已取消',
    running: '处理中'
  }
};
