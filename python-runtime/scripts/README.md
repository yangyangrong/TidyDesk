# python-runtime/scripts —— 受管 Python 脚本（预留，未实现）

本目录存放**由 Runner 调用的 Python 脚本**。一个脚本对应一个工具实现，例如未来的 `text-dedupe`、`excel-merge`、`csv-clean`。

## 现状

**空目录，仅预留位置。** 当前只有本 README，没有任何脚本。

注册中心里 `text-dedupe`、`text-replace`、`excel-merge`、`csv-clean` 四个工具目前**只有登记、没有实现**；它们将来优先用 Python 落地（Rust 处理 Excel 需引入额外 crate，收益不如脚本直接）。

## 脚本约定

每个脚本必须满足以下要求，否则 Runner 有权拒绝执行：

1. **单一入口。** 脚本从 stdin 读 `WorkerRequest`，向 stdout 写 `WorkerEvent`，不解析命令行参数作为主路径。
2. **只写 stdout 协议。** 调试信息走 `stderr`，`stdout` 里出现非 JSON 行会导致该行被丢弃。
3. **进度真实。** 按实际处理条数上报 `completed/total`，不估算、不跳变。
4. **支持取消。** 长循环中定期检查 stdin 是否收到 `cancel`（或监听取消文件），并尽快收尾返回已完成的输出。
5. **不覆盖原文件。** 结果写入 `output_dir`，源文件只读。
6. **零第三方依赖优先。** 若必须用第三方库，需在脚本头部注释列出，并在打包阶段预置到运行环境，不允许运行时 `pip install`。
7. **不访问网络。** 本地工具默认离线执行；确需联网的能力不放在 Python 工具里。
8. **不直接读写数据库。** 落库统一由 Rust 侧完成（技术文档 §11）。

## 命名与目录

```text
python-runtime/scripts/
├── README.md
├── <tool-id>.py           # 脚本名 = 注册中心 ToolManifest.id
└── <tool-id>/             # 复杂脚本可拆包，入口仍为 __main__.py
```

工具 id 必须与 `src-tauri/src/registry.rs` 中的 `ToolManifest.id` 一致，例如 `text-dedupe.py` 对应 id `text-dedupe`。

## 脚本骨架（协议参考）

```python
import json, sys

PROTOCOL_VERSION = 1

def emit(event: dict) -> None:
    sys.stdout.write(json.dumps(event, ensure_ascii=False) + "\n")
    sys.stdout.flush()

def main() -> None:
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        req = json.loads(line)
        if req.get("type") == "cancel":
            emit({"type": "result", "protocol_version": PROTOCOL_VERSION,
                  "task_id": req["task_id"], "status": "cancelled",
                  "outputs": [], "failed": []})
            return
        if req.get("type") != "run":
            continue
        task_id = req["task_id"]
        emit({"type": "accepted", "protocol_version": PROTOCOL_VERSION, "task_id": task_id})
        # ... 处理逻辑，逐项 emit progress ...
        emit({"type": "result", "protocol_version": PROTOCOL_VERSION,
              "task_id": task_id, "status": "succeeded",
              "outputs": [], "failed": []})

if __name__ == "__main__":
    main()
```

> 上述骨架仅为协议示意，字段必须与 `src-tauri/src/contract.rs` 中的 `WorkerRequest` / `WorkerEvent` 完全一致；实现前先对齐 `protocol_version`。

## 与 Rust 侧的关系

脚本**不被 Rust 直接 `include`**，而是随安装包分发到资源目录，由 Runner 用绝对路径调用：

```text
resource_dir()/python-runtime/scripts/<tool-id>.py
```

因此打包时需把本目录加入 `tauri.conf.json` 的 `bundle.resources`（待实现）。

## 相关文档

- [python-runtime/README.md](../README.md)（协议与安全边界）
- [python-runtime/runner/README.md](../runner/README.md)（执行流程与超时取消）
- 技术文档 §8 Python 运行适配器
