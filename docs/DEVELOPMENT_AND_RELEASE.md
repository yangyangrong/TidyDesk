# TidyDesk 开发与打包手册

本文说明如何从另一台全新 Mac 或 Windows 电脑还原 TidyDesk 项目、启动桌面调试窗口、构建本机安装包，以及通过 GitHub Actions 自动构建最新版安装包。

## 1. 项目做什么

TidyDesk 是本地优先的办公工具箱。当前 MVP 以批量重命名为完整业务样例：用户选择文件、选择命名规则、查看每个新名称与冲突、确认输出位置，然后由 Rust 后端异步复制文件并回报进度。源文件不会被原位修改。

技术结构：

- Vue 3 + TypeScript + Vite：界面、页面导航、表单、实时预览。
- Tauri 2：提供桌面窗口、系统对话框和平台打包。
- Rust：本地文件处理、后台任务与进度事件。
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

### 版本号

正式发布前同步更新以下位置的版本号：

- `package.json` 与 `package-lock.json`
- `src-tauri/tauri.conf.json`
- `src-tauri/Cargo.toml` 与 `src-tauri/Cargo.lock`

确保版本号一致（例如 `0.1.1`），提交后再创建 tag `v0.1.1`。版本 tag 与应用内部版本并不是同一个文件；两者要人为对应。

## 7. Mac 推送，云端产出 Windows 与 Mac 安装包

本项目 `.github/workflows/release.yml` 在推送 `v*` tag 时触发：

- GitHub `macos-latest` runner 生成 `.app` 与 `.dmg`。
- GitHub `windows-latest` runner 生成 NSIS `.exe` 与 `.msi`。
- `tauri-apps/tauri-action` 把产物附加到 Draft Release。

发布顺序：

```bash
git add .
git commit -m "chore: prepare TidyDesk release v0.1.1"
git push origin main
git tag v0.1.1
git push origin v0.1.1
```

等仓库 **Actions** 页面两个平台 job 都成功后，进入 **Releases** 检查 Draft Release 中的安装文件，再点击 Publish。安装包即成为该版本的下载链接。Windows 的 `.exe` 只有 GitHub Windows runner 完成后才会出现；不能从 Mac 的 `target/` 目录里找到 Windows 产物。

GitHub Actions 自带短期 `GITHUB_TOKEN`，工作流只需 `contents: write` 权限，不需要把个人 PAT 写进代码。若组织策略限制创建 Release，需仓库管理员在 Settings → Actions → General 放开 workflow write permissions。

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
