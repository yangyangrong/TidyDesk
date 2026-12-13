# python-runtime/ —— Python 运行环境与统一 Runner

本目录对应技术文档 **§8 Python 运行适配器** 与 **§13 目录建议**，是 TidyDesk 引入 Python 能力的**唯一入口**。

## 为什么要有这个目录

技术文档 §1 与 §8 明确了三条前提：

1. Python **不作为所有工具的强制依赖**。基础文件操作优先用 Rust，复杂处理按需用 Python。
2. Python **不直接嵌入每个工具模块**，所有脚本统一由 Python Runner 管理。
3. **不依赖用户自行安装 Python**：由应用随包携带独立运行环境，Windows 与 macOS 分别构建。

所以这里不是「有空再建」的占位，而是**契约先行的位置**：协议、目录约定、权限边界先定下来，后续实现才不需要返工。

## 目录结构

```text
python-runtime/
├── README.md      # 本文件：总体约定与安全边界
├── runner/        # 统一 Runner：进程管理、协议编解码、超时与取消
└── scripts/       # 受管 Python 脚本（每个脚本 = 一个工具实现）
```

运行环境本体（解释器）**不在仓库里**，构建时才按平台下载并放入打包产物，见下文「运行环境从哪来」。

## 当前状态：已预留，未实现

| 项 | 状态 | 说明 |
|---|---|---|
| 协议定义 | ✅ 已完成 | `src-tauri/src/contract.rs` 中 `WorkerRequest` / `WorkerEvent`（JSON Lines，`snake_case`，`protocol_version = 1`） |
| 目录骨架 | ✅ 已建立 | `runner/`、`scripts/` |
| Runner 实现 | ❌ 未实现 | 无进程管理、无超时、无取消 |
| 脚本注册 | ❌ 未实现 | 注册中心无 `python` 来源工具 |
| 运行环境打包 | ❌ 未实现 | `tauri.conf.json` 无 Python 资源 |

对应技术文档 §14 的**阶段五**（Python Runner、Python 脚本工具）。

## 通信协议（已冻结，实现必须照此写）

第一阶段采用**本地子进程 + JSON Lines**，不引入 HTTP 服务。Rust 侧写一行请求到子进程 stdin，子进程逐行输出事件到 stdout。

**Rust → Python（`WorkerRequest`）**

```json
{"type":"run","protocol_version":1,"task_id":"t-001","tool_id":"text-dedupe","inputs":["/path/a.txt"],"output_dir":"/path/out","options":{}}
{"type":"cancel","protocol_version":1,"task_id":"t-001"}
```

**Python → Rust（`WorkerEvent`）**

```json
{"type":"accepted","protocol_version":1,"task_id":"t-001"}
{"type":"progress","protocol_version":1,"task_id":"t-001","completed":3,"total":10,"current":"a.txt"}
{"type":"result","protocol_version":1,"task_id":"t-001","status":"succeeded","outputs":["/path/out/a.txt"],"failed":[]}
{"type":"error","protocol_version":1,"task_id":"t-001","code":"...","message":"..."}
```

约定：

- 一行一个 JSON，**不允许跨行**；stdout 只输出协议事件，调试信息一律走 stderr。
- `protocol_version` 不匹配时 Runner 必须拒绝执行并报错，不得静默兼容。
- 进度必须由脚本自己上报真实 `completed/total`，**不允许估算**（技术文档 §7）。
- 结果通过 `result` 事件返回，进程退出码不作为唯一判据。

## 安全边界（技术文档 §8、§12）

1. **不得把普通子进程当成安全沙箱。** 这是文档的原话，实现时不能以「起了子进程」为由放宽权限。
2. 执行前检查脚本来源与输入参数；只允许访问用户授权的路径。
3. 必须设置**执行超时**与**取消机制**（收到 `cancel` 后尽快终止并返回已完成的输出）。
4. 限制输出大小与资源消耗，防止脚本刷爆 stdout 或内存。
5. 不可信脚本需要额外隔离；扩展来源的脚本默认不执行。
6. Python 与扩展模块必须经过统一权限检查（§12 第 8 条）。

## 运行环境从哪来（尚未实现）

规划做法：构建时按目标平台下载官方 **python-build-standalone** 精简包，解压到打包资源目录，随安装包分发。

- macOS 与 Windows **分别构建**，不能共用一份。
- 路径通过 Tauri `resource_dir()` 解析，不写死绝对路径。
- 体积需评估（精简解释器约 15–30 MB），必要时按需裁剪标准库。

## 与主链路的关系

```text
前端 → submit_task（统一任务中心）
        └─ registry 中 source = "python" 的工具
             └─ task.rs 选择 PythonRunner 作为执行器
                  └─ 启动子进程 → JSON Lines 交互 → 进度/结果回传
                       └─ 与 Rust 工具一样落 tasks / task_items 表
```

**关键约束：Python 工具必须走统一任务中心**，不允许前端直接拉起脚本，也不允许脚本自己写数据库。

## 相关文档

- 技术文档 §8 Python 运行适配器、§12 文件操作安全规范、§13 项目目录建议、§14 阶段五
- [runner/README.md](runner/README.md)、[scripts/README.md](scripts/README.md)
- [src-tauri/src/contract.rs](../src-tauri/src/contract.rs)
