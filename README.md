# TidyDesk 轻办公工具箱

TidyDesk 是面向个人办公与开发场景的 Windows + macOS 本地桌面工具箱。首版重点解决文件批处理：从选择文件、配置命名规则、查看冲突预览，到异步执行、查看结果和本地任务记录，形成完整流程。

应用采用 Vue 3 + TypeScript 实现桌面交互界面，Tauri 2 提供系统窗口与桌面能力，Rust 负责本地文件处理。文件默认不上传；工具注册中心、统一任务管理和 SQLite 持久化是新增工具的基础链路。MVP 优先迁移批量重命名、文件分类整理和图片压缩。

## 当前有效产品与技术规范

- [产品需求文档](docs/PRD.md)
- [技术设计文档](docs/TDD.md)
- [开发说明](docs/DEVELOPMENT.md)（目录职责、新增工具流程、进度概览）
- [打包与发布](docs/RELEASE.md)（推 tag 出 exe/dmg、发布 Release、常见问题）

以上两份文档为当前版本的产品和技术依据。

## 项目现状

- 首页、工具中心、一级/二级分类导航、全局搜索、浅色/深色/跟随系统主题。
- Rust 工具注册中心；统一任务提交、进度/结果事件及 SQLite 任务记录。
- 8 个已实现工具（重命名、文件整理、重复文件隔离、图片压缩/转换/水印/证件照、PDF 合并）全部经 `submit_task` 统一执行，任务中心可见、可取消。
- 会改动文件的执行命令不再对外暴露，前端只保留只读查询与系统动作，杜绝绕过任务中心。
- 已按技术文档预留 `python-runtime/`、`builtin-tools/`、`extensions/` 目录并写明职责与协议，实现按阶段推进。
- Vue 前端生产构建已通过；Tauri 桌面开发窗口已在本机编译启动；`cargo test` 覆盖注册中心与分派表约束。
- GitHub Actions 发布流程已放入 `.github/workflows/release.yml`：推送 `v*` 版本 tag 后，会在 GitHub 云端构建 Windows `.exe`/`.msi` 与 macOS `.dmg`，生成草稿 Release。审核并发布后，用户可从 [GitHub 最新正式版](https://github.com/yangyangrong/TidyDesk/releases/latest)下载安装。当前尚未实现应用内自动更新。

## 项目目录

```text
TidyDesk/
├── .github/workflows/       # Windows/macOS 自动构建发布
├── src/                     # Vue 3 UI、路由、状态、页面
├── src-tauri/               # Rust 桌面端、命令、SQLite、模型与安装配置
├── python-runtime/          # 【预留】Python 统一 Runner 与受管脚本
│   ├── runner/              #   进程管理、JSON Lines 协议、超时与取消
│   └── scripts/             #   一个脚本 = 一个工具实现
├── builtin-tools/           # 【预留】内置工具规格与资源
│   ├── file/                #   重命名、分类整理、重复文件
│   ├── image/               #   压缩、转换、水印、证件照
│   ├── pdf/                 #   合并、拆分
│   ├── excel/               #   表格合并、CSV 清洗
│   └── text/                #   文本去重、批量替换
├── extensions/              # 【预留】第三方扩展（元数据、权限、隔离）
├── docs/                    # PRD、TDD、开发说明、UI 草图
├── scripts/                 # 构建辅助脚本
├── package.json             # 前端依赖及桌面开发命令
├── package-lock.json        # npm 锁定依赖
└── README.md
```

### 关于标记「预留」的目录

`python-runtime/`、`builtin-tools/`、`extensions/` 对应技术文档 §13 的目录建议，**当前只有 README，没有实现代码**。它们不是空占位，而是把契约先定下来：

- 每个目录的 README 说明了**职责边界、将来放什么、当前状态、验收标准**；
- `python-runtime/` 已写明 JSON Lines 协议（与 `src-tauri/src/contract.rs` 的 `WorkerRequest`/`WorkerEvent` 对齐）与安全边界；
- `builtin-tools/` 各分类 README 提供「工具 id → 现有 Rust 实现文件」的映射表。

先建目录再补实现，是为了避免后期返工——协议、命名、权限边界一旦有代码依赖就难改。

**两条结构约束：**

1. `builtin-tools/` **不能放 `.rs` 文件**。Tauri 只编译 `src-tauri/` 一个 crate，移出去会编译失败。工具实现仍在 `src-tauri/src/`。
2. 前端源码留在根 `src/`，不迁入 `frontend/`。Tauri CLI 用当前工作目录定位 `src-tauri/`，迁移会导致读不到 crate，并产生双 `package.json`、双 `node_modules`。技术文档 §13 也允许按构建要求调整目录。

详细说明见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。

## Mac 本机开发

Mac 上需准备 Node.js LTS、Xcode Command Line Tools 和 Rust stable。命令行工具可运行：

```bash
xcode-select --install
```

安装 Rust：[rustup.rs](https://rustup.rs)。然后在终端运行：

```bash
cd ~/Desktop/Project/TidyDesk
npm ci
npm run dev
```

`npm run dev` 启动的是 Tauri 桌面窗口和热更新调试服务，不要求用户去浏览器查看。也可以双击项目里的 `启动TidyDesk.command`。首次启动会下载并编译 Rust 依赖，后续启动会快很多。

## Windows 开发

在全新 Windows 10/11 开发机，安装：

1. Git for Windows：用于克隆仓库。
2. Node.js LTS（推荐使用官网当前 LTS）：提供 `node` 和 `npm`。
3. Visual Studio Build Tools 2022，并勾选 **Desktop development with C++** 工作负载。
4. WebView2 Runtime：Windows 10 1803+ 与 Windows 11 通常已内置；缺少时安装 Evergreen Runtime。
5. Rust：安装 rustup，然后打开 PowerShell 执行 `rustup default stable-msvc`。

安装完成后重开 PowerShell：

```powershell
git clone https://github.com/yangyangrong/TidyDesk.git
cd TidyDesk
npm ci
npm run dev
```

仓库地址：`https://github.com/yangyangrong/TidyDesk.git`。不要把 `node_modules`、`src-tauri/target` 从 Mac 拷到 Windows；它们是本机生成物。跨机器只需仓库源代码和锁文件，各系统重新安装依赖。不要把 `node_modules`、`src-tauri/target` 从 Mac 拷到 Windows；它们是本机生成物。跨机器只需仓库源代码和锁文件，各系统重新安装依赖。

## 构建安装包

常规打包不需要自己手写安装器脚本。Tauri CLI 按 `src-tauri/tauri.conf.json` 的设置调用系统工具生成安装包；CI 工作流则自动在各平台 runner 上完成构建。

### Mac 本地构建

```bash
cd ~/Desktop/Project/TidyDesk
npm ci
npm run tauri build
```

产物通常在 `src-tauri/target/release/bundle/` 下：macOS `.app` 应用包与 `.dmg` 磁盘映像。其他 CPU 架构可用目标三元组分别构建；Apple Silicon 为 `aarch64-apple-darwin`，Intel Mac 为 `x86_64-apple-darwin`。macOS 公网分发需要 Developer ID 签名和公证配置，否则用户首次打开时会看到系统安全提示。

### Windows 本地构建

只能在 Windows 本机环境最简单可靠地生成 Windows 安装包：

```powershell
cd TidyDesk
npm ci
npm run tauri build -- --bundles nsis
```

NSIS 生成可双击运行的 `*-setup.exe`。如果也需要企业 MSI：

```powershell
npm run tauri build -- --bundles msi
```

产物通常位于 `src-tauri/target/release/bundle/nsis/` 或 `.../msi/`。Windows 10/11 常见环境自带 WebView2；安装器默认可在缺少时下载 WebView2 bootstrapper。要做无网络离线安装包，需要把 WebView2 offline installer 纳入发行包，体积会明显增加。面向公众分发建议购买并配置 Windows 代码签名证书，降低 SmartScreen/未知发布者提示。

### 在 Mac 上取得 Windows `.exe`

Rust 有 Windows 交叉编译目标，但 Tauri 官方将 macOS/Linux 交叉编译 NSIS 视为有额外配置和限制的路径；MSI 的 WiX 构建需要 Windows。因此本项目采用 GitHub Actions：Mac 推代码、打版本 tag，GitHub 在 Windows runner 上生成 `.exe`/`.msi`，在 macOS runner 上生成 `.dmg`。不必为此额外购买 Windows 电脑。

## 发布最新版下载

1. 更新 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 中的版本号，保持一致。
2. 提交并推送代码到 GitHub。
3. 在仓库根目录创建并推送版本 tag，例如：

   ```bash
   git tag v0.1.1
   git push origin v0.1.1
   ```

4. GitHub Actions 自动构建 Windows 和 macOS 安装包，并创建 Draft Release。
5. 打开 GitHub 仓库 **Releases**，检查 workflow 上传的文件和版本说明，点击 Publish release。发布后用户可在 Release 页面下载最新 `.exe`/`.dmg` 安装。

`.github/workflows/release.yml` 中的 workflow 使用仓库内置的 `GITHUB_TOKEN`，通常不需要个人访问令牌。Windows 签名和 macOS 签名/公证密钥必须添加为 GitHub Actions Secrets，不能写入仓库。

## 依赖文件说明

- `package-lock.json`：锁定 Vue、Tauri JavaScript API、Vite 等 npm 依赖；新机器用 `npm ci` 还原。
- `src-tauri/Cargo.toml` 与 `Cargo.lock`：锁定 Rust/Tauri 依赖；Cargo 首次构建时自动下载。
- `src/`、`src-tauri/`、`python-runtime/`、`builtin-tools/`、`extensions/`、配置、图标、工作流、文档：项目源文件，应提交 Git。
- `node_modules/`、`src-tauri/target/`、`dist/`、`outputs/`、`work/`：可重新生成的本地构建与运行目录，不需要提交。

## 相关文档

- [产品需求文档](docs/PRD.md)：功能范围、页面、验收标准。
- [技术设计文档](docs/TDD.md)：架构分层、工具注册、任务中心、数据库、Python 适配器、目录建议、阶段规划。
- [开发说明](docs/DEVELOPMENT.md)：目录职责、结构约束、新增工具的固定流程、当前进度。
- [打包与发布](docs/RELEASE.md)：推 tag 自动构建 Windows `.exe`/`.msi` 与 macOS `.dmg`，发布到 GitHub Releases 的完整步骤。
- [python-runtime/README.md](python-runtime/README.md)：Python Runner 协议与安全边界。
- [builtin-tools/README.md](builtin-tools/README.md)：内置工具分类与实现映射。
- [extensions/README.md](extensions/README.md)：扩展结构与权限约束。
- UI 页面草图在 [docs/ui-mockups](docs/ui-mockups/)。
