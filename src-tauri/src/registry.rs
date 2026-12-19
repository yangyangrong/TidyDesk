//! Built-in tool registry. The registry is the source of truth for discovery,
//! availability, executor routing and the tool workspace key.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolManifest {
    pub id: &'static str,
    pub name_key: &'static str,
    pub description_key: &'static str,
    pub category_key: &'static str,
    pub view_key: &'static str,
    pub version: &'static str,
    pub source: &'static str,
    pub executor: &'static str,
    /// Stable key resolved through the task-runner table; empty means UI-only/legacy until migrated.
    pub task_runner: &'static str,
    pub enabled: bool,
    /// 前端全局专注模式是否可用：仅完整工作台型工具开启，占位/未启用工具为 false。
    pub supports_focus_mode: bool,
    pub capabilities: &'static [&'static str],
    pub aliases: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCategory {
    pub id: &'static str,
    pub name_key: &'static str,
    pub icon: &'static str,
    pub order: u16,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySnapshot {
    pub version: u32,
    pub categories: Vec<ToolCategory>,
    pub tools: Vec<ToolManifest>,
}

const FILE_IO: &[&str] = &["read-selected-files", "write-output-directory"];
const READ_FILES: &[&str] = &["read-selected-files"];
const NETWORK: &[&str] = &["network-request"];

/// 即时交互型工具：不读写文件、不产生输出目录，因此不进统一任务中心，
/// 也就没有 task_runner。它们通过普通原生命令直接提供服务（如 api-studio）。
/// 这里的 id 必须真实存在且 task_runner 为空，由下方测试守护。
const UI_ONLY_TOOLS: &[&str] = &["api-studio"];

pub fn categories() -> Vec<ToolCategory> {
    vec![
        ToolCategory { id: "file", name_key: "groups.file", icon: "Files", order: 10 },
        ToolCategory { id: "image", name_key: "groups.image", icon: "Image", order: 20 },
        ToolCategory { id: "pdf", name_key: "groups.pdf", icon: "FileText", order: 30 },
        ToolCategory { id: "table", name_key: "groups.table", icon: "Table2", order: 40 },
        ToolCategory { id: "text", name_key: "groups.text", icon: "Type", order: 50 },
        ToolCategory { id: "developer", name_key: "groups.developer", icon: "Code2", order: 60 },
    ]
}

pub fn tools() -> Vec<ToolManifest> {
    vec![
        ToolManifest { id: "rename", name_key: "tools.rename.name", description_key: "tools.rename.description", category_key: "file", view_key: "rename", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "rename", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["改名", "序号", "rename"] },
        ToolManifest { id: "organize", name_key: "tools.organize.name", description_key: "tools.organize.description", category_key: "file", view_key: "organize", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "organize", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["整理文件", "organize"] },
        ToolManifest { id: "duplicates", name_key: "tools.duplicates.name", description_key: "tools.duplicates.description", category_key: "file", view_key: "duplicates", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "duplicates", enabled: true, supports_focus_mode: true, capabilities: READ_FILES, aliases: &["查重", "duplicate"] },
        ToolManifest { id: "image-compress", name_key: "tools.image-compress.name", description_key: "tools.image-compress.description", category_key: "image", view_key: "image-compress", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "image_compress", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["压缩图片", "compress"] },
        ToolManifest { id: "image-convert", name_key: "tools.image-convert.name", description_key: "tools.image-convert.description", category_key: "image", view_key: "image-convert", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "image_convert", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["图片转换", "convert"] },
        ToolManifest { id: "image-watermark", name_key: "tools.image-watermark.name", description_key: "tools.image-watermark.description", category_key: "image", view_key: "image-watermark", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "image_watermark", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["水印", "watermark"] },
        ToolManifest { id: "image-watermark-remove", name_key: "tools.image-watermark-remove.name", description_key: "tools.image-watermark-remove.description", category_key: "image", view_key: "image-watermark-remove", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "image_watermark_remove", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["去水印", "remove watermark", "修复图片"] },
        ToolManifest { id: "image-portrait-bg", name_key: "tools.image-portrait-bg.name", description_key: "tools.image-portrait-bg.description", category_key: "image", view_key: "image-portrait-bg", version: "1.0.0", source: "builtin", executor: "rust-onnx", task_runner: "portrait_bg", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["证件照", "换背景", "portrait"] },
        ToolManifest { id: "pdf-merge", name_key: "tools.pdf-merge.name", description_key: "tools.pdf-merge.description", category_key: "pdf", view_key: "pdf-merge", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "pdf_merge", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["合并PDF", "merge"] },
        ToolManifest { id: "pdf-split", name_key: "tools.pdf-split.name", description_key: "tools.pdf-split.description", category_key: "pdf", view_key: "pdf-split", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, supports_focus_mode: false, capabilities: FILE_IO, aliases: &["拆分PDF", "split"] },
        ToolManifest { id: "excel-merge", name_key: "tools.excel-merge.name", description_key: "tools.excel-merge.description", category_key: "table", view_key: "excel-merge", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "excel_merge", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["表格合并", "excel"] },
        ToolManifest { id: "csv-clean", name_key: "tools.csv-clean.name", description_key: "tools.csv-clean.description", category_key: "table", view_key: "csv-clean", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, supports_focus_mode: false, capabilities: FILE_IO, aliases: &["CSV清洗", "csv"] },
        ToolManifest { id: "text-dedupe", name_key: "tools.text-dedupe.name", description_key: "tools.text-dedupe.description", category_key: "text", view_key: "text-dedupe", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "text_dedupe", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["去重", "dedupe"] },
        ToolManifest { id: "text-json", name_key: "tools.text-json.name", description_key: "tools.text-json.description", category_key: "text", view_key: "text-json", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "text_json", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["json", "格式化", "美化", "压缩", "校验"] },
        ToolManifest { id: "text-compare", name_key: "tools.text-compare.name", description_key: "tools.text-compare.description", category_key: "text", view_key: "text-compare", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "text_compare", enabled: true, supports_focus_mode: true, capabilities: FILE_IO, aliases: &["比较", "对比", "diff", "compare"] },
        ToolManifest { id: "text-replace", name_key: "tools.text-replace.name", description_key: "tools.text-replace.description", category_key: "text", view_key: "text-replace", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, supports_focus_mode: false, capabilities: FILE_IO, aliases: &["替换", "replace"] },
        ToolManifest { id: "api-studio", name_key: "tools.api-studio.name", description_key: "tools.api-studio.description", category_key: "developer", view_key: "api-studio", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: true, supports_focus_mode: true, capabilities: NETWORK, aliases: &["API Studio", "接口测试", "API 调试", "postman", "http", "请求调试"] },
    ]
}

pub fn snapshot() -> RegistrySnapshot {
    RegistrySnapshot { version: 1, categories: categories(), tools: tools() }
}

pub fn find_tool(id: &str) -> Option<ToolManifest> {
    tools().into_iter().find(|tool| tool.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 架构红线：已启用的工具必须声明 task_runner，否则前端只能绕过任务中心直连原生命令。
    /// 例外：UI_ONLY_TOOLS 是即时交互型工具（不读写文件、无输出目录），走普通命令。
    #[test]
    fn enabled_tools_must_declare_task_runner() {
        for tool in tools() {
            if tool.enabled && !UI_ONLY_TOOLS.contains(&tool.id) {
                assert!(!tool.task_runner.is_empty(), "工具 {} 已启用但没有 task_runner", tool.id);
            }
        }
    }

    /// UI_ONLY_TOOLS 的 id 必须真实存在、已启用、且 task_runner 确实为空，防止误配绕过红线。
    #[test]
    fn ui_only_tools_are_declared_and_runner_free() {
        for id in UI_ONLY_TOOLS {
            let tool = tools().into_iter().find(|t| t.id == *id)
                .unwrap_or_else(|| panic!("UI 工具 {} 未在注册中心声明", id));
            assert!(tool.enabled, "UI 工具 {} 必须处于启用状态", id);
            assert!(tool.task_runner.is_empty(), "UI 工具 {} 不应声明 task_runner", id);
        }
    }

    /// 一个 runner key 只能对应一个工具，避免分派表出现歧义。
    #[test]
    fn task_runner_keys_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for tool in tools() {
            if !tool.task_runner.is_empty() {
                assert!(seen.insert(tool.task_runner), "重复的 task_runner：{}", tool.task_runner);
            }
        }
    }

    /// 分类 id 必须稳定且唯一，前端二级导航依赖它。
    #[test]
    fn category_ids_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for category in categories() {
            assert!(seen.insert(category.id), "重复的分类 id：{}", category.id);
        }
    }
}
