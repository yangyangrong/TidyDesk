# TidyDesk 打包与发布说明

本文回答一件事：**代码推到 GitHub 之后，怎么产出 Windows 的 `.exe` / `.msi` 和 macOS 的 `.dmg`，并让用户在 Releases 页面下载到。**

一句话概括：**不需要自己打包。** 打一个以 `v` 开头的 tag 推到 GitHub，云端会自动在 macOS 和 Windows 两台机器上构建安装包，并生成一个草稿 Release；你审核一下点发布，用户就能下载。

- 仓库：<https://github.com/yangyangrong/TidyDesk>
- 发布工作流：`.github/workflows/release.yml`
- 当前版本：`0.1.0`

---

## 1. 整条链路是怎么跑起来的

```
你本地                           GitHub Actions                        GitHub Releases
─────────                        ────────────────                      ────────────────
改版本号
git commit && git push  ───────▶  （main 分支只跑 rust.yml 测试，不出包）

git tag v0.1.0
git push origin v0.1.0  ───────▶  匹配 tag 'v*' → 触发 release.yml
                                  ├─ macos-latest   : app + dmg
                                  └─ windows-latest : nsis(.exe) + msi
                                            │
                                            ▼
                                  tauri-action 构建并上传 ──────────▶  草稿 Release（Draft）
                                                                     releaseDraft: true
                                                                             │
                                                                     你点 Publish
                                                                             ▼
                                                                  用户可下载的正式版
```

三个关键点，先记住：

1. **只有推 tag 才会出安装包。** 推 `main` 分支只跑 Linux 上的 `cargo build` + `cargo test`（`rust.yml`），不会产出 `.exe` / `.dmg`。
2. **tag 名必须以 `v` 开头**，`on.push.tags` 写的是 `'v*'`。写成 `0.1.0` 不会触发。
3. **构建完是草稿，不是正式版。** `releaseDraft: true` 意味着别人此时还看不到，必须你去 Releases 页面点 **Publish release**。

---

## 2. 发一次版的完整步骤

### 2.1 改版本号（三处必须一致）

```bash
# 1) 前端与 npm 版本
#    package.json → "version": "0.1.0"

# 2) Tauri 应用版本（决定安装包文件名与「关于」里显示的版本）
#    src-tauri/tauri.conf.json → "version": "0.1.0"

# 3) Rust crate 版本
#    src-tauri/Cargo.toml → version = "0.1.0"
```

三处不一致会出现「安装包叫 0.1.0、应用内显示 0.1.1」这类问题，**改版本时务必一起改**。

> `src-tauri/Cargo.lock` 里也会跟着变一行，属于正常现象，一并提交。

### 2.2 本地先自检

```bash
npm run build          # 前端类型检查 + 打包，必须通过
cd src-tauri && cargo test   # 注册中心/分派表约束测试，必须通过
```

这两步在 CI 里也会跑，但本地先过一遍能省掉「推了 tag 才发现编译失败、还得删 tag 重来」的麻烦。

### 2.3 提交并推送代码

```bash
git add -A
git commit -m "chore(release): v0.1.0"
git push origin main
```

**先推代码，再打 tag。** 顺序反了的话，tag 指向的是旧提交，打出来的包不含你刚改的代码。

### 2.4 打 tag 并推送

```bash
git tag v0.1.0
git push origin v0.1.0
```

这一步推送成功的瞬间，GitHub Actions 就开始构建了。

### 2.5 看构建进度

打开 <https://github.com/yangyangrong/TidyDesk/actions>，会看到一条名为 **Build desktop installers** 的运行记录，里面两个 job 并行：

| Job | 机器 | 产物 |
|---|---|---|
| build (macos-latest) | macOS | `.dmg` + `.app` |
| build (windows-latest) | Windows | `.exe`（NSIS 安装器）+ `.msi` |

首次构建大约 10–20 分钟（要下载 Rust 依赖并编译）；之后有 Rust 缓存，通常 5–10 分钟。

### 2.6 发布草稿

构建成功后，到 <https://github.com/yangyangrong/TidyDesk/releases> 会看到一条标着 **Draft** 的 Release，里面已经挂好了安装包。

1. 点进去，确认四个文件都在（见下一节的文件清单）
2. 编辑说明文字（`releaseBody` 现在是固定一句英文，可以直接改成中文更新日志）
3. 点 **Publish release**

发布后链接变成公开可访问：`https://github.com/yangyangrong/TidyDesk/releases/latest`。

---

## 3. Release 里会有哪些文件

文件名格式是 `产品名_版本_架构.后缀`，实际大概长这样（`0.1.0` 换成你的版本号）：

| 文件 | 平台 | 用途 |
|---|---|---|
| `TidyDesk_0.1.0_aarch64.dmg` | macOS（Apple 芯片 M1/M2/M3/M4） | 拖进「应用程序」安装 |
| `TidyDesk_0.1.0_x64.dmg` | macOS（Intel 芯片） | 同上，**当前配置下可能不存在**，见 §6.3 |
| `TidyDesk_0.1.0_x64-setup.exe` | Windows | NSIS 安装器，双击安装，**普通用户优先给这个** |
| `TidyDesk_0.1.0_x64_en-US.msi` | Windows | MSI 包，适合企业批量部署 / 组策略分发 |
| `*.app.tar.gz`、`*.sig` | — | 自动更新用的产物，当前未启用自动更新，可忽略 |

给用户的话术可以直接写：

> Windows：下载 `TidyDesk_x.x.x_x64-setup.exe`，双击安装。
> macOS：下载 `TidyDesk_x.x.x_aarch64.dmg`，打开后把 TidyDesk 拖进「应用程序」。

---

## 4. 本地自己打包（可选）

不依赖 CI，在自己电脑上出当前平台的安装包：

```bash
npm run tauri build
```

它会先执行 `beforeBuildCommand`（也就是 `npm run build`）再编译 Rust 并打包。产物位置：

```
src-tauri/target/release/bundle/
├── dmg/    TidyDesk_0.1.0_aarch64.dmg
├── macos/  TidyDesk.app
├── nsis/   TidyDesk_0.1.0_x64-setup.exe
└── msi/    TidyDesk_0.1.0_x64_en-US.msi
```

注意：**本地只能打出当前系统的包。** macOS 上打不出 `.exe`，Windows 上打不出 `.dmg`。要两个平台都有，只有走 CI，或者各找一台机器。

只想要某一类产物可以指定：

```bash
npm run tauri build -- --bundles dmg        # 只出 dmg
npm run tauri build -- --bundles nsis,msi   # 只出 exe 和 msi
npm run tauri build -- --bundles app        # 只出 .app，不打包安装器（调试用，最快）
```

---

## 5. 安装时的安全提示（未签名阶段必读）

当前仓库**没有配置代码签名证书**（`release.yml` 里那些 `APPLE_*` / `WINDOWS_CERTIFICATE*` secrets 都还没填）。所以：

### macOS

用户第一次打开会提示「无法打开，因为 Apple 无法验证」或「已损坏，应移到废纸篓」。两种解法：

```bash
# 方式一：命令行去掉隔离标记（最省事）
xattr -dr com.apple.quarantine /Applications/TidyDesk.app

# 方式二：系统设置 → 隐私与安全性 → 仍要打开
```

或者让用户**右键点 App → 打开**，也能绕过一次。

### Windows

会弹 SmartScreen「Windows 已保护你的电脑」，点 **更多信息 → 仍要运行** 即可。

这两段建议直接写进 Release 说明里，否则每个下载的人都会来问一遍。

### 想彻底解决

需要购买证书并配置 secrets：

| Secret | 用途 |
|---|---|
| `APPLE_CERTIFICATE` / `APPLE_CERTIFICATE_PASSWORD` | macOS 开发者 ID 证书（base64 的 .p12） |
| `APPLE_SIGNING_IDENTITY` | 证书名称，如 `Developer ID Application: xxx (TEAMID)` |
| `APPLE_ID` / `APPLE_PASSWORD` / `APPLE_TEAM_ID` | 公证（notarization），缺了仍会被 Gatekeeper 拦 |
| `WINDOWS_CERTIFICATE` / `WINDOWS_CERTIFICATE_PASSWORD` | Windows 代码签名证书（base64 的 .pfx） |

配好之后 `release.yml` 不需要改，它已经把这些变量透传给 `tauri-action` 了。

---

## 6. 常见问题

### 6.1 推了 tag，但 Actions 没跑

按顺序排查：

```bash
# tag 名是否以 v 开头
git tag --list

# tag 是否真的推上去了（本地有、远端没有是最常见的原因）
git ls-remote --tags origin
```

如果远端没有，补推：`git push origin v0.1.0`。

### 6.2 打错了 tag，想重来

```bash
# 删远端
git push --delete origin v0.1.0
# 删本地
git tag -d v0.1.0
# 修好代码后重新打
git tag v0.1.0 && git push origin v0.1.0
```

如果对应的草稿 Release 已经生成，去 Releases 页面把它删掉，否则新的一次构建会因为同名 Release 已存在而报错或产生两条记录。

### 6.3 只有 Apple 芯片的 dmg，Intel Mac 装不了

`macos-latest` 现在是 arm64 机器，只产出 `aarch64` 的包。要覆盖 Intel Mac，二选一：

- 矩阵里加一行 `macos-13`（Intel runner），产出 `x64.dmg`
- 或构建 universal 包：`args: --target universal-apple-darwin --bundles dmg`（体积约翻倍，但一个包装两种芯片）

### 6.4 安装包体积偏大

`tauri.conf.json` 的 `bundle.resources` 同时列了 macOS 和 Windows 的运行库：

```json
"resources": [
  "models/modnet.onnx",          // 25 MB
  "libs/libonnxruntime.dylib",   // 43 MB（macOS）
  "libs/onnxruntime.dll"         // 16 MB（Windows）
]
```

结果是**每个平台的安装包都多带一份另一个平台用不到的文件**。要瘦身需要按平台拆分资源配置（例如用 `tauri.macos.conf.json` / `tauri.windows.conf.json` 覆盖 `bundle.resources`），属于待办优化项。

### 6.5 仓库克隆很慢

`src-tauri/models/modnet.onnx`（25 MB）和 `src-tauri/libs/*`（43 MB + 16 MB）都提交在 Git 里，仓库体积不小。CI 每次都要 `actions/checkout` 拉一遍。如果以后要优化，可以改用 Release 附件 + 构建时下载，但会牺牲「clone 即可构建」的便利。

### 6.6 构建失败在 `npm ci`

检查 `package-lock.json` 是否和 `package.json` 同步提交。改了依赖只提交 `package.json`、忘了 lock 文件，CI 会直接失败。

### 6.7 macOS 构建卡在签名

没配证书时，`tauri-action` 会跳过签名（日志里有 warning），产物仍然生成。如果它报 `APPLE_SIGNING_IDENTITY` 相关错误，检查 secrets 是不是填了个空值——空字符串和「不存在」的处理不一样，空值建议直接删掉那个 env。

---

## 7. 发版前检查清单

- [ ] `package.json`、`tauri.conf.json`、`Cargo.toml` 三处版本号一致
- [ ] `npm run build` 通过
- [ ] `cargo test` 通过
- [ ] 代码已 push 到 `main`，且 tag 指向最新提交
- [ ] tag 名以 `v` 开头，且与版本号对应（`v0.1.0` ↔ `0.1.0`）
- [ ] Actions 两个 job 都绿
- [ ] 草稿 Release 里 `.dmg`、`-setup.exe`、`.msi` 齐全
- [ ] Release 说明里写清「macOS 首次打开需右键打开 / 去掉隔离标记」
- [ ] 点 **Publish release**

---

## 8. 相关文件

| 文件 | 作用 |
|---|---|
| `.github/workflows/release.yml` | 推 tag 后云端构建并生成草稿 Release |
| `.github/workflows/rust.yml` | 推 main / PR 时跑 Rust 编译与测试 |
| `src-tauri/tauri.conf.json` | 产品名、版本、`bundle.targets`（`nsis`/`msi`/`dmg`）、打包资源清单 |
| `package.json` | `npm run tauri build` 等命令入口 |
| [DEVELOPMENT.md](DEVELOPMENT.md) | 目录职责、结构约束、新增工具流程 |
