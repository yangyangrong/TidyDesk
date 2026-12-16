export default {
  app: {
    name: 'TidyDesk',
    tagline: 'Light office toolbox',
    windowTitle: 'TidyDesk · Light Office Toolbox'
  },

  common: {
    close: 'Close',
    filesCount: '{n} files',
    successCount: '{n} succeeded',
    failedCount: '{n} failed'
  },

  nav: {
    home: 'Home',
    toolbox: 'Tool center',
    markdown: 'Markdown',
    personal: 'Personal',
    tasks: 'Task center',
    settings: 'Settings',
    searchTools: 'Search tools',
    moreSoon: 'More tools coming soon',
    collapse: 'Collapse sidebar',
    expand: 'Expand sidebar',
    allTools: 'All tools',
    favorites: 'Favorites',
    workflows: 'Workflows',
    myTools: 'My tools',
    extensions: 'Extensions'
  },

  topbar: {
    root: 'Office',
    home: 'Workbench',
    tool: 'Tool',
    tasks: 'Task center',
    about: 'About',
    localMode: 'Local mode',
    help: 'Help',
    switchTheme: 'Switch light/dark'
  },

  sidebar: {
    workspace: 'Local workspace',
    edition: 'Personal'
  },

  focus: {
    enter: 'Focus mode',
    exit: 'Exit focus',
    enterTooltip: 'Enter focus mode ({shortcut})',
    exitTooltip: 'Exit focus mode ({shortcut})'
  },

  groups: {
    file: 'File processing',
    image: 'Image processing',
    pdf: 'PDF & documents',
    table: 'Tables & data',
    text: 'Text processing',
    developer: 'Developer',
    more: 'More'
  },

  platform: {
    badge: 'Platform'
  },

  sections: {
    myTools: {
      custom: { title: 'Configured tools', desc: 'Combine existing capabilities with visual settings, no code.' },
      python: { title: 'Python script tools', desc: 'Handle complex file jobs with scripts run by the shared runner.' },
      imported: { title: 'Imported tools', desc: 'Bring in shared tool configs after permission checks.' },
      create: { title: 'Create a tool', desc: 'Start from a template and build your own tool.' },
      note: 'This module ships by phase; structure and entry are available first.'
    },
    workflows: {
      all: { title: 'All workflows', desc: 'Browse automation workflows available on this device.' },
      mine: { title: 'My workflows', desc: 'Manage the workflows you created and saved.' },
      create: { title: 'Create a workflow', desc: 'Chain tools in order to finish a whole job at once.' },
      runs: { title: 'Workflow runs', desc: 'Review results and timing of each workflow run.' },
      note: 'This module ships by phase; structure and entry are available first.'
    },
    extensions: {
      official: { title: 'Official extensions', desc: 'Capability extensions maintained and reviewed by us.' },
      installed: { title: 'Installed extensions', desc: 'See installed extensions and their versions.' },
      manage: { title: 'Manage extensions', desc: 'Enable, disable or remove extensions and review permissions.' },
      note: 'This module ships by phase; structure and entry are available first.'
    }
  },

  tools: {
    rename: { name: 'Batch rename', description: 'Rename files by rule and keep the originals' },
    organize: { name: 'Organize files', description: 'Sort files into folders by type and rules' },
    duplicates: { name: 'Find duplicates', description: 'Find duplicated content in a folder' },
    'image-compress': { name: 'Compress images', description: 'Batch compress images and control quality' },
    'image-convert': { name: 'Convert images', description: 'Convert between common image formats' },
    'image-watermark': { name: 'Add watermark', description: 'Batch add text watermarks with style control' },
    'image-watermark-remove': { name: 'Remove watermark', description: 'Select the area and repair the background locally' },
    'image-portrait-bg': { name: 'ID photo background', description: 'Switch ID photo background to white, blue or red' },
    'pdf-merge': { name: 'Merge PDF', description: 'Combine multiple PDFs into one file' },
    'pdf-split': { name: 'Split PDF', description: 'Split a PDF by page ranges' },
    'excel-merge': { name: 'Merge Excel', description: 'Merge multiple workbooks or sheets' },
    'csv-clean': { name: 'Clean sheet data', description: 'Remove empty rows, duplicates and fix formats' },
    'text-dedupe': { name: 'Dedupe text', description: 'Remove duplicate lines and tidy the text' },
    'text-json': { name: 'JSON tools', description: 'Format, minify and validate JSON, then save it' },
    'text-compare': { name: 'Compare text', description: 'Compare two texts side by side and spot the differences' },
    'text-replace': { name: 'Find and replace', description: 'Batch find and replace text' },
    'api-studio': { name: 'API Studio', description: 'API debugging workbench: request management, environments, variables and history' }
  },

  search: {
    placeholder: 'Search tools, e.g. batch rename, compress images…',
    noResults: 'No matching tools',
    hintSelect: '↑↓ to select',
    hintOpen: '↵ to open',
    hintClose: 'ESC to close',
    poweredBy: 'TidyDesk search'
  },

  home: {
    eyebrow: 'TIDYDESK · LOCAL TOOLBOX',
    heroTitle1: 'Hand the busywork',
    heroTitle2: 'to TidyDesk.',
    heroDesc: 'Everyday file chores, made simple. Organize, batch-process, and keep important files on your own computer.',
    getStarted: 'Get started',
    trustLocal: 'Processed locally',
    trustNoUpload: 'No uploads',
    artLabel: 'Your files stay local — simple and safe',
    popular: 'Popular tools',
    popularDesc: 'Pick a tool and make the busywork simple',
    viewAll: 'View all',
    recent: 'Recent',
    recentDesc: 'Where you left off',
    allRecords: 'All records',
    emptyRecent: 'No recent tasks yet',
    emptyRecentDesc: 'Finished runs will show up here',
    tryRename: 'Try batch rename',
    privacyChip: 'Privacy first',
    privacyTitle1: 'Your files,',
    privacyTitle2: 'only yours.',
    privacyDesc: 'Everything runs on this machine — no uploads, no cloud. Peace of mind for every important file.',
    localRun: '100% local',
    footer: 'TidyDesk · Light Office Toolbox',
    footerNote: 'Make work a little lighter'
  },

  tasks: {
    title: 'Task center',
    desc: 'File jobs you have finished on this device',
    clear: 'Clear history',
    clearConfirm: 'Clear all local task records?',
    summaryAll: 'All tasks',
    summarySuccess: 'Succeeded',
    summaryLocal: 'Local runs',
    recentTitle: 'Recent records',
    recentDesc: 'Stored on this device only',
    empty: 'No task records yet',
    emptyDesc: 'Records appear here after a batch rename or similar job.',
    openOutput: 'Open output folder',
    footTitle: 'History stays on this device',
    footDesc: 'Nothing is uploaded to any server, and you can clear it anytime.',
    sections: {
      running: { title: 'Running', desc: 'Jobs currently executing, cancelable at any time.' },
      history: { title: 'History', desc: 'File jobs you have finished on this device.' },
      failed: { title: 'Failed', desc: 'Jobs that failed, review the reason and retry.' },
      detail: { title: 'Task detail', desc: 'Per-file results of a single task.' }
      ,
      note: 'This module ships by phase; structure and entry are available first.'
    },
    detailPick: 'Pick a task to see details',
    detailPickDesc: 'Choose from recent tasks below, or open a record from the history.',
    detailNoItems: 'No per-file records',
    detailBack: 'Back to history',
    detailTask: 'Task',
    detailCreated: 'Created',
    detailStatus: 'Status',
    detailFiles: 'Files',
    detailOutput: 'Output folder'
  },

  favorites: {
    title: 'Favorites',
    desc: 'Keep frequently used tools one click away.',
    empty: 'No favorites yet',
    emptyDesc: 'Favorites arrive together with the tool center upgrade. For now, use all tools directly from the tool center.',
    go: 'Go to tool center'
  },

  about: {
    crumb: 'About',
    title: 'About TidyDesk',
    desc: 'A light toolbox that makes daily work lighter',
    tagline: 'Light office toolbox · Local-first desktop utility',
    version: 'Version {version} · Personal',
    privacy: 'Files are processed locally — simple and safe'
  },

  coming: {
    badge: 'In planning',
    fallbackName: 'More tools',
    fallbackDesc: 'More useful tools are on the way.',
    back: 'Back to workbench'
  },

  settings: {
    title: 'Settings',
    nav: {
      general: 'General',
      appearance: 'Appearance',
      privacy: 'Privacy',
      data: 'Data',
      shortcuts: 'Shortcuts',
      about: 'About TidyDesk'
    },
    general: {
      languageTitle: 'Language',
      languageDesc: 'Choose the display language. Changes apply immediately.',
      languageLabel: 'Display language',
      languageHint: 'System menus and installer text are not localized yet.',
      current: 'Current language'
    },
    appearance: {
      themeTitle: 'Theme',
      themeDesc: 'Choose how the app looks',
      light: 'Light',
      dark: 'Dark',
      system: 'System',
      fileTitle: 'File handling',
      fileDesc: 'Defaults for batch operations',
      safeDefault: 'Write to a new folder',
      safeDefaultDesc: 'Keep original files, avoid overwriting',
      keepHistory: 'Keep task records',
      keepHistoryDesc: 'Records only store file names, status and output path'
    },
    privacy: {
      title: 'Privacy and security',
      desc: 'Your files always stay local',
      body: 'TidyDesk processes files on this machine by default and never uploads their contents.'
    },
    data: {
      title: 'Local data',
      desc: 'Preferences and task records live on this device',
      clear: 'Clear task records',
      clearDesc: 'Delete history stored on this machine'
    },
    shortcuts: {
      title: 'Shortcuts',
      desc: 'Keyboard shortcuts for common actions',
      search: 'Search tools',
      searchDesc: 'Open any tool quickly',
      open: 'Open settings',
      openDesc: 'Menu bar “TidyDesk → Settings…”',
      close: 'Close dialog',
      closeDesc: 'Close search, settings or dialogs'
    },
    about: {
      tagline: 'Light office toolbox · Local-first desktop utility',
      version: 'Version {version} · Personal',
      privacy: 'Files are processed locally — simple and safe'
    }
  },

  status: {
    done: 'Done',
    partial: 'Partly failed',
    cancelled: 'Cancelled',
    running: 'Running'
  }
};
