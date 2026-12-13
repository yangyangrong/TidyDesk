# TidyDesk 工具执行与本地模型架构

## 1. 当前技术决策

桌面技术为 Vue 3 + TypeScript + Tauri 2 + Rust。普通文件/图片/PDF 工具在 Rust Host 中本地执行；当前不引入 Python。证件照换背景属于需要语义识别的例外：Rust 通过 `ort` 加载 ONNX Runtime 动态库，在本机运行 MODNet ONNX 模型。ONNX Runtime 是本地原生推理库，不是 Python 服务或云端 API。

```text
Vue 3 页面
  │ Tauri invoke / events
  ▼
Rust/Tauri Host
  ├── Rust 工具：文件、普通图片处理、PDF、文字水印
  └── 证件照换背景：ort → ONNX Runtime 动态库 → MODNet 模型 → alpha 遮罩
```

Vue 负责交互和预览；Rust 负责路径校验、任务状态、进度、取消、错误和安全输出。图片数据留在本机，IPC 只传文件路径、选项和小型预览结果。

## 2. 证件照换背景处理链路

1. 用户选择图片和目标背景色，前端调用 `estimate_portrait` 获取预览。
2. Rust 从应用资源目录加载模型文件和平台对应的 ONNX Runtime 动态库，首次使用时创建并缓存推理会话。
3. MODNet 为输入图像推理人物 alpha 遮罩；Rust 将遮罩还原到图像尺寸并与目标背景合成。
4. 前端展示原图/结果预览；用户确认后 Rust 批量处理并写入独立输出目录。
5. 主模型不可用时，现有实现会退回颜色连通域算法；这会降低复杂光线和发丝边缘效果。产品界面需明确显示当前使用模型还是回退方案，不能静默降级。

该功能不是简单的颜色替换。颜色容差连通域仅适用于背景很纯的照片，不能替代人像分割。模型输出的 alpha 边缘也可能保留旧背景颜色；验收应检查发丝、肩线、阴影和不同底色下的颜色溢出。当前推理会把输入直接拉伸到 512×512 再放大遮罩，需验证这种非等比缩放对人像识别的影响，并优先改为保留原始长宽比的缩放/补边方案。512 分辨率的遮罩放大到原图，也需要检查边缘细节是否足够。

## 3. 模型、Runtime 与安装包

模型和 Runtime 随应用携带，本版不采用首次启动下载：安装后即可离线使用，用户无需自行安装 Python 或下载模型。

当前资源文件及本机文件大小（约数）：

| 资源 | 平台 | 文件大小 | 用途 |
| --- | --- | ---: | --- |
| `models/modnet.onnx` | Windows/macOS 共用 | 25 MB | 人像分割模型 |
| `libs/libonnxruntime.dylib` | macOS arm64 | 43 MB | macOS ONNX 推理 Runtime |
| `libs/onnxruntime.dll` | Windows x64 | 16 MB | Windows ONNX 推理 Runtime |

因此目标配置正确后，每个平台需要模型约 25 MB 加对应 Runtime；未经压缩的资源合计约为 macOS arm64 68 MB、Windows x64 41 MB。最终 `.dmg`、`.exe`、`.msi` 的实际体积须以构建结果为准。Runtime 与模型不需要编译进 Rust 主程序，但需要随安装包发布。当前没有 macOS Intel Runtime；若承诺支持 Intel Mac，必须另行提供 x86_64 Runtime 或 universal Runtime。

Tauri 资源列表应按平台区分。当前共用 `tauri.conf.json` 同时列出 macOS dylib 和 Windows DLL；在发版前需改为平台专属配置，避免两个安装包各自携带另一平台无用的 Runtime。否则资源列表三项的未压缩总和约 84 MB，两个平台都会有额外的无用文件。模型文件可以在两平台共用。安装后的读取路径通过 Tauri `resource_dir()` 定位。

模型来源为 [MODNet 官方仓库](https://github.com/ZHKKKe/MODNet)，其仓库标注 Apache 2.0；发布模型时一并保留模型来源和许可证说明。最终发布前仍需核对实际 `modnet.onnx` 文件与所引用上游权重的一致性。

## 4. 质量边界和 UI 规则

- 首版目标是单人证件照/半身人像背景替换，不承诺所有照片自动达到证件照机构规格。
- 输出前可放大预览头发、耳朵、衣领和肩部边缘；用户确认后再批量导出。
- 预览与最终输出必须调用同一处理流水线；大图不得以低分辨率预览结果代替原始尺寸输出。
- 模型加载/推理失败时，错误信息区分“模型缺失”“Runtime 加载失败”和“图像推理失败”。当前 Rust 实现会尝试回退到颜色算法；若保留回退，必须显示降级提示及其质量限制。
- 当前 UI 的“容差/羽化”参数在 MODNet 主路径中尚未用于模型遮罩调节；实现者需让它们真实影响遮罩后处理，或移除/改名，不能展示无效滑杆。
- 后续可增加前景保留/背景擦除的手动修补工具，但不作为当前自动分割质量的替代。

## 5. 任务和进程原则

后台任务不等于必须另开 Python 进程。普通 Rust 图片处理使用 Tauri 异步任务；ONNX 推理使用阻塞任务池，避免冻结窗口。模型会话串行访问，避免并发调用导致状态错误；后续如实测性能不足，再评估会话池。

只有某项工具的 Rust 库或原生推理方案无法满足格式、效果、稳定性或维护成本要求时，才单独评估 Sidecar。Python 是可选方案之一，不是本项目架构前提。

## 6. 发版前清单

1. Windows/macOS 各自只打包对应 Runtime 和共享模型。
2. 对模型及 Runtime 记录来源、版本、许可证和校验值。
3. 在两个平台的干净环境验证资源路径、动态库加载和离线启动。
4. 测量 `.dmg`、`.exe`、`.msi` 真实大小，并在 Release 说明中标出下载体积。
5. 用多种发型、服饰、背景和压缩质量照片检查误抠、漏抠、旧背景色边缘及预览/导出一致性。

参考：

- [MODNet 官方仓库与许可证](https://github.com/ZHKKKe/MODNet)
- [Tauri 2 应用资源打包](https://v2.tauri.app/develop/resources/)
- [Tauri 2 平台配置合并](https://v2.tauri.app/develop/configuration-files/)
- [ONNX Runtime Rust crate 文档](https://docs.rs/ort/latest/ort/)
