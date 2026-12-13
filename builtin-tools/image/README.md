# builtin-tools/image —— 图片类工具

本地图片处理能力，全部离线执行，不上传。

## 归属工具

| 工具 id | 名称 | 状态 | Rust 实现 | 额外依赖 |
|---|---|---|---|---|
| `image-compress` | 图片批量压缩 | ✅ 已接入统一任务中心 | `src-tauri/src/image_compress.rs` | 无 |
| `image-convert` | 图片格式转换 | ⚠️ 已实现，尚未进任务中心 | `src-tauri/src/image_convert.rs` | 无 |
| `image-watermark` | 批量加水印 | ⚠️ 已实现，尚未进任务中心 | `src-tauri/src/watermark.rs` | 无 |
| `image-portrait-bg` | 证件照换底色 | ⚠️ 已实现，尚未进任务中心 | `src-tauri/src/portrait_bg.rs` | ONNX Runtime + MODNet 模型 |

## 本目录放什么

- 各工具的**输出格式、质量参数、尺寸规则**说明。
- 水印模板（文字/图片水印的位置、透明度、缩放规则）。
- 证件照规格表（一寸/二寸/护照等尺寸与底色）。
- 压缩前后对比样本（小图，用于回归验证）。

## 模型与运行库（重要）

证件照工具依赖两个外部资源，**目前不放在本目录**，而在 `src-tauri/` 下：

```text
src-tauri/models/modnet.onnx          # MODNet 抠图模型
src-tauri/libs/libonnxruntime.dylib   # macOS ONNX Runtime
src-tauri/libs/onnxruntime.dll        # Windows ONNX Runtime
```

原因：`src-tauri/tauri.conf.json` 的 `bundle.resources` 路径以 `src-tauri/` 为基准。若把这些文件搬到本目录，必须同步修改 `resources` 与 `portrait_bg.rs` 的运行时定位逻辑，属于**有打包风险**的改动，需单独一轮做并双平台验证。

已知待优化：`resources` 同时列出了 `dylib` 和 `dll`，导致 macOS 安装包会带上无用的 `.dll`、Windows 安装包会带上无用的 `.dylib`。后续应按平台拆分资源。

## 当前状态

- 目录已建立。
- 四个工具的处理逻辑在 `src-tauri/src/`，本目录不存放 `.rs`。
- 模型与运行库暂留 `src-tauri/`。

## 相关文档

- [builtin-tools/README.md](../README.md)
- 技术文档 §12 文件操作安全规范
