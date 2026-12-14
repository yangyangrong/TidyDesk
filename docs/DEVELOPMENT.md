# TidyDesk 开发说明

本文说明目录职责、预留目录的用途，以及新增工具时的固定流程。产品与技术依据见 [PRD.md](PRD.md) 与 [TDD.md](TDD.md)。

## 目录职责

```text
TidyDesk/
├── src/                     # Vue 3 前端：页面、组件、路由、状态、i18n
├── src-tauri/               # Rust 桌面端：命令、工具实现、SQLite、安装配置
│   ├── src/                 # Rust 源码（扁平模块，见下方说明）
│   ├── models/              # ONNX 模型（modnet.onnx）
│   ├── libs/                # ONNX Runtime 动态库（按平台）
│   └── migrations/          # SQLite 建表脚本
├── python-runtime/          # 【预留】Python 统一 Runner 与受管脚本
│   ├── runner/              #   进程管理、协议编解码、超时与取消
│   └── scripts/             #   一个脚本 = 一个工具实现
├── builtin-tools/           # 【预留】内置工具规格与资源
│   ├── file/ image/ pdf/ excel/ text/
├── extensions/              # 【预留】第三方扩展
├── docs/                    # PRD、TDD、开发说明、UI 草图
├── scripts/                 # 构建辅助脚本（图标生成等）
├── package.json             # 前端依赖与开发命令
├── vite.config.ts
└── tsconfig.json
```

带「预留」的目录**当前没有实现代码**，只包含 README 说明职责、协议与验收标准。它们对应 TDD §13 的目录建议与 §14 的阶段规划，先立契约、后补实现。

## 三个必须遵守的结构约束

### 1. 前端源码留在根目录 `src/`，不迁入 `frontend/`

TDD §13 建议使用 `frontend/`，但实测有硬约束：

- Tauri CLI 通过**当前工作目录**定位 `src-tauri/`。在 `frontend/` 下执行 `tauri info` 时，Packages / Plugins / App 三块全部为空，读不到 crate。
- 若强行迁移，必须拆成两份 `package.json`、两份 `node_modules`、两份 lockfile，CI 与启动脚本都要改，长期维护成本高于目录整齐带来的收益。

TDD §13 本身也写明「最终项目可以根据 Tauri 实际构建、资源打包和运行时加载要求调整目录」。因此这里保持 `src/`，**模块职责不变，只是物理位置不同**。

### 2. `builtin-tools/` 不能放 `.rs` 文件

Tauri 只编译 `src-tauri/` 这一个 crate。把 Rust 模块移出 `src-tauri/src/` 会直接编译失败。

所以 `builtin-tools/` 承载的是**规格文档、样本、模板**，实现代码仍在 `src-tauri/src/`。各分类 README 中有「工具 → Rust 文件」的对应表。

### 3. `models/`、`libs/` 留在 `src-tauri/`

`tauri.conf.json` 的 `bundle.resources` 路径以 `src-tauri/` 为基准。搬走需同步改 `resources` 与 `portrait_bg.rs` 的资源定位，属打包风险改动，需双平台验证后单独进行。

## Rust 模块划分

当前是扁平单文件（TDD §5 建议的分层尚未落地）：

| 文件 | 职责 |
|---|---|
| `main.rs` | Tauri 入口、命令注册、插件初始化 |
| `contract.rs` | 统一契约：Task/Progress/Result/错误码、Python 协议类型 |
| `registry.rs` | 工具注册中心（分类、清单、能力、别名） |
| `task.rs` | 统一任务提交与 runner 分派 |
| `storage.rs` | SQLite 存储（tasks / task_items / settings） |
| `organize.rs` | 文件分类整理 |
| `duplicates.rs` | 重复文件清理 |
| `image_compress.rs` | 图片压缩（含共享取消表） |
| `image_convert.rs` / `watermark.rs` / `portrait_bg.rs` | 图片转换 / 水印 / 证件照 |
| `pdf_merge.rs` | PDF 合并 |

## 新增一个工具的固定流程

1. **写规格**：在 `builtin-tools/<分类>/` 下补 `README` 或 `<tool-id>.md`，明确输入、输出、进度、取消、错误码。
2. **注册**：在 `src-tauri/src/registry.rs` 的 `TOOLS` 中加入 `ToolManifest`（id、分类、版本、来源、executor、**task_runner**）。
3. **实现**：在 `src-tauri/src/` 新建模块，写处理逻辑，**不要自己开线程池或自己写库**。
4. **接入任务中心**：在 `task.rs` 的 `execute_runner` 加一个分支，并在 `SUPPORTED_RUNNERS` 里登记 key；复用 `TaskRequest` → `RunOutcome`，进度用 `EVENT_TASK_PROGRESS` 上报。
5. **写页面**：在 `src/views/` 新建工作台视图，路由挂到 `src/router/index.ts`，i18n 补 `tools.<id>.name/description`。
6. **验证**：`npm run build` + `cargo test` 通过；桌面端跑一次真实文件；任务中心能看到记录；取消可用。

> **架构红线：任何会改动文件的操作都必须走 `submit_task`，不允许前端直连工具原生命令。**
> 这条现在由测试守护（`cargo test`）：
> - `enabled_tools_must_declare_task_runner`：启用的工具必须有 runner key；
> - `registry_runners_are_all_implemented`：runner key 必须在分派表里实现；
> - `task_runner_keys_are_unique`、`category_ids_are_unique`：key 不重复。
>
> 例外说明：只读查询（`probe_*` / `estimate_*` / `scan_*` / `preview_*` / `export_*`）与「撤销隔离」这类回滚动作不产生输出目录，仍以普通命令暴露，不进任务中心。

## 常用命令

```bash
npm ci                 # 安装依赖
npm run dev            # 启动 Tauri 桌面开发窗口
npm run dev:web        # 只启动 Vite（浏览器调试 UI）
npm run build          # 前端生产构建，产物到 dist/
npm run tauri build    # 打安装包，产物在 src-tauri/target/release/bundle/
```

## 当前进度概览

| 能力 | 状态 |
|---|---|
| 注册中心、分类、搜索 | ✅ |
| 统一任务中心（提交/进度/取消/历史/详情） | ✅ 12 个已实现工具全部接入 |
| 批量重命名、文件整理、图片压缩 | ✅ 走统一执行器 |
| 重复文件隔离、图片转换/水印/证件照、PDF 合并 | ✅ 已迁入统一执行器 |
| 文本去重（按行，保留首次/末次，可去空格/忽略大小写/保留空行） | ✅ 已接入；粘贴仅只读预览、不生成文件 |
| JSON 工具（美化/压缩/校验，保序保真；粘贴可保存，文件批量走任务中心） | ✅ 已接入；保存走 `export_json_text` 导出例外 |
| 文本比较（行级 + 行内词级，折叠相同行、上下差异跳转；粘贴只读预览） | ✅ 已接入；粘贴导出走 `export_compare_report` 导出例外，文件模式经任务中心生成报告 |
| Markdown 编辑器（分栏实时渲染、专注模式、大纲、粘贴截图落 assets） | ✅ 工作区型单页 `/markdown`，**不进任务中心**；单文档读写走 `export` 类例外 |
| 执行命令不再对外暴露（无旁路） | ✅ 只保留只读查询与系统动作 |
| 设置持久化到 SQLite | ❌ 仍用 localStorage |
| 收藏、启用/停用、工具详情页 | ❌ |
| 任务日志、失败重试 | ❌ |
| 配置式自定义工具 | ❌ 阶段四 |
| Python Runner | ❌ 阶段五，目录已预留 |
| 工作流引擎与编辑器 | ❌ 阶段五 |
| 扩展中心 | ❌ 阶段六，目录已预留 |

## 打包与发布

本地打包用 `npm run tauri build`，产物在 `src-tauri/target/release/bundle/`。正式发版不要手动打包：推一个 `v*` tag 到 GitHub，云端会同时构建 Windows `.exe`/`.msi` 与 macOS `.dmg` 并生成草稿 Release。完整步骤、产物命名、签名说明与常见问题见 [RELEASE.md](RELEASE.md)。
