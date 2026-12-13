# TidyDesk 工具执行进程设计

## 结论

TidyDesk 不会把所有业务都塞进 Vue，也不会为了“有后台”而让每个小功能启动 Python。

- 文件名规则、路径校验、复制/移动等适合系统 API 的功能由 Rust/Tauri 执行。当前批量重命名已经由 Rust 命令处理。
- 图片压缩、PDF、Excel 等依赖成熟 Python 库或需要单独运行时的工具，采用**按需启动的 Python Worker Sidecar**。它是随 TidyDesk 安装包一起发出的本地可执行程序，不要求用户机器安装 Python，也不把处理内容发到服务器。
- Vue 只负责交互和呈现状态；Rust Host 负责统一任务入口、输入校验、进程生命周期、权限边界、进度转发和结果登记。

## 当前实现状态

当前代码有一个 Rust 重命名任务入口和进度事件。还没有通用 Worker Registry、Sidecar 启停器、Python 项目目录、Python 依赖或图片压缩业务；因此不能把当前版本说成已经完成 Python 后台架构。这份文档是后续接入图片/PDF/表格工具时采用的工程设计。

## 进程关系

```text
Vue 3 UI
  │ invoke(submit_task) / listen(task-progress)
  ▼
Rust/Tauri Host（唯一的任务入口）
  ├── Rust executor：重命名、文件检查、轻量文件任务
  └── Python sidecar：图片压缩、PDF/Excel 等 Python 专项能力
         │ NDJSON over stdin/stdout
         └── stderr → 本地脱敏日志
```

Python Worker 是独立操作系统进程，UI 不直接拉起 Python、不自行拼 shell 命令。Host 根据工具注册表中的 `executor` 字段分派到 Rust 或 Python 实现。

## 工具注册与任务 API

工具描述采用明确的执行器类型，例如：

```ts
type ExecutorKind = 'rust' | 'python';
interface ToolDefinition {
  id: string;
  name: string;
  category: string;
  executor: ExecutorKind;
  workerProtocol: number;
  capabilities: Array<'read-selected-files' | 'write-output-directory'>;
}
```

统一任务入口接收 `task_id`、`tool_id`、经过验证的输入文件列表、输出目录和工具选项。UI 只得到任务状态、阶段、进度、结果文件和错误摘要，不把大文件内容塞进 Pinia 或 IPC JSON。

## Python sidecar 进程协议

第一版按“一个任务一个短生命周期 worker 进程”实现，生命周期简单且易隔离；性能测量显示启动成本不可接受时，再考虑常驻 worker。

- 主进程启动 sidecar 后，通过 stdin 写入一条版本化 JSON 请求。
- Worker 每行向 stdout 输出一条 NDJSON 事件：`accepted`、`progress`、`result` 或 `error`。
- stdout 专供协议消息，不输出普通日志；诊断写 stderr，并在 Host 侧脱敏/截断。
- Host 校验 `protocol_version`、`task_id`、输出路径和 worker 退出码。
- 取消任务时 Host 先发送 `cancel`，给短暂清理时间，再终止进程；页面显示已经完成与尚未执行的数量，不能假装回滚。
- Worker 完成后退出；Host 负责清理临时文件、登记任务结果并释放并发槽位。

示例消息：

```json
{"type":"run","protocol_version":1,"task_id":"...","tool_id":"image-compress","inputs":["..."],"output_dir":"...","options":{"quality":82}}
{"type":"progress","task_id":"...","completed":3,"total":12,"current":"photo-03.jpg"}
{"type":"result","task_id":"...","status":"succeeded","outputs":["..."],"failed":[]}
```

## 图片压缩工具的数据流

1. Vue 通过 Tauri 文件对话框选取图片和输出目录。
2. Rust Host 校验路径存在、可读写、文件类型/大小符合限制，并分配 task id。
3. Host 根据 `image-compress.executor = python` 启动 sidecar，将经过校验的路径和压缩参数传给 Worker。
4. Python 用 Pillow 等库逐个处理图片，先写入输出目录的临时文件，再原子完成目标输出；不覆盖源文件。
5. Worker 流式报告总体进度与单文件结果。失败项单独报告，不丢弃成功结果。
6. Host 保存任务元数据并向 UI 发最终结果；UI 提供打开输出文件夹、查看失败详情和重试失败项。

尺寸、格式、质量和元数据保留选项由工具 UI 明确展示。实现前需确认支持格式、最大文件体积、色彩配置和 EXIF 方向处理策略。

## Sidecar 打包

随包发布平台专用 worker 可执行文件。建议 Python 代码独立于 Vue/Rust 源码管理，例如 `workers/image/`，通过 PyInstaller 为目标平台构建成 standalone sidecar；安装包不依赖用户全局 Python，也不联网安装 pip 包。

- macOS Apple Silicon、macOS Intel、Windows x64 分别生成各自 sidecar。平台 ABI 不可互换。
- 每个平台 CI runner 构建与本机同架构的 sidecar，并进行 `--version`/协议握手检查，再交给 Tauri bundler。
- Tauri sidecar 名称需带对应 Rust target triple 后缀，并登记在 `bundle.externalBin`；Rust Host 只用 Tauri sidecar API 启动已登记的二进制。
- 第一次引入 Sidecar 时，更新 GitHub Actions：安装 Python、锁定 requirements、构建 sidecar、检查产物，再执行 `npm run tauri build`。
- 签名流程覆盖主 `.app`/`.exe` 和嵌入的 worker；不在打包时下载可执行代码。

## 安全与失败处理

- Python Worker 不接收任意脚本、命令行片段或 URL，不开放网络服务。
- 输入文件必须来自用户显式选择；输出必须在用户授权目录下。
- 不将图像像素或文件全文放入进程消息、错误详情或任务数据库。
- 限制并发数、文件大小和临时空间；进程崩溃、输出损坏、权限不足、空间不足均返回结构化错误。
- 先写临时结果，校验文件可读且非空后，再移至最终文件名；同名输出冲突不覆盖。
- Sidecar 和 Rust Host 使用协议版本号，升级时不兼容版本应明确报错。

## 分阶段实施

1. 当前：保留重命名由 Rust 处理；统一现有任务 UI 和任务 metadata，替换当前仅用于原型的 localStorage 历史方案。
2. 图片压缩开工前：实现 Worker Registry、进程监督、NDJSON reader、取消与超时、sidecar 配置和任务存储。
3. 实现 `image-compress` Python worker，补充格式/大小/异常样本验证和跨平台打包。
4. 在 Windows 与 Apple Silicon Mac 真实安装包上验收 sidecar 随包启动、文件处理、取消、失败及卸载清理。

因此，“要不要单独 Python 进程”的答案是：**图片处理若采用 Pillow 等 Python 库，就按这份 Sidecar 设计放在独立本地进程；简单文件工具继续用 Rust。** 图片功能实现前必须补齐 Worker Host 和 Sidecar 打包，不会假装现有重命名代码已经具备这套机制。
