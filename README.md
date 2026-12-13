# TidyDesk 轻办公工具箱

TidyDesk 是面向个人办公与开发场景的 Windows + macOS 本地桌面工具箱。首版重点解决文件批处理：从选择文件、配置命名规则、查看冲突预览，到异步执行、查看结果和本地任务记录，形成完整流程。

应用采用 Vue 3 + TypeScript 实现桌面交互界面，Tauri 2 提供系统窗口与桌面能力，Rust 负责本地文件处理。文件默认不上传；工具注册中心、统一任务管理和 SQLite 持久化是新增工具的基础链路。MVP 优先迁移批量重命名、文件分类整理和图片压缩。

## 当前有效产品与技术规范

- [产品需求文档](docs/PRD.md)
- [技术设计文档](docs/TDD.md)

以上两份文档为当前版本的产品和技术依据；旧方案文档仅作历史参考。

## 项目现状

- 首页、工具中心、一级/二级分类导航、全局搜索、浅色/深色/跟随系统主题。
- Rust 工具注册中心；统一任务提交、进度/结果事件及 SQLite 任务记录。
- 批量重命名、文件分类整理、图片压缩接入统一任务执行链路。
- 其他已实现工具暂时保留兼容入口，按 adapter 逐步迁移。
- Vue 前端生产构建已通过；Tauri 桌面开发窗口已在本机编译启动。
- GitHub Actions 发布流程已放入 `.github/workflows/release.yml`：推送 `v*` 版本 tag 后，会在 GitHub 云端构建 Windows `.exe`/`.msi` 与 macOS `.dmg`，生成草稿 Release。审核并发布后，用户可从 [GitHub 最新正式版](https://github.com/yangyangrong/TidyDesk/releases/latest)下载安装。当前尚未实现应用内自动更新。

## 项目目录

```text
TidyDesk/
├── .github/workflows/       # Windows/macOS 自动构建发布
├── docs/                    # 开发、打包、版本发布说明
├── src/                     # Vue 3 UI、路由、状态、页面
├── src-tauri/               # Rust 桌面端、命令、安装配置与图标
├── package.json             # 前端依赖及桌面开发命令
├── package-lock.json        # npm 锁定依赖
└── README.md
```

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
- `src/`、`src-tauri/`、配置、图标、工作流、文档：项目源文件，应提交 Git。
- `node_modules/`、`src-tauri/target/`、`dist/`：可重新生成的本地构建目录，不需要提交。

关于 Rust 本地工具、MODNet/ONNX Runtime 证件照处理、模型资源和平台安装包要求，见 [docs/TOOL_WORKER_ARCHITECTURE.md](docs/TOOL_WORKER_ARCHITECTURE.md)。

完整发版步骤、Windows/macOS 安装说明、Actions 失败排查和代码签名说明见 [docs/DEVELOPMENT_AND_RELEASE.md](docs/DEVELOPMENT_AND_RELEASE.md)。

给第一次发版使用的图形界面步骤见 [docs/GITHUB_RELEASE_GUIDE_BEGINNER.md](docs/GITHUB_RELEASE_GUIDE_BEGINNER.md)。

产品需求、UI 交互、当前工具范围、Rust/本地模型架构、迭代规划和可并行开发任务见 [docs/PRODUCT_EXECUTION_BLUEPRINT.md](docs/PRODUCT_EXECUTION_BLUEPRINT.md)。

每个侧栏菜单下的具体页面、功能规则、交互、模型行为、异常状态和验收条件见 [docs/MODULE_UI_FUNCTIONAL_SPEC.md](docs/MODULE_UI_FUNCTIONAL_SPEC.md)；基础 SVG 页面图在 [docs/ui-mockups](docs/ui-mockups/)。
