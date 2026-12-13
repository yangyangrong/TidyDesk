# TidyDesk 技术架构设计文档（TDD）
**文档版本：** V1.0  
**对应产品版本：** MVP  
**技术方向：** Vue 3 + TypeScript + Tauri 2 + Rust + SQLite

---

## 1. 技术架构目标
本项目采用模块化、本地优先的桌面应用架构。

设计目标：

1. UI 与业务执行分离。
2. 工具模块之间低耦合。
3. 所有工具遵循统一的注册和执行协议。
4. 所有任务统一管理。
5. 支持后续引入 Python。
6. 支持用户自定义工具。
7. 支持工作流组合。
8. 支持 Windows 和 macOS。
9. 不依赖远程服务器即可运行基础功能。

## 2. 技术选型
| 层次 | 技术 | 说明 |
| --- | --- | --- |
| 桌面框架 | Tauri 2 | 桌面窗口、系统集成、打包 |
| 前端框架 | Vue 3 | 页面和交互 |
| 开发语言 | TypeScript | 前端类型安全 |
| 构建工具 | Vite | 前端构建 |
| 状态管理 | Pinia | 页面状态管理 |
| UI | 自定义设计系统 | 避免默认后台风格 |
| 图标 | Lucide | 图标体系 |
| 后端执行 | Rust | 文件操作、任务管理 |
| 数据库 | SQLite | 本地持久化 |
| Python | 独立运行环境 | 专业文件处理和用户脚本 |


Python 不应作为所有工具的强制依赖。基础文件操作优先使用 Rust，复杂处理按需使用 Python。

## 3. 整体架构
```plain
┌──────────────────────────────────────┐
│             Vue 3 前端               │
│                                      │
│ 首页 / 工具中心 / 工作流 / 我的工具   │
│ 扩展中心 / 任务中心 / 设置            │
└──────────────────┬───────────────────┘
                   │ Tauri Commands / Events
┌──────────────────▼───────────────────┐
│              应用核心层              │
│                                      │
│ 工具注册中心                         │
│ 工具执行服务                         │
│ 任务调度中心                         │
│ 工作流引擎                           │
│ 权限管理                             │
│ 配置管理                             │
└─────────┬──────────┬──────────┬──────┘
          │          │          │
      内置工具    Python适配器  工作流节点
          │          │          │
          └──────────┴──────────┘
                     │
┌────────────────────▼─────────────────┐
│               本地能力层             │
│                                      │
│ 文件系统 / SQLite / Python Runtime   │
└──────────────────────────────────────┘
```

## 4. 前端架构
建议目录：

```plain
frontend/src/
├── assets/
├── components/
│   ├── common/
│   ├── navigation/
│   ├── tool/
│   ├── task/
│   └── workflow/
├── layouts/
├── pages/
│   ├── Home/
│   ├── ToolCenter/
│   ├── ToolWorkspace/
│   ├── MyTools/
│   ├── Workflow/
│   ├── Extensions/
│   ├── TaskCenter/
│   └── Settings/
├── router/
├── stores/
├── services/
├── types/
└── utils/
```

前端职责：

+ 页面渲染。
+ 用户交互。
+ 参数校验。
+ 工具信息展示。
+ 任务进度展示。
+ 工作流编辑器交互。
+ 调用 Tauri Commands。
+ 接收任务事件。

前端不直接承担大量文件处理逻辑。

## 5. Rust 核心架构
建议采用分层模块结构：

```plain
src-tauri/src/
├── main.rs
├── lib.rs
├── commands/
│   ├── tool_commands.rs
│   ├── task_commands.rs
│   ├── file_commands.rs
│   └── settings_commands.rs
├── core/
│   ├── tool_registry/
│   ├── tool_executor/
│   ├── task_manager/
│   ├── workflow_engine/
│   ├── permission_manager/
│   └── event_manager/
├── domain/
│   ├── tool.rs
│   ├── task.rs
│   ├── workflow.rs
│   └── permission.rs
├── infrastructure/
│   ├── database/
│   ├── filesystem/
│   ├── python/
│   └── logging/
└── builtin_tools/
    ├── file/
    └── image/
```

### 5.1 Commands 层
负责接收前端请求。

例如：

+ list_tools
+ get_tool_detail
+ execute_tool
+ cancel_task
+ get_task_detail
+ list_tasks
+ create_workflow
+ save_workflow

Commands 不应包含复杂业务逻辑，而是调用对应服务。

### 5.2 Core 层
负责应用核心业务。

包括：

+ 工具注册。
+ 工具查找。
+ 工具执行。
+ 任务调度。
+ 工作流调度。
+ 权限验证。
+ 事件通知。

### 5.3 Infrastructure 层
负责技术实现细节。

包括：

+ SQLite 访问。
+ 文件系统操作。
+ Python 进程管理。
+ 日志记录。
+ 本地配置持久化。

## 6. 工具注册中心设计
工具注册中心是整个产品最重要的基础模块之一。

它负责：

1. 注册工具。
2. 查询工具。
3. 按分类获取工具。
4. 启用和停用工具。
5. 管理工具版本。
6. 管理工具来源。
7. 管理工具配置。

### 6.1 工具统一定义
建议工具使用统一的数据模型：

```plain
{
  "id": "builtin.file.rename",
  "name": "批量重命名",
  "description": "按照规则批量修改文件名称",
  "version": "1.0.0",
  "category": "file",
  "source": "builtin",
  "runtime": "rust",
  "enabled": true,
  "permissions": [
    "read_selected_files",
    "write_output_directory"
  ],
  "input_schema": {},
  "output_schema": {}
}
```

注意：工具元数据与工具实际执行代码分离。

不能仅凭数据库中的 entry 字符串动态执行任意代码。运行时必须根据经过验证的工具注册信息找到对应执行器。

### 6.2 工具来源
第一阶段支持：

+ builtin：内置工具。
+ config：用户配置工具。

后续支持：

+ python：Python 脚本工具。
+ workflow：工作流工具。
+ plugin：第三方扩展工具。

### 6.3 工具接口
逻辑上统一为：

```plain
ToolExecutor
    validate(input)
    execute(context, input)
    cancel(task_id)
```

执行器需要能够：

+ 接收标准输入。
+ 返回标准输出。
+ 上报执行进度。
+ 返回结构化错误。
+ 响应取消请求。

## 7. 统一任务管理中心
任何工具都不能自行绕过任务管理中心执行。

任务生命周期：

```plain
PENDING
   │
   ▼
RUNNING
   │
   ├── SUCCESS
   ├── FAILED
   └── CANCELLED
```

任务数据模型：

```plain
Task
├── id
├── tool_id
├── task_type
├── status
├── progress
├── input_data
├── output_data
├── error_message
├── created_at
├── started_at
└── finished_at
```

任务管理中心负责：

+ 创建任务。
+ 分配执行器。
+ 控制并发数量。
+ 上报任务进度。
+ 取消任务。
+ 记录日志。
+ 持久化执行结果。
+ 管理失败任务。

### 7.1 进度事件
Rust 通过 Tauri Events 向前端推送任务状态：

```plain
{
  "event": "task-progress",
  "task_id": "task-001",
  "progress": 60,
  "message": "正在处理文件"
}
```

前端订阅任务事件并更新进度条。

进度百分比需要由具体工具提供，不能由任务中心随意估算。

## 8. Python 运行适配器
Python 不直接嵌入每个工具模块，而是由统一 Python Runner 管理。

执行过程：

1. 接收工具执行请求。
2. 检查脚本和输入参数。
3. 检查用户授权的文件路径。
4. 启动对应 Python 运行环境。
5. 传递结构化参数。
6. 接收标准输出和标准错误。
7. 解析进度消息。
8. 返回统一执行结果。
9. 记录任务日志。

通信方式第一阶段可采用本地子进程 + JSON 输入输出，避免一开始引入复杂的 HTTP 服务。

需要注意：

+ Windows 和 macOS 分别构建运行环境。
+ 不依赖用户自行安装 Python。
+ 设置执行超时和取消机制。
+ 限制输出大小和资源消耗。
+ 不可信脚本需要额外隔离。
+ 不得将普通子进程当成安全沙箱。

## 9. 自定义工具设计
第一阶段优先实现配置式工具。

配置式工具本质上是对已注册安全操作的参数化组合，不允许用户通过配置注入任意代码。

例如：

```plain
{
  "id": "custom.file.rename",
  "name": "我的文件重命名工具",
  "type": "config",
  "operations": [
    {
      "operation": "add_prefix",
      "value": "项目资料_"
    },
    {
      "operation": "preserve_extension"
    }
  ]
}
```

用户创建工具后，系统保存配置并将其注册为一个可执行工具。

Python 工具后续复用统一执行接口。

## 10. 工作流引擎设计
工作流由多个工具节点组成。

基本模型：

```plain
Workflow
├── id
├── name
├── description
├── nodes[]
├── edges[]
└── settings
```

Node：

```plain
Node
├── id
├── tool_id
├── input_mapping
├── config
└── position
```

Edge：

```plain
Edge
├── source_node_id
├── target_node_id
└── mapping
```

第一阶段只需要实现：

+ 顺序执行。
+ 节点输入输出映射。
+ 节点状态。
+ 失败时停止。
+ 任务日志。

后续再增加条件判断、循环、并行分支、定时触发和文件夹监控。

## 11. SQLite 数据库设计
建议第一阶段包含以下表：

### tools
保存工具元数据。

主要字段：

+ id
+ name
+ description
+ category
+ version
+ source
+ runtime
+ enabled
+ created_at
+ updated_at

### tool_configs
保存用户自定义工具配置。

主要字段：

+ id
+ tool_id
+ config_json
+ created_at
+ updated_at

### tasks
保存任务记录。

主要字段：

+ id
+ tool_id
+ status
+ input_json
+ output_json
+ progress
+ error_message
+ created_at
+ started_at
+ finished_at

### task_logs
保存任务日志。

主要字段：

+ id
+ task_id
+ level
+ message
+ created_at

### workflows
保存工作流定义。

主要字段：

+ id
+ name
+ description
+ definition_json
+ enabled
+ created_at
+ updated_at

### user_settings
保存用户设置。

主要字段：

+ key
+ value
+ updated_at

数据库访问应统一封装，不允许各工具随意操作数据库表。

## 12. 文件操作安全规范
1. 默认不覆盖原始文件。
2. 默认输出到单独目录。
3. 执行前展示目标文件和变更预览。
4. 对覆盖、删除等高风险操作要求用户确认。
5. 仅访问用户授权的文件和目录。
6. 任务执行失败时保留必要的错误信息。
7. 对支持回滚的操作记录变更信息。
8. Python 和扩展模块必须经过统一权限检查。

## 13. 项目目录建议
```plain
tidydesk/
├── frontend/
├── src-tauri/
├── python-runtime/
│   ├── runner/
│   └── scripts/
├── builtin-tools/
│   ├── file/
│   ├── image/
│   ├── pdf/
│   ├── excel/
│   └── text/
├── extensions/
├── docs/
│   ├── PRD.md
│   ├── TDD.md
│   └── DEVELOPMENT.md
└── README.md
```

最终项目可以根据 Tauri 实际构建、资源打包和运行时加载要求调整目录，但模块职责必须保持清晰。

## 14. 开发阶段规划
### 阶段一：项目基础
+ 初始化 Tauri 2 + Vue 3 + TypeScript。
+ 搭建页面路由和基础 UI。
+ 实现首页和导航。
+ 配置 SQLite。
+ 建立 Rust Commands 结构。

### 阶段二：工具平台核心
+ 工具数据模型。
+ 工具注册中心。
+ 工具查询与分类。
+ 统一工具执行接口。
+ 统一任务管理。
+ 任务进度事件。

### 阶段三：基础工具
+ 批量重命名。
+ 文件分类整理。
+ 图片批量压缩。

### 阶段四：用户自定义
+ 配置式工具创建。
+ 工具保存和管理。
+ 自定义工具注册和执行。

### 阶段五：高级能力
+ Python Runner。
+ Python 脚本工具。
+ 工作流引擎。
+ 可视化工作流编辑器。

### 阶段六：扩展能力
+ 扩展元数据。
+ 扩展安装和卸载。
+ 扩展权限管理。
+ 扩展版本管理。
+ 第三方扩展安全机制。

## 15. 架构验收标准
+ 前端与 Rust 业务逻辑分离。
+ 工具通过统一注册中心管理。
+ 工具通过统一执行接口运行。
+ 所有任务统一进入任务管理中心。
+ 任务支持进度、日志和取消。
+ 新增工具不需要修改主页面结构。
+ 用户配置工具能够保存并再次运行。
+ 数据重启后仍然存在。
+ Windows 和 macOS 均能构建。
+ 文件处理符合默认保护原文件的策略。

## 16. 给开发者的实施要求
1. 开发前先检查现有项目目录和代码。
2. 不要一次性生成所有模块的大量代码。
3. 按照架构分阶段实现。
4. 每个阶段完成后运行构建和测试。
5. 不要为了演示而使用大量假数据代替真实业务。
6. UI 必须遵循已经确认的 TidyDesk 视觉参考。
7. 不允许将产品改造成传统 Web 管理后台。
8. 新增工具必须遵循统一工具注册与执行规范。
9. 不允许工具直接绕过任务管理中心。
10. 每个阶段同步更新 README、开发文档和测试说明。

**最终目标：建立一个稳定、可扩展、可持续增加工具的跨平台桌面效率平台。**

