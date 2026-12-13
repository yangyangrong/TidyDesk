# TidyDesk 开发与打包手册

本文说明如何从另一台全新 Mac 或 Windows 电脑还原 TidyDesk 项目、启动桌面调试窗口、构建本机安装包，以及通过 GitHub Actions 自动构建并发布 Windows/macOS 安装包。面向用户的安装包位于 GitHub Releases；Actions 页面里的临时 Artifacts 只用于构建检查和调试。

## 1. 项目做什么

TidyDesk 是本地优先的办公工具箱，使用 Vue 3 + TypeScript + Tauri 2 + Rust。当前代码已包含批量重命名、文件整理/查重、图片压缩/转换/水印/证件照换背景和 PDF 合并等本地工具；菜单可用状态不等同于目标平台安装包与全部样本已经验收。证件照换背景使用随包发布的 MODNet ONNX 模型与 ONNX Runtime 动态库。

技术结构：

- Vue 3 + TypeScript + Vite：界面、页面导航、表单、实时预览。
- Tauri 2：提供桌面窗口、系统对话框和平台打包。
- Rust：本地文件和图片处理、后台任务与进度事件；`ort` 调用本地 ONNX Runtime 完成人像抠图。
- npm/Cargo lock 文件：锁定两套依赖。
- GitHub Actions：由 Windows/macOS 云端构建机分别生成对应平台安装包。

这是一个安装型桌面应用。开发时使用 Tauri 窗口；Windows 用户收到 NSIS `.exe` 或 `.msi`，Mac 用户收到 `.dmg`（内含 `.app`）。

## 2. 仓库中应该包含什么

必须提交：`src/`、`src-tauri/`、`package.json`、`package-lock.json`、`Cargo.toml`、`Cargo.lock`、Tauri 配置、图标、README、文档与 GitHub Actions workflow。

不提交：`node_modules/`、`src-tauri/target/`、`dist/`、私钥、`.env`、代码签名证书。其他电脑运行 `npm ci` 和 Cargo 即可从锁文件还原依赖。

## 3. Mac 新电脑准备

1. 安装 Git、Node.js LTS。
2. 安装 Xcode Command Line Tools：

   ```bash
   xcode-select --install
   ```

   完成后运行 `xcode-select -p` 确认工具路径。
3. 安装 Rust stable：从 [rustup.rs](https://rustup.rs) 安装，之后重开终端；运行 `rustc --version`、`cargo --version` 检查。
4. 克隆仓库并运行：

   ```bash
   git clone https://github.com/yangyangrong/TidyDesk.git
   cd TidyDesk
   npm ci
   npm run dev
   ```

   `npm run dev` 会弹出 Tauri 原生桌面窗口；修改前端代码会热更新，修改 Rust 后会重新编译。第一次构建会下载 Rust crate 并编译，后续 Cargo 缓存会缩短启动时间。

## 4. 全新 Windows 电脑准备

建议使用 Windows 10/11 x64 开发机。

1. 安装 Git for Windows。
2. 安装 Node.js 官网当前 LTS（含 npm）。重开 PowerShell，运行 `node -v`、`npm -v` 检查。
3. 安装 Visual Studio 2022 Build Tools，安装器里勾选 **Desktop development with C++**。这是 Tauri/Rust MSVC 链接所需的编译环境。
4. 安装 Rustup（[官方安装页面](https://www.rust-lang.org/tools/install)），安装后在 PowerShell 执行：

   ```powershell
   rustup default stable-msvc
   rustc --version
   cargo --version
   ```

5. 确认 Microsoft Edge WebView2 Runtime。Windows 10 1803+ 与 Windows 11 通常已经包含；企业精简镜像或旧系统可能需要安装 [Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)。
6. 克隆与启动：

   ```powershell
   git clone https://github.com/yangyangrong/TidyDesk.git
   cd TidyDesk
   npm ci
   npm run dev
   ```

仓库地址为 `https://github.com/yangyangrong/TidyDesk.git`；若你使用 SSH，可换成 `git@github.com:yangyangrong/TidyDesk.git`。

MSI 构建另需 Windows Optional Features 里的 VBScript（通常默认启用）。如果只需要最常见的安装程序，优先生成 NSIS `.exe`。

## 5. 日常命令

```text
npm ci                  按 package-lock 还原前端依赖
npm run dev             启动 Tauri 桌面应用和前端热更新
npm run build           检查 TypeScript 并生产构建前端
npm run tauri info      查看 Tauri/Rust/系统依赖状态
npm run tauri icon <PNG> 由源 PNG 生成多平台应用图标
```

不要使用 `npm run dev:web` 来验收桌面集成；那只是 Vite 内部开发服务。

## 6. 本机安装包

### macOS `.app`/`.dmg`

```bash
npm ci
npm run tauri build -- --bundles app,dmg
```

查找 `src-tauri/target/release/bundle/macos/` 和 `.../dmg/`。DMG 作为下载交付时，用户打开磁盘映像并把 TidyDesk.app 拖入 Applications。

### Windows `.exe` / `.msi`

在 Windows PowerShell：

```powershell
npm ci
npm run tauri build -- --bundles nsis
```

安装程序在 `src-tauri/target/release/bundle/nsis/`，文件名带 `setup.exe`。双击后按照安装向导安装，之后从开始菜单启动。若需 MSI：

```powershell
npm run tauri build -- --bundles msi
```

Windows 的 MSI/WiX 构建必须在 Windows runner 上完成。NSIS 交叉构建虽然可配置，但官方文档将它标为带有额外限制的方案，不作为本项目默认发布路径。

### 证件照换背景的模型资源

证件照换背景使用本地 MODNet ONNX 模型和 ONNX Runtime 动态库，不要求用户安装 Python，也不在首次运行时联网下载。Tauri 会把 `bundle.resources` 中声明的文件放进安装包，因此模型和目标平台 Runtime 都属于发布产物。

当前资源约为：模型 25 MB；macOS arm64 Runtime 43 MB；Windows x64 Runtime 16 MB。平台资源拆分后，未压缩资源约为 macOS 68 MB、Windows 41 MB，最终安装包大小以 Actions 构建结果为准。当前 `tauri.conf.json` 同时列出 `.dylib` 和 `.dll`，正式发布前应改成平台专属资源配置，避免安装包携带无用的另一平台 Runtime。当前也没有 macOS Intel Runtime；如要支持 Intel Mac，需另外准备对应库。

发布前需在 Windows 和 macOS 安装包中分别确认模型与 Runtime 文件均存在、应用能离线加载，并记录模型来源/许可。若安装后出现模型加载错误，优先检查 Tauri resource 路径、动态库平台/架构是否匹配，不要让用户自行下载文件补装。

### 版本号

正式发布前同步更新以下位置的版本号：

- `package.json` 与 `package-lock.json`
- `src-tauri/tauri.conf.json`
- `src-tauri/Cargo.toml` 与 `src-tauri/Cargo.lock`

例如准备发布 `0.1.1` 时，在仓库根目录执行下面的命令更新 npm 的两个版本文件；然后把 Tauri 配置和 Cargo 清单里的版本也改成 `0.1.1`，最后让 Cargo 刷新锁文件：

```bash
npm version 0.1.1 --no-git-tag-version
# 手动将 src-tauri/tauri.conf.json 的 "version" 改为 "0.1.1"
# 手动将 src-tauri/Cargo.toml 的 package.version 改为 "0.1.1"
cd src-tauri
cargo check
cd ..
```

检查这几个文件里的版本号一致（tag 带 `v`，如 `v0.1.1`；程序版本不带 `v`）。提交代码之后再创建 tag。版本 tag 与应用内部版本不是同一个文件，两者要人为对应。已发布的版本号不要复用。

## 7. 正式发布：推送版本 Tag，自动生成安装包

本项目 `.github/workflows/release.yml` 仅在推送 `v*` 版本 tag 时触发，避免误从普通分支手动运行并创建错误版本。每个 tag 对应一个版本号，例如 `v0.1.1`。

### 首次发布前检查

- 确认 GitHub 仓库 Actions 已启用，workflow 文件在默认分支中。
- 确认 `.github/workflows/release.yml` 有 `contents: write` 权限。工作流使用 GitHub 自动提供的 `GITHUB_TOKEN`，不需要个人账号密码或 PAT。
- 目前的签名 Secrets 是可选配置：没配时可以用于早期测试，但 Windows 可能显示未知发布者提示，macOS 可能提示无法验证开发者。对外正式分发前再配置 Windows 代码签名，以及 Apple Developer ID 签名/公证凭据。
- 首次发布之前确认版本号在 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 和 `src-tauri/Cargo.lock` 中一致。版本号写 `0.1.1`，tag 写 `v0.1.1`。

### 每次发一个新版本

以下示例发布 `0.1.1`。在 Mac 项目目录打开终端：

1. 修改代码和版本号，并在本机至少完成一次桌面启动/构建检查。确认 README 与变更说明也已更新。
2. 提交并推送代码到 `main`。Tag 必须指向已经推送的完整代码提交：

   ```bash
   git status
   git add .
   git commit -m "chore: release v0.1.1"
   git push origin main
   ```

3. 给当前提交打版本 tag 并推送 tag：

   ```bash
   git tag v0.1.1
   git push origin v0.1.1
   ```

4. 打开仓库 **Actions**，进入这次 `Build desktop installers` 运行。等待 macOS、Windows 两个 job 都成功。任何一个失败，都先打开失败 job 查看日志；此时不要发布草稿。
5. 打开仓库 **Releases**。workflow 会创建一个 Draft Release，并把两个平台的构建文件上传到该版本的 **Assets**。检查版本、说明和文件后点击 **Publish release**。只有发布后，该版本才成为普通用户可见的正式下载版本。

工作流在 GitHub 云端的构建矩阵是：

- `macos-latest`：执行 `npm ci`，用 Tauri 构建 `.app` 和 `.dmg`。
- `windows-latest`：执行 `npm ci`，用 Tauri 构建 NSIS `.exe` 和 `.msi`。
- 两个平台运行在 GitHub 提供的云端 runner，不要求你在 Mac 上安装 Windows，也不要求先手动把安装包传到仓库。Windows `.exe` 只有 Windows runner 完成后才会出现。

### 用户从哪里下载和安装

发布后打开 [TidyDesk 最新正式版](https://github.com/yangyangrong/TidyDesk/releases/latest)，在页面的 **Assets** 中按操作系统选择：

- Windows：下载文件名带 `setup.exe` 的 NSIS 安装程序，双击并按向导安装。MSI 可作为企业部署或偏好 MSI 的用户选择。
- macOS：下载 `.dmg`，打开后把 `TidyDesk.app` 拖进 Applications（应用程序）。

这个链接会指向最新的**已发布稳定版**。草稿版不会成为最新版；如果新版本还在构建或尚未点击 Publish，用户仍会看到上一个正式版。

### “GitHub 下载最新版”是否等于应用内自动更新？

不是。当前配置负责在 GitHub 上生成并发布安装包，用户通过 Releases 页面下载安装。它还没有实现应用内“检查更新/一键升级”。以后要在 TidyDesk 内提示更新，需要另外接入 Tauri updater、生成更新签名密钥、托管更新清单，并在 Windows/macOS 分别验证升级和签名流程。

### 失败后如何处理

- 一个 job 失败：在 Actions 里查看日志，修复后提交新代码并使用新的版本号/tag，例如 `v0.1.2`。不要把已发布版本号重复用于不同代码。
- 构建成功但 Release 是 Draft：这是预期行为，检查 Assets 后手动点 Publish。
- 需要重跑同一个 commit：可以在 Actions 对失败 job 选择 **Re-run failed jobs**；只有修复了代码时才创建新版本号。
- 找不到 `.exe`/`.dmg`：先确认两个构建 job 都成功，再确认打开的是 **Releases → Draft/Published release → Assets**，不要只查看 Actions 的临时 Artifacts。

GitHub Actions 自带 `GITHUB_TOKEN`，工作流只需 `contents: write` 权限，不需要把个人 PAT 写入代码。若仓库策略限制创建 Release，检查仓库 Settings → Actions → General 的 workflow 权限。

## 8. 代码签名与安装提示

- **Windows**：不签名也可测试安装，但下载时可能显示未知发布者或 SmartScreen 警告。正式面向公众发布时，配置 Windows Authenticode 证书，在 GitHub Secrets 中保存证书与密码。
- **macOS**：直接给其他用户下载 `.dmg` 时，Developer ID 签名与 Apple 公证是正式发行要求。创建 Apple Developer ID Application 证书后，将证书和 App Store Connect 凭据以 GitHub Actions Secrets 提供给 workflow。不要提交 `.p12`、`.p8` 或密码到 Git。
- **本机试运行**：可以无公证打包自己验证；其他 Mac 可能仍需在隐私与安全设置中手动允许打开。Apple Developer 官方签名与公证流程见 Tauri 指南。
- **WebView2**：安装器默认可下载 bootstrapper，安装体积较小但首次安装需要网络。离线安装可以嵌入 WebView2 offline installer，体积会额外增加约 127 MB；只有明确需要离线部署时再选择。

## 9. 常见问题

### `cargo` 或 `rustup` 找不到

重开终端；macOS 可执行 `source "$HOME/.cargo/env"`，Windows 重新打开 PowerShell 或重启后再检查 PATH。

### Windows 提示 linker/MSVC 找不到

在 Visual Studio Installer 中确认已安装 **Desktop development with C++**，并将 Rust 默认 target 设为 MSVC：`rustup default stable-msvc`。

### Windows 桌面窗口启动失败或 WebView2 缺失

安装 Evergreen WebView2 Runtime，并确认安全策略未禁用 Edge WebView2。

### MSI 报 `light.exe` 或 VBScript 错误

Windows 设置 → 应用 → 可选功能 → 更多 Windows 功能，启用 VBScript；或者先使用 NSIS `.exe`。

### macOS 的依赖下载/编译很慢

这是首次 Cargo build 需下载数百个 crates 并编译 Tauri WebView 依赖导致的正常现象。保留 `Cargo.lock`，缓存 `src-tauri/target`，下一次运行会复用结果。

### tag 没有产生最新版

检查 tag 是否推送成功、workflow 对 tag 的触发是否生效、两个 runner 的错误日志、版本号是否与 tag 对应，以及 Actions 是否有创建 Release 的权限。

## 10. 官方资料

- [Tauri 2 前置依赖](https://v2.tauri.app/start/prerequisites/)
- [Tauri Windows 安装包](https://v2.tauri.app/distribute/windows-installer/)
- [Tauri macOS DMG](https://v2.tauri.app/distribute/dmg/)
- [Tauri macOS 签名与公证](https://v2.tauri.app/distribute/sign/macos/)
- [Tauri GitHub Actions 发布](https://v2.tauri.app/distribute/pipelines/github/)
