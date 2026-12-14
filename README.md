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

目标：在一台全新的 Windows 10/11 电脑上，从零搭建环境并成功运行 TidyDesk。按下面顺序执行即可。

### 开始之前：先弄清楚三件事

1. **运行的不是普通网页。** `npm run dev` 会同时启动 Vite 开发服务和 Rust 后端，并弹出一个原生桌面窗口。窗口不出现 = 项目没跑起来，浏览器里看到页面也不算成功。
2. **必须装 Rust。** 后端是 Rust 写的，Tauri 会在本机编译它。只装 Node.js 是不够的。
3. **当前不需要 Python。** `python-runtime/`、`builtin-tools/`、`extensions/` 是预留目录，目前只有说明文档，运行项目不需要 Python 环境。

两种启动方式：

| 方式 | 命令 | 适合 |
|---|---|---|
| 命令行（推荐） | `npm run dev` | 出错信息完整，便于排查 |
| 双击批处理 | `启动TidyDesk.bat` | 日常使用，自动补装 npm 依赖 |

下文先讲命令行方式，再讲双击方式。

### 环境要求一览

| 依赖 | 作用 | 建议版本 | 验证命令 |
|---|---|---|---|
| Git | 获取源码、看更新 | 任意新版 | `git --version` |
| Node.js | 前端依赖与开发命令 | **20 LTS 或 22 LTS**（至少 18） | `node -v`、`npm -v` |
| Visual Studio Build Tools 2022（或装了 C++ 工作负载的完整 Visual Studio） | 提供 Rust 的 MSVC 链接器和 Windows SDK | 2022 / 2026 均可 | 见步骤 3 |
| WebView2 Runtime | 桌面窗口的网页内核 | Evergreen（最新） | 见步骤 4 |
| Rust | 编译 Tauri 后端 | `stable-x86_64-pc-windows-msvc` | `rustc -V`、`rustup show` |

> Windows 10 需 1803 或更高版本；Windows 11 均可。全程需要联网下载依赖，首次编译耗时较长。安装 Build Tools / Visual Studio 需要管理员权限。

### 步骤 1：安装 Git

1. 打开 <https://git-scm.com/download/win>，下载 Windows 版安装包。
2. 双击安装，选项保持默认，一路「Next」即可。
3. 打开新的 PowerShell，验证：

```powershell
git --version
```

输出类似 `git version 2.xx.x` 即成功。

### 步骤 2：安装 Node.js

1. 打开 <https://nodejs.org/>，下载 **LTS** 版本的 Windows 安装包（.msi）。
2. 双击安装，选项保持默认；安装程序会自动把 `node`、`npm` 加入 PATH。
3. **重开 PowerShell**（重要，否则 PATH 不生效），验证：

```powershell
node -v
npm -v
```

看到类似 `v22.x.x` 和 `10.x.x` 即成功。

注意：

- **必须是 18 及以上，建议 20 或 22。** 如果输出是 `v14.x.x`、`v16.x.x`，说明装的是旧版，请卸载旧版或调整 PATH 顺序。用 `where node` 可以看到当前到底用了哪个 Node，排在第一位的才是生效的那个。
- 提示符前面带 `(base)` 说明激活了 Conda 环境，它也可能把旧版 Node 排在 PATH 前面。可执行 `conda deactivate` 退出，再重开终端检查；或者安装 Node LTS 后确认 `where node` 第一行是新装的版本。
- 国内下载依赖慢的话，可以选配 npm 镜像（非必须）：

```powershell
npm config set registry https://registry.npmmirror.com
```

### 步骤 3：安装 Visual Studio Build Tools 2022

这一步**不是让你写 C++**，而是给 Rust 提供 Windows 上的链接器（`link.exe`）和 Windows SDK 头文件/库。Tauri 后端用 Rust 的 MSVC 工具链编译，缺了这些组件 `cargo build` 会直接报 `linker 'link.exe' not found`。只在编译时用到，装好后平时不用打开它。**开发阶段必装，不能跳过。**

1. 打开微软官方直链 <https://aka.ms/vs/17/release/vs_BuildTools.exe>（会跳转到微软下载站，下载一个几 MB 的安装引导程序 `vs_BuildTools.exe`）。
   - 若打不开，可到 <https://visualstudio.microsoft.com/downloads/> → 「Tools for Visual Studio / 全部下载」里找 Build Tools；该页面当前主推 2026 版，同样可用。
2. 双击运行下载的安装程序（需要管理员权限）。
3. 在「工作负载」页面勾选 **使用 C++ 的桌面开发（Desktop development with C++）**。右侧「安装详细信息」里确认包含：
   - MSVC C++ x64/x86 生成工具
   - Windows 11 SDK（10.0.22000.0 或更高）或 Windows 10 SDK
4. 点击「安装」，下载量较大（数 GB），耐心等待。安装结束后**重启电脑**。

> 如果电脑上已装完整的 Visual Studio 2022 / 2026，就不用再装生成工具：打开 Visual Studio Installer 点「修改」，只勾 **使用 C++ 的桌面开发** 工作负载即可。其他工作负载（ASP.NET 和 Web 开发、Node.js 开发、Python 开发等）与本项目无关，可以不勾，省下数 GB 下载量。勾上后右侧「安装详细信息」里确认 **MSVC C++ x64/x86 生成工具** 和 **Windows 11/10 SDK** 是勾上的，其余保持默认；不用切到「单个组件」标签手动逐个找。VS 2026 提供的是 MSVC 14.50/14.52 工具集，不是 14.3x，同样可用于编译本项目。

### 步骤 4：安装 WebView2 Runtime

Tauri 桌面窗口依赖微软 Edge 的 WebView2 内核。

1. Windows 11 和较新的 Windows 10 大多已内置。先到「设置 → 应用 → 安装的应用」搜索 `WebView2`，若能看到 **Microsoft Edge WebView2 Runtime** 就可跳过本步。
2. 没有则打开 <https://developer.microsoft.com/microsoft-edge/webview2/>，下载 **Evergreen Runtime** 的 x64 版本并安装（体积小，联网安装）。

### 步骤 5：安装 Rust（MSVC 工具链）

1. 打开 <https://rustup.rs/>，下载 `rustup-init.exe`。
2. 双击运行。如果它提示未找到 Visual Studio 构建工具，说明步骤 3 没装好，先回去装。
3. 出现选项时直接回车选择默认安装（default）。默认工具链就是 Windows MSVC 版本。
4. 重开 PowerShell，验证：

```powershell
rustc -V
cargo -V
rustup show
```

`rustup show` 的输出里，默认工具链应是 `stable-x86_64-pc-windows-msvc (default)`。

> 如果之前装过 GNU 版（显示 `stable-x86_64-pc-windows-gnu`），执行以下命令切到 MSVC：
>
> ```powershell
> rustup toolchain install stable-msvc
> rustup default stable-msvc
> ```

### 步骤 6：获取源码

在准备放项目的目录打开 PowerShell，执行：

```powershell
git clone https://github.com/yangyangrong/TidyDesk.git
cd TidyDesk
```

如果已经克隆过，直接进入项目目录即可。**不要把 Mac 上的 `node_modules` 或 `src-tauri/target` 拷到 Windows**，它们是各平台本地生成的产物；跨机器只需要源码和锁文件。

### 步骤 7：安装前端依赖

在项目根目录（`README.md` 所在目录）执行：

```powershell
npm ci
```

`npm ci` 会根据 `package-lock.json` 精确还原依赖，比 `npm install` 更适合第一次搭建。看到 `added xxx packages` 之类的输出即完成，目录下会生成 `node_modules/`。

> 如果报 `npm ci can only install packages when your package.json and package-lock.json are in sync`，说明两个文件不同步。临时用 `npm install` 装好即可；如果你在参与开发，记得把更新后的 `package-lock.json` 一并提交。

### 步骤 8：启动桌面开发窗口

```powershell
npm run dev
```

这一条命令内部按顺序做了这些事：

1. `predev` 钩子执行 `scripts/ensure-icon.mjs`：检查 `src-tauri/icons/source.png` 是否变化，变化才重新生成图标（避免无谓的 Rust 重编译）。
2. 执行 `beforeDevCommand`（即 `npm run dev:web`），在 `127.0.0.1:1420` 启动 Vite。
3. Tauri CLI 编译 Rust 后端，然后打开标题为 **TidyDesk 轻办公工具箱** 的桌面窗口。

终端里会先出现 Vite 的 `Local: http://127.0.0.1:1420/`，随后出现 Rust 编译输出。**首次启动要下载并编译所有 Rust 依赖，通常需要几分钟到十几分钟**，属于正常现象；之后启动会快很多。

看到桌面窗口、能正常点击左侧工具分类，就算运行成功。

停止方式：关闭桌面窗口，或在终端按 `Ctrl + C`。

### 步骤 9：改用双击启动（可选）

日常使用可以直接双击项目根目录的 `启动TidyDesk.bat`。它会：

1. 检查 `cargo` 是否可用，不可用则提示安装 Rust 和 Build Tools 后退出；
2. 若发现没有 `node_modules`，自动执行一次 `npm install`；
3. 执行 `npm run dev` 启动窗口。

注意：批处理里用的是 `npm install` 而非 `npm ci`，首次搭建仍建议按步骤 7 先手动执行一次 `npm ci`。另外双击运行时终端窗口会保持打开，若启动失败请把窗口里的报错截图留存。

### 步骤 10：只调试前端界面（可选）

如果只想改 UI 样式、不关心 Rust 功能，可以：

```powershell
npm run dev:web
```

然后浏览器打开 <http://127.0.0.1:1420/>。但这种方式**没有 Tauri 后端**，所有需要调用本地文件、任务中心的按钮都会失效，仅适合看布局和样式。

### 打包成 Windows exe（NSIS 安装器）

前置条件：步骤 1～5 的环境都已装好，且已执行过 `npm ci`。打包不需要手动准备图标或运行 Vite，Tauri CLI 会自己串起来。

在项目根目录执行：

```powershell
npm run tauri build -- --bundles nsis
```

这一条内部依次做四件事：

1. `pretauri` 钩子执行图标脚本（source.png 没变就跳过，见步骤 8）。
2. `beforeBuildCommand` 执行 `npm run build`：先 `vue-tsc` 类型检查，再 Vite 构建，产物在 `dist/`。
3. Tauri CLI 调用 `cargo` 以 release 模式编译 Rust 后端。
4. NSIS 把前端产物、Rust 可执行文件和资源打成安装包。

关于第 4 步的 NSIS 工具：首次打包时 Tauri 会自动联网从 GitHub 下载 `nsis-3.13.zip`（约 2.3 MB），解压并缓存到 `%LOCALAPPDATA%\tauri\NSIS-3.13`（即 `C:\Users\<用户名>\AppData\Local\tauri\NSIS-3.13`）。**这套工具只下载一次，以后打包直接复用，不会再下载。**

> 如果看到 `Downloading https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip` 之后报 `failed to bundle project: timeout: global`，这是**下载 NSIS 工具超时**，不是代码或编译出错——此时 Rust 其实已经编译好了 `src-tauri\target\release\tidydesk.exe`。国内访问 GitHub 不稳定，重跑一次命令往往就成功了。若反复超时，手动把工具放进缓存即可彻底绕过下载：
>
> 1. 用任意方式（浏览器、下载器或代理）下载 `nsis-3.13.zip`，官方地址同上。
> 2. 解压后把里面的 `nsis-3.13` 整个文件夹复制到 `%LOCALAPPDATA%\tauri\` 下，并**改名为 `NSIS-3.13`**，确保最终路径是 `%LOCALAPPDATA%\tauri\NSIS-3.13\NSIS.exe`（文件夹里应有 `NSIS.exe` 和 `makensis.exe`）。
> 3. 重新执行打包命令。Tauri 检测到缓存里的 `NSIS.exe` 校验通过，就会直接跳过下载。

首次打包要重新编译 release 版本，通常需要十几分钟；之后会快很多。成功后产物在：

```text
src-tauri/target/release/bundle/nsis/TidyDesk_0.1.0_x64-setup.exe
```

`TidyDesk_0.1.0_x64-setup.exe` 就是给普通用户下载安装的那个文件。只想要企业 MSI 时把参数换成 `--bundles msi`，两个都要用 `--bundles nsis,msi`。改了前端或 Rust 代码后重新执行同一条命令即可，产物会被覆盖。

### 安装包怎么装、装到哪里（当前配置）

`src-tauri/tauri.conf.json` 的 `bundle` 下已配置 `licenseFile` 和 `windows.nsis`，当前打包出来的安装包行为如下：

| 项目 | 当前配置 | 说明 |
|---|---|---|
| 安装包类型 | NSIS `-setup.exe` | 文件名带产品名、版本和架构 |
| 安装模式 | `perMachine` | 给这台电脑所有用户装，**双击会弹 UAC 要求管理员权限** |
| 默认安装目录 | `C:\Program Files\TidyDesk` | 64 位系统走 `Program Files`；安装向导里可改 |
| 许可协议页 | 有，「我接受 / 我不接受」两个单选按钮 | 默认两个都不选，必须手动点「我接受」才能继续；选「我不接受」装不了。协议正文是 `src-tauri/LICENSE.txt` |
| 开始菜单 | 创建 `TidyDesk` 快捷方式，直接放在开始菜单的程序列表里 | 默认不再额外建一层 `TidyDesk` 文件夹 |
| 桌面快捷方式 | 完成页勾选「创建桌面快捷方式」才会建 | 静默 `/S` 或被动 `/P` 安装时会自动创建 |
| 卸载 | 安装目录里有 `uninstall.exe`；「设置 → 应用 → 安装的应用」也能卸 | 卸载项写在本机注册表（HKLM），需要管理员权限 |
| 安装语言 | 简体中文（`nsis.languages: ["SimpChinese"]`） | 未开启语言选择界面 |
| WebView2 | 安装时若缺运行时，联网下载引导程序 | 未内嵌离线包，安装时需要网络 |
| 应用信息 | 名称 `TidyDesk`，版本 `0.1.0`，标识 `com.tidydesk.toolbox`，描述「本地办公工具箱」 | 这些值来自 `tauri.conf.json` 的 `productName` / `version` / `identifier` / `shortDescription` |

用户拿到 `-setup.exe` 后的实际体验：双击 → 弹 UAC 点「是」→ 若未签名弹 SmartScreen 点「更多信息 → 仍要运行」→ 欢迎页 → **许可协议页（必须选「我接受」才能点下一步）** → 选择安装位置（默认 `C:\Program Files\TidyDesk`）→ 安装 → 完成页可勾选创建桌面快捷方式和启动应用。它不是绿色单文件，安装后是一个目录加快捷方式，卸载走标准入口。

当前 `bundle` 配置片段（决定是否装到 Program Files、是否显示协议页）：

```json
"bundle": {
  "licenseFile": "LICENSE.txt",
  "windows": {
    "nsis": {
      "installMode": "perMachine",
      "installerHooks": "./windows/hooks.nsh",
      "languages": ["SimpChinese"]
    }
  }
}
```

- `licenseFile` 指向 `src-tauri/LICENSE.txt`，提供许可协议正文；有它才会出现协议页。
- `installMode: perMachine` 装到 `C:\Program Files\TidyDesk` 并要求管理员权限。想改回只给当前用户装、不要 UAC，改成 `currentUser`；`both` 让用户自己选，但需要管理员权限。
- `installerHooks` 指向 `src-tauri/windows/hooks.nsh`，里面定义 `MUI_LICENSEPAGE_RADIOBUTTONS`，把协议页设为「接受/不接受」双选、默认不选。要恢复成默认的单个「我同意」按钮，删掉该 hooks 配置及文件即可。
- 协议正文改 `LICENSE.txt`；按钮文字在 `windows/hooks.nsh` 里改。

改完配置要重新打包才会生效。版本号改动记得同步 `package.json`、`tauri.conf.json`、`Cargo.toml` 三处，发布流程见下方「发布最新版下载」。

### 本地自检

```powershell
npm run build                          # 前端类型检查 + 生产构建，产物在 dist/
cargo test --manifest-path src-tauri/Cargo.toml   # Rust 注册中心/分派表约束测试
```

两条都通过，说明代码状态健康。打包安装包的步骤见下方「构建安装包」。

### 常见问题速查

| 现象 | 原因与处理 |
|---|---|
| `node -v` 显示旧版本（v14/v16） | 系统里有多个 Node。用 `where node` 查看顺序，卸载旧版或把新版 Node 的安装目录移到 PATH 前面，然后重开终端 |
| PowerShell 提示 `npm.ps1 无法加载，因为禁止运行脚本` | 执行 `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`，然后重开终端 |
| `error: linker 'link.exe' not found` 或找不到 Windows SDK | 步骤 3 未完成。安装 Build Tools 2022，或在已有 Visual Studio 里勾选「使用 C++ 的桌面开发」，装完重启 |
| `rustup show` 显示 `windows-gnu` 工具链 | 按步骤 5 执行 `rustup toolchain install stable-msvc` 和 `rustup default stable-msvc` |
| `Port 1420 is already in use` | Vite 配置了 `strictPort`。关闭占用 1420 端口的程序，或先结束上一次未退出的开发进程 |
| `npm ci` 报 lock 文件不同步 | 临时改用 `npm install`；参与开发时把更新后的 `package-lock.json` 提交 |
| `npm ci` 报 `Cannot read property '@tauri-apps/api' of undefined` | 实际用的是 npm 6 / Node 14（错误日志里有 `using npm@6.14.18`），它不支持本项目的 v3 锁文件。按步骤 2 换成 Node 20/22 LTS，重开终端后用 `where node`、`npm -v` 确认生效的是新版；不要降级锁文件来迁就旧 npm |
| 首次 `npm run dev` 编译很久、卡在下载 crate | 正常。首次要下载并编译全部 Rust 依赖，保持联网等待，不要中途强关 |
| 窗口启动后白屏 | 确认终端里 Vite 地址 `127.0.0.1:1420` 可访问；检查是否有 Tauri 相关报错；重启终端重试 |
| 证件照/抠图功能不可用 | 检查 `src-tauri/libs/onnxruntime.dll` 与 `src-tauri/models/modnet.onnx` 是否存在（均在仓库中）；也可设置环境变量 `ORT_DYLIB_PATH` 指向 dll 的完整路径 |
| 提示缺少 WebView2 | 按步骤 4 安装 Evergreen Runtime |
| 打包报 `failed to bundle project: timeout: global`，卡在 `Downloading .../nsis-3.13.zip` | 首次打包要从 GitHub 下载 NSIS 工具，国内网络超时；Rust 已编译成功。重跑命令，或按「打包成 Windows exe」一节手动把 `NSIS-3.13` 放进 `%LOCALAPPDATA%\tauri\` |
| 打 MSI 报 `failed to run light.exe` | 启用 Windows 可选功能「VBSCRIPT」（设置 → 应用 → 可选功能 → 更多 Windows 功能），重启后再试 |
| 从 Mac 拷贝代码后编译异常 | 删除本机 `node_modules/` 和 `src-tauri/target/`，在 Windows 上重新执行 `npm ci` 和 `npm run dev` |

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
