# TidyDesk 技术设计文档（TDD）

**版本：** 1.0　 **适用范围：** V1 本地桌面工具平台

## 1. 技术栈与运行边界

- 桌面宿主：Tauri 2；Rust 承担文件 IO、工具执行、权限入口和本地数据服务。
- UI：Vue 3、TypeScript、Vite、Pinia、Vue Router、Vue I18n。界面遵循 TidyDesk 已确认的桌面视觉规范。
- 持久化：SQLite，数据库位于系统应用数据目录；迁移脚本由 `src-tauri/migrations/` 管理。
- 图片/文档等计算优先采用 Rust 原生库。当前不引入 Python；后续 Python 工具通过独立 Worker Adapter 执行，不把业务代码塞进 UI。

## 2. 关键架构规则

```text
Vue 页面
  ├─ get_tool_registry → 工具清单/分类
  ├─ submit_task       → 校验并创建持久化任务
  ├─ task-progress     ← 统一进度事件
  ├─ task-result       ← 统一完成事件
  └─ cancel_managed_task / list_tasks / get_task / clear_tasks
                         ↓
Rust Tool Registry → Runner Adapter → 现有 Rust 工具实现
                         ↓
                     SQLite TaskStore
```

新增可执行工具需要注册稳定 ID、分类、UI key、来源、执行器、能力声明和 runner key。统一任务服务只接受已注册且启用的工具，并且只调度有 runner 的工具。工具页面负责收集输入与参数，不直接执行文件业务逻辑。Runner Adapter 将统一输入转换为现有模块调用，并将进度、结果、错误映射回统一任务协议。

V1 首批统一 runner：`rename`、`organize`、`image_compress`。现有其他工具暂留兼容命令，迁移时需加入注册项并实现 adapter，不应复制一套任务存储或另造事件格式。

## 3. Rust 初始目录

```text
src-tauri/
  migrations/001_initial.sql   SQLite 初始 schema
  src/
    main.rs                     Tauri 插件、应用状态、命令注册
    contract.rs                 Task/Progress/Result/稳定错误码
    registry.rs                 工具与分类注册清单
    task.rs                     统一提交、调度、取消、查询命令和 runner adapter
    storage.rs                  SQLite TaskStore
    organize.rs                 文件整理现有执行模块
    image_compress.rs           图片压缩现有执行模块
    ...                         其他保留的工具模块
```

## 4. 前端初始结构

```text
src/
  types/index.ts                与 Rust 对齐的任务、工具和工具参数契约
  stores/app.ts                 UI 状态、注册表快照、SQLite 任务快照
  router/index.ts               桌面页面路由
  views/                        首页、工具工作台、任务中心、设置等
  components/                   通用选择文件、进度和确认组件
```

工具目录由 `get_tool_registry` 提供，不在 Pinia 中维护第二份工具清单。Pinia 只缓存本次会话所需快照，任务历史以 SQLite 为准。所有任务页面监听统一的 `task-progress` 与 `task-result` 事件。

## 5. 数据模型

- `tasks`：任务 ID、工具 ID、状态、创建/开始/结束时间、输入总数、成功/失败/跳过数、输出目录、错误摘要。
- `task_items`：每个输入文件对应的输出名、状态、稳定错误码和用户可读信息；随任务级联删除。
- `settings`：本地 JSON 设置键值，供默认输出目录、主题等后续逐步迁移。

所有数据库变更通过按序迁移脚本执行。SQLite 开启外键和 WAL。任务提交先写入 pending 任务，再异步运行；进程启动时将残留 pending/running 标记为中断失败。

## 6. 统一执行协议

`TaskRequest`：`toolId`、`inputs`、`outputDir`、`options`，可选 `taskId`。提交时检查工具存在/启用/runner 存在、输入路径存在、输出目录参数合法。任务进度事件包含 taskId、完成数、总数、当前文件、状态和成功/失败数；完成事件包含状态、输出列表和稳定错误码。

文件默认写入独立输出目录，不覆盖源文件。取消使用任务级 token，并由 runner 在安全检查点响应。应用退出时不承诺强制中止所有 OS 文件 IO；重启后应能标记未完成任务。

## 7. 第一阶段实施顺序

1. 冻结 Task/Tool/Error 契约与 SQLite schema。
2. 完成工具注册表、分类快照及动态前端消费。
3. 完成统一任务命令、持久化、进度/结果事件和任务中心。
4. 将批量重命名接入 runner 并验证副本输出、冲突、取消、历史。
5. 迁移文件分类整理和图片压缩，确保已有预览/估算界面继续工作。
6. 逐步迁移其他工具；每个迁移只新增 manifest/adapter 和工作台参数映射。

依赖关系：注册表与契约先于 runner；TaskStore 与统一调度先于工作台迁移；首页/导航消费注册表；任务中心消费 SQLite 和统一事件。

## 8. Python / 扩展 / 工作流的后续接口

Python 脚本未来由独立 Worker Adapter 启动受控子进程，协议采用版本化 JSON Lines，工作目录、可读输入、可写输出和网络权限必须明确授权；进度、取消和错误仍映射到统一任务协议。此阶段只保留协议设计，不打包运行时、不执行任意第三方脚本。

工作流未来以注册工具 ID 和参数 schema 作为节点，不直接调用页面；每个节点最终仍创建统一任务或由工作流任务调度器串行/并发调用 Runner。扩展签名验证和隔离策略完成前，不开启自动安装执行。

## 9. 风险与待决项

- 文件权限、跨卷移动/复制、同名冲突和部分成功必须由各 runner 明确处理。
- 任务大量逐文件写库可能影响性能；初期按任务事务写入，进度按文件/批次更新，后续测量后调整频率。
- macOS 和 Windows 的应用数据目录、文件选择授权和打包资源必须分别验证。
- SQLite schema 升级需保持历史任务兼容，并在升级失败时安全报错。
- 当前已有工具参数差异较大，adapter 应负责转换，不能把旧接口差异泄漏至 Vue 页面。
