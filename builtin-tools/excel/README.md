# builtin-tools/excel —— 表格类工具

Excel / CSV 的合并、清洗、转换能力。对应注册中心分类 id `table`（`registry.rs` 中为 `table`，目录名按技术文档写作 `excel`，同一分类）。

## 归属工具

| 工具 id | 名称 | 状态 | Rust 实现 |
|---|---|---|---|
| `excel-merge` | Excel 多表合并 | ✅ 已实现（`src-tauri/src/excel_merge.rs`） | `excel_merge.rs` |
| `csv-clean` | CSV 数据清洗 | 🕐 仅注册占位，未实现 | 无 |

## excel-merge 规格

- **输入**：至少 2 个 Excel 工作簿，支持 `.xlsx` / `.xlsm` / `.xls` / `.xlsb`（calamine 自动识别）。只读，不修改源文件。
- **工作表选择**：取每个文件中同名的工作表；无同名时取各自第一个工作表。
- **合并方式**（`options.mode`）：
  - `append`（默认）：按表头对齐，把各文件数据行追加到同一工作表。表头按首次出现顺序合并成联合列；某文件缺少的列留空、多出的列并入结果。勾选「第一行是表头」时按列名映射，否则按列位置堆叠。
  - `sheets`：每个文件保留为结果工作簿中一个独立工作表（工作表名做合法化处理并去重）。
- **输出**：`options.outputName` + `options.outputDir`，写出 `.xlsx`（rust_xlsxwriter）。输出目录为空时取第一个输入文件所在目录；目标已存在自动追加 `_1`、`_2`，不覆盖。
- **值处理**：数字保持数值类型，文本原样写出，日期按 Excel 序列号写出，公式按 calamine 读到的缓存值写出（不解析公式本身）。
- **进度**：`probe_excel` 只读探测（工作表、行数、列数、表头前 50 列、列差异）；合并任务一次产出 1 个文件，进度按输入文件数收敛。
- **错误**：文件不存在 / 无法读取 / 找不到指定工作表 / 少于 2 个文件 均返回可读错误，整体失败不生成伪成功文件。
- **依赖**：纯 Rust —— `calamine`（读）、`rust_xlsxwriter`（写），无外部二进制、无 Python。

## csv-clean 现状

已在 `src-tauri/src/registry.rs` 注册但 `enabled=false`、`task_runner` 为空，界面上表现为「规划中」，不提供入口。

## 本目录放什么

- 合并规则说明：表头对齐方式、缺失列处理、追加还是并列、工作表命名。
- 清洗规则说明：去重键、空值策略、日期与数字格式、编码（UTF-8/GBK）处理。
- 样例表格（小体积 CSV 即可，避免提交大 xlsx）。

## 相关文档

- [builtin-tools/README.md](../README.md)
- 技术文档 §6 工具注册中心、§7 统一任务管理
