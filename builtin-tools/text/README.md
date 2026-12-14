# builtin-tools/text —— 文本类工具

纯文本文件（`.txt`、`.md`、`.log`、`.json`、`.csv` 等）的批量处理能力。

## 归属工具

| 工具 id | 名称 | 状态 | Rust 实现 |
|---|---|---|---|
| `text-dedupe` | 文本去重 | ✅ 已实现并接入任务中心 | `src-tauri/src/text_dedupe.rs` |
| `text-json` | JSON 工具（美化/压缩/校验） | ✅ 已实现并接入任务中心 | `src-tauri/src/text_json.rs` |
| `text-compare` | 文本比较（左右对照） | ✅ 已实现并接入任务中心 | `src-tauri/src/text_compare.rs` |
| `text-replace` | 批量文本替换 | 🕐 仅注册占位，未实现 | 无 |

> `text-dedupe` 已启用（`task_runner: text_dedupe`），工作台入口 `/tool/text-dedupe`。
> **生成文件只接受选中的文本文件**，经 `submit_task` 执行；粘贴文本走只读预览命令
> `preview_dedupe_text`，只算统计与预览行，不写任何文件。
>
> `text-compare` 已启用（`task_runner: text_compare`），工作台入口 `/tool/text-compare`。
> 行级先裁公共前后缀再做 LCS，行内只对成对修改行做 token 级比较（CJK 逐字）；区间一律 UTF-16。
> 粘贴模式走只读命令 `compare_texts`（不写文件），生成报告走 `export_compare_report` 导出例外；
> 文件模式用 `compare_files` 预览，报告经 `submit_task` 落到输出目录（一次任务 = 左右两个输入 → 一份报告）。
>
> `text-json` 已启用（`task_runner: text_json`），工作台入口 `/tool/text-json`。
> 粘贴/编辑的 JSON 走只读命令 `preview_json_text`；**保存**是用户明确选择路径的单文件导出
> （`export_json_text`，属导出例外，不进任务中心）；**批量文件**经 `submit_task` 生成到目录。

## 本目录放什么

- 去重规则说明：按整行、按文件内容哈希、是否保留首次出现。
- 替换规则说明：是否支持正则、是否区分大小写、是否递归子目录、编码处理。
- 测试样本（小的 `.txt` / `.md` 文件）。

## 关键行为约定

1. **默认不覆盖原文件**：替换结果写入新文件或独立输出目录。
2. 编码需明确：优先按 UTF-8 读取，非法字节按原样透传，不做隐式转换。
3. 大文件应流式处理，避免整文件读入内存。
4. 正则替换必须限制回溯风险，并设置单文件超时。

## text-dedupe 实现约定

- 按行去重，默认保留第一次出现，可选保留最后一次出现（仍按原顺序输出）。
- 比较前去首尾空格（默认开）、忽略大小写（默认关）、保留空行（默认开，关闭则删除所有空行）。
- 按字节处理：合法 UTF-8 走 Unicode 规则，非法字节按 ASCII 透传，输出保留原始行与换行符。
- 输出文件名为 `<原文件名>-去重<扩展名>`，同名自动追加 `-1`、`-2`，不覆盖源文件。
- 多文件逐个处理，每个文件一条任务明细；预览只展示第一个文件。
- 粘贴文本只做只读预览（`preview_dedupe_text`），不进任务中心、不生成文件。

## text-json 实现约定

- 校验用 `serde_json`，失败返回「第几行第几列 + 中文原因」（原始英文报错放在 `detail`）。
- 美化/压缩用自写 token 扫描器，**保真**：键顺序、数字原文（`1.50`、`1e3`、超长整数）、
  字符串转义（`\"`、`\uXXXX`）都不改写，只重排结构外空白；空容器保持 `{}` / `[]`。
- 选项：`mode`（pretty/minify）、`indent`（1–8，默认 2）、`tabs`、`trailingNewline`。
- 统计：原始/输出字节、结果行数、对象键总数、最大容器深度、顶层类型。
- 预览上限 200 KB（截断只影响展示，保存/生成写完整内容）。
- 结果预览支持「结构 / 文本」两种视图：结构视图按层级折叠（默认展开 2 层、可全部折叠/展开），
  支持整块收起；树由前端扫描格式化文本构建（`src/services/jsonTree.ts`），标量保留原文。
- 输出名 `<主名>-格式化.json` / `<主名>-压缩.json`，同名自动追加 `-1`、`-2`，不覆盖源文件。
- 非法 JSON 的文件在任务中心记一条 `InvalidInput` 失败明细，不中断其余文件。

## 当前状态

- `text-dedupe`、`text-json` 已实现并接入；`text-replace` 仍为规格预留。

## 相关文档

- [builtin-tools/README.md](../README.md)
- 技术文档 §12 文件操作安全规范
