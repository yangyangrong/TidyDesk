# builtin-tools/developer —— 开发辅助工具

开发辅助类工具，当前只有 **API Studio**（接口调试工作台）。

## 归属工具

| 工具 id | 名称 | 状态 | Rust 实现 |
|---|---|---|---|
| `api-studio` | API Studio（接口调试工作台） | ✅ V1.0 已实现 | `src-tauri/src/api_studio/` |

> API Studio 是**即时交互型**工具，不读写文件、不产生输出目录，因此不进统一任务中心
> （无 `task_runner`），通过普通 Tauri 命令提供服务。注册中心里由 `UI_ONLY_TOOLS` 白名单豁免红线测试。
> 工作台入口 `/tool/api-studio`。

## 设计来源

完整产品与技术设计方案见 `D:\资料\TidyDesk API Studio 产品与技术设计方案.docx`。
本目录只记录**已落地**的实现约定；方案里 V1.5+ 的能力未实现，见文末「未实现范围」。

## V1.0 已实现范围

### 工作台布局（`src/views/ApiStudioView.vue`）
- 四区：左侧集合树（可切换成环境/变量/历史面板）、顶部多标签、请求编辑区、响应区。
- 顶部请求栏：Method + URL + 发送 / 取消 / 保存 + 环境提示。
- 多标签：新建、切换、关闭；`dirty` 标记未保存修改，关闭时确认。
- 数据全部存本机 SQLite，与任务中心共用 `tidydesk.sqlite3` 连接。

### 请求编辑（`components/api-studio/RequestEditor.vue`）
- Params / Headers：`enabled` + Key + Value + Description，启用行自动拼到 URL 或请求头。
- Body：`none` / `json` / `text` / `xml` / `form-urlencoded` / `form-data` / `binary`；
  JSON 支持格式化校验；form-data 支持文本字段与本地文件字段（Tauri dialog 选文件）。
- Auth：`none` / `basic` / `bearer` / `api-key`；API Key 可放 Header 或 Query；字段支持变量引用。
- Settings：超时（毫秒）、跟随重定向、TLS 证书校验（默认开启）。
- 手动设置的 Content-Type 优先于按 Body 类型自动生成的默认值。

### 执行引擎（`src-tauri/src/api_studio/`）
- `models.rs`：统一请求配置与实体类型，camelCase 对齐前端。
- `variable.rs`：变量替换 `{{key}}`，作用域 Global/Collection/Environment/Local，
  优先级 **Local > Environment > Collection > Global**；**未定义变量不静默置空**，发送前报错列出缺失名。
- `executor.rs`：reqwest 发请求（rustls，无 CORS 问题）；响应体上限 8 MB，非 UTF-8 标记 binary；
  `requestId + oneshot + tokio::select!` 实现取消，各请求互不干扰。
- `commands.rs`：`api_execute_request` 非阻塞——立即返回 `requestId`，后台执行完通过
  `api:request-result` 事件推送 `ExecutionResult`；前端据此更新对应标签并支持取消。
- 每次执行（含失败/取消）写一条历史，响应正文只存前 2000 字摘要。

### 持久化（`migrations/002_api_studio.sql` + `store.rs`）
6 张 `api_` 前缀表：`collection` / `folder` / `request` / `environment` / `variable` / `history`。
- 集合、文件夹支持多级；删除集合/文件夹会级联清理其请求与变量。
- 环境：`is_active` 全局唯一，激活操作原子切换。
- 变量：同作用域内 key 唯一（唯一索引）；`is_secret` 标记敏感值。
- 历史：写入时自动裁剪到最近 200 条，避免数据库无限增长。

### 安全管理（V1.0 基线）
- TLS 证书校验默认开启；关闭仅在本地自签名调试场景，UI 有风险提示。
- 敏感变量 UI 默认掩码（点眼睛可临时显示），不写入历史快照。
- 生产环境（名称含 prod/生产/online）有醒目的红色视觉提示。
- 请求由本机 Rust 网络层直发，不经过任何中间服务器。

## 关键实现约定

1. **请求配置与执行历史分开**：`api_request` 存配置，`api_history` 存执行记录与快照。
2. **变量替换保留原始配置**：替换只作用于本次发送的副本，保存的请求里仍是 `{{baseUrl}}` 原样。
3. **取消靠事件回执**：前端 `send` 拿到 `requestId` 后登记到 `pendingTabs`，
   事件回来按 `requestId` 找标签，避免多标签串台。
4. `ApiStore` 与 `TaskStore` 共用同一 `Arc<Mutex<Connection>>`，避免多连接锁竞争；
   建表迁移在 `ApiStore::new` 里幂等执行。

## 前端命令映射

服务层 `src/services/apiStudio.ts` 统一封装所有 invoke / listen，页面不直接写命令字符串。
命令清单见该文件；事件只有 `api:request-result` 一个。

## 未实现范围（V1.5+，方案路线图）

- 请求前/后脚本、响应断言、自动提取变量（V1.5）。
- Postman Collection / 环境导入导出（V1.5）。
- 集合批量运行、测试报告（V2.0）。
- WebSocket / GraphQL / OpenAPI 导入（V2.5）。
- API 请求节点接入工作流（V3.0）。
- 敏感变量的系统密钥库加密：V1.0 仅做 UI 掩码 + 快照排除，未接 OS keyring。

## 测试

- Rust：`cargo test --manifest-path src-tauri/Cargo.toml`（含 api_studio 的 models/store/variable/executor/commands 单测）。
- 前端：`npm run build`（vue-tsc 类型检查 + Vite 构建）。
- 真实发请求需在桌面端 `npm run dev` 手动验证（浏览器调试模式无法访问网络命令）。
