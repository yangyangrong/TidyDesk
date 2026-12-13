# TidyDesk GitHub 打包发布流程（新手版）

本文按当前仓库配置说明：代码放到 GitHub 之后，如何让 GitHub 自动构建 Windows 和 macOS 安装包，以及用户在哪里下载。

- 仓库：https://github.com/yangyangrong/TidyDesk
- 自动打包配置：.github/workflows/release.yml

## 先记住四件事

| 名称 | 它是什么 | 用途 |
| --- | --- | --- |
| Code / main | 项目源代码 | 开发和保存代码 |
| Tag（版本标签） | 某个代码提交的版本标记，例如 v0.1.0 | 通知 GitHub 开始打包该版本 |
| Actions | GitHub 自动构建和日志页面 | 查看 Windows/macOS 构建进度 |
| Releases | 给用户下载的正式版本页面 | 下载 .exe、.msi、.dmg |

流程是：

    提交代码 → 创建并推送版本 Tag → GitHub Actions 自动打包 → 检查草稿 Release → 发布 → 用户下载

普通代码提交只更新源码，不会生成安装包。当前工作流只监听 v 开头的 Tag。GitHub 支持用 Tag 推送事件启动 Actions：
https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push

## 当前仓库状态（检查日期：2026-12-13）

- TidyDesk 源代码和自动打包配置已经在 GitHub 的 main 分支。
- release.yml 已配置 Windows 和 macOS 两个云端构建任务。
- GitHub Releases 还没有正式版本，因此目前没有可下载的安装包。
- 当前应用版本是 0.1.0。第一次发布可以用 v0.1.0，但先确认这个 Tag 没有被使用；已使用的 Tag 不要复用。
- 发版前要让本机代码与 GitHub 最新 main 同步，并确认本机未提交改动都已检查和保存。不要把旧代码或不清楚的本地文件直接发布。
- Actions 中曾出现一个单独的 Rust 检查失败：它在仓库根目录找不到 Cargo.toml，因为 Rust 工程在 src-tauri/。那不是 Windows/macOS 安装包构建；安装包任务叫 Build desktop installers。

## GitHub 会替你做什么

release.yml 启动两个云端构建任务：

1. macOS runner 构建 .app 和 .dmg。
2. Windows runner 构建 NSIS .exe 和 .msi。
3. 两边把产物上传到同一个 Draft Release。
4. 你检查文件和说明，再点击 Publish release。

不需要在 Mac 上安装 Windows，也不需要手动把安装文件放到源码目录。

## 第一次发布：图形界面操作

推荐使用 GitHub Desktop 创建并推送 Tag。GitHub 官方说明它支持管理和推送 Tags：
https://docs.github.com/en/desktop/managing-commits/managing-tags-in-github-desktop

1. 打开 GitHub Desktop，选择 TidyDesk 仓库。
2. 选择 main 分支，点击 Fetch origin，确认已经取得 GitHub 上的最新代码。
3. 如果工作区显示本地修改，先确认这些改动是什么；不要为了打包而把不相关的文件顺手提交。
4. 打开 History，确认你要发布的最新 main 提交。
5. 在 Branch 菜单选择 Create Tag，输入一个唯一版本号，例如 v0.1.0。
6. 按 GitHub Desktop 提示把这个 Tag 推送到 GitHub（Push origin / Publish tag）。
7. Tag 推上去后，GitHub 才会开始自动构建。

如果本机 main 还落后于 GitHub，先同步代码，再对正确的提交创建 Tag。不要给旧提交打版本标签。

## 终端操作（本机已同步且工作区干净时）

在 Mac 的终端执行：

    cd ~/Desktop/Project/TidyDesk
    git status
    git fetch origin
    git checkout main
    git pull --ff-only origin main
    git tag v0.1.0
    git push origin v0.1.0

如果 v0.1.0 已被使用，换一个从未用过的版本号。如果 git push 报 GitHub 用户名或认证错误，先在 GitHub Desktop 登录并配置本机 Git 凭据，再重试。代码必须先在 main 上，Tag 才是指向正确代码。

## 查看打包进度

1. 打开仓库 Actions：https://github.com/yangyangrong/TidyDesk/actions
2. 选择 Build desktop installers。
3. 点击由新 Tag 触发的运行。
4. 等 Windows 和 macOS 两个任务都显示成功（绿色勾）。
5. 如果有任务失败，进入失败任务查看日志；先修复问题，不要发布不完整的草稿。

名为 Rust 的其他任务和安装包任务是分开的，检查时要选 Build desktop installers。

## 检查并发布安装包

构建成功后，打开仓库 Releases。进入对应版本的 Draft Release，检查标题、说明和 Assets 文件：

- Windows 应有 .exe（以及 .msi）。
- macOS 应有 .dmg。

确认文件齐全后点击 Publish release。工作流默认先建立草稿，草稿不是可供用户下载的正式版本。GitHub 的 Release 说明见：
https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository

## 用户下载和安装

正式发布后，下载入口是：

    https://github.com/yangyangrong/TidyDesk/releases/latest

- Windows：下载文件名带 setup.exe 的安装程序，双击并按向导安装。
- macOS：下载 .dmg，打开后把 TidyDesk.app 拖进 Applications（应用程序）。

latest 会指向最新的已发布稳定版；未发布的 Draft 不会成为最新版。

## 后续版本与签名

后续版本按“更新代码和版本号 → 推送 main → 创建新 Tag → 查看 Actions → 检查 Draft → Publish”重复操作。Tag 写 v0.1.1，应用版本写 0.1.1，已发布的版本号不要复用。

当前项目尚未改成单一版本来源；发布 0.1.1 等后续版本前，按当前开发手册核对 package.json、package-lock.json、src-tauri/tauri.conf.json、src-tauri/Cargo.toml、src-tauri/Cargo.lock 中的应用版本。第一次 v0.1.0 发布不需要改当前版本号。

签名凭据目前只是预留项。未签名安装包可用于早期自测；面向用户正式发布时，Windows 可能显示未知发布者提示，macOS 应配置 Developer ID 签名与 Apple 公证。证书和密码放在 GitHub Actions Secrets，绝不提交到仓库。

当前流程只负责从 GitHub 下载最新版，还没有应用内自动更新功能。

## 官方参考

- GitHub Actions 的 Tag 触发：https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push
- GitHub Desktop 管理 Tag：https://docs.github.com/en/desktop/managing-commits/managing-tags-in-github-desktop
- GitHub Release 管理：https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository
- Tauri GitHub Actions 发布：https://v2.tauri.app/distribute/pipelines/github/

