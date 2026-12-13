# builtin-tools/excel —— 表格类工具

Excel / CSV 的合并、清洗、转换能力。对应注册中心分类 id `table`（`registry.rs` 中为 `table`，目录名按技术文档写作 `excel`，同一分类）。

## 归属工具

| 工具 id | 名称 | 状态 | Rust 实现 |
|---|---|---|---|
| `excel-merge` | Excel 多表合并 | 🕐 仅注册占位，未实现 | 无 |
| `csv-clean` | CSV 数据清洗 | 🕐 仅注册占位，未实现 | 无 |

> 现状：这两个工具已在 `src-tauri/src/registry.rs` 注册，但 `task.rs` 中没有对应 runner，`ToolCenterView` 中也没有工作台入口。属于「已登记、未实现」，界面上不应表现为可用。

## 本目录放什么

- 合并规则说明：表头对齐方式、缺失列处理、追加还是并列、工作表命名。
- 清洗规则说明：去重键、空值策略、日期与数字格式、编码（UTF-8/GBK）处理。
- 样例表格（小体积 CSV 即可，避免提交大 xlsx）。

## 技术选型提示

Rust 侧读 Excel 需引入 `calamine`（只读）或 `rust_xlsxwriter`（写）等 crate。引入前需确认：

1. 是否会显著增大安装包体积；
2. 是否需要处理 `.xls` 旧格式；
3. 大文件（十万行以上）是否需要流式读取，避免一次性载入内存。

若后续改用 Python 处理，应通过 `python-runtime/` 的统一 Runner 调用，不在工具内直接拉起 Python。

## 当前状态

- 目录已建立，但**无实现**。此处仅作规格与样本的预留位置。
- 属技术文档 §14 阶段规划中的后续阶段内容。

## 相关文档

- [builtin-tools/README.md](../README.md)
- 技术文档 §6 工具注册中心
