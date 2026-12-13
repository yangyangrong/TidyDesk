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
        ToolManifest { id: "rename", name_key: "tools.rename.name", description_key: "tools.rename.description", category_key: "file", view_key: "rename", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "rename", enabled: true, capabilities: FILE_IO, aliases: &["改名", "序号", "rename"] },
        ToolManifest { id: "organize", name_key: "tools.organize.name", description_key: "tools.organize.description", category_key: "file", view_key: "organize", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "organize", enabled: true, capabilities: FILE_IO, aliases: &["整理文件", "organize"] },
        ToolManifest { id: "duplicates", name_key: "tools.duplicates.name", description_key: "tools.duplicates.description", category_key: "file", view_key: "duplicates", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: true, capabilities: READ_FILES, aliases: &["查重", "duplicate"] },
        ToolManifest { id: "image-compress", name_key: "tools.image-compress.name", description_key: "tools.image-compress.description", category_key: "image", view_key: "image-compress", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "image_compress", enabled: true, capabilities: FILE_IO, aliases: &["压缩图片", "compress"] },
        ToolManifest { id: "image-convert", name_key: "tools.image-convert.name", description_key: "tools.image-convert.description", category_key: "image", view_key: "image-convert", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: true, capabilities: FILE_IO, aliases: &["图片转换", "convert"] },
        ToolManifest { id: "image-watermark", name_key: "tools.image-watermark.name", description_key: "tools.image-watermark.description", category_key: "image", view_key: "image-watermark", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: true, capabilities: FILE_IO, aliases: &["水印", "watermark"] },
        ToolManifest { id: "image-portrait-bg", name_key: "tools.image-portrait-bg.name", description_key: "tools.image-portrait-bg.description", category_key: "image", view_key: "image-portrait-bg", version: "1.0.0", source: "builtin", executor: "rust-onnx", task_runner: "", enabled: true, capabilities: FILE_IO, aliases: &["证件照", "换背景", "portrait"] },
        ToolManifest { id: "pdf-merge", name_key: "tools.pdf-merge.name", description_key: "tools.pdf-merge.description", category_key: "pdf", view_key: "pdf-merge", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: true, capabilities: FILE_IO, aliases: &["合并PDF", "merge"] },
        ToolManifest { id: "pdf-split", name_key: "tools.pdf-split.name", description_key: "tools.pdf-split.description", category_key: "pdf", view_key: "pdf-split", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, capabilities: FILE_IO, aliases: &["拆分PDF", "split"] },
        ToolManifest { id: "excel-merge", name_key: "tools.excel-merge.name", description_key: "tools.excel-merge.description", category_key: "table", view_key: "excel-merge", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, capabilities: FILE_IO, aliases: &["表格合并", "excel"] },
        ToolManifest { id: "csv-clean", name_key: "tools.csv-clean.name", description_key: "tools.csv-clean.description", category_key: "table", view_key: "csv-clean", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, capabilities: FILE_IO, aliases: &["CSV清洗", "csv"] },
        ToolManifest { id: "text-dedupe", name_key: "tools.text-dedupe.name", description_key: "tools.text-dedupe.description", category_key: "text", view_key: "text-dedupe", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, capabilities: FILE_IO, aliases: &["去重", "dedupe"] },
        ToolManifest { id: "text-replace", name_key: "tools.text-replace.name", description_key: "tools.text-replace.description", category_key: "text", view_key: "text-replace", version: "1.0.0", source: "builtin", executor: "rust", task_runner: "", enabled: false, capabilities: FILE_IO, aliases: &["替换", "replace"] },
    ]
}

pub fn snapshot() -> RegistrySnapshot {
    RegistrySnapshot { version: 1, categories: categories(), tools: tools() }
}

pub fn find_tool(id: &str) -> Option<ToolManifest> {
    tools().into_iter().find(|tool| tool.id == id)
}
