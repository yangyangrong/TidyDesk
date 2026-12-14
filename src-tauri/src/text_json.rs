//! JSON 工具模块（本地执行，纯 Rust）。
//!
//! - 校验：用 `serde_json` 解析，给出「第几行第几列 + 中文原因」。
//! - 美化 / 压缩：自写 token 级扫描器，**保真**输出——键顺序、数字原文（`1.50`、`1e3`、
//!   超长整数）、字符串转义（`\"`、`\uXXXX`）都不改写，只重排结构外的空白。
//! - 只读预览（`preview_json_*`）不写文件；导出（`export_json_text`）是单文件导出例外，
//!   不产生输出目录、不进任务中心。
//! - 文件批量走任务中心：`convert_to_file` 由 task.rs 的 runner 适配器调用。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/* ============================ 契约类型 ============================ */

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonOptions {
    /// `pretty`（美化）或 `minify`（压缩）。默认 pretty。
    #[serde(default = "default_mode")]
    pub mode: String,
    /// 缩进空格数（仅美化生效），默认 2，限制 1..=8。
    #[serde(default = "default_indent")]
    pub indent: usize,
    /// 用制表符缩进（优先级高于 indent）。
    #[serde(default)]
    pub tabs: bool,
    /// 结果末尾是否补一个换行，默认 true。
    #[serde(default = "default_true")]
    pub trailing_newline: bool,
}

fn default_mode() -> String { "pretty".into() }
fn default_indent() -> usize { 2 }
fn default_true() -> bool { true }

impl Default for JsonOptions {
    fn default() -> Self {
        Self { mode: default_mode(), indent: 2, tabs: false, trailing_newline: true }
    }
}

impl JsonOptions {
    fn pretty(&self) -> bool { self.mode != "minify" }
    fn unit(&self) -> String {
        if self.tabs { "\t".to_string() } else { " ".repeat(self.indent.clamp(1, 8)) }
    }
}

pub fn options_from(value: &Value) -> Result<JsonOptions, String> {
    if value.is_null() { return Ok(JsonOptions::default()); }
    if !value.is_object() { return Err("JSON 参数必须是对象".into()); }
    let options: JsonOptions = serde_json::from_value(value.clone()).map_err(|e| format!("JSON 参数无效：{e}"))?;
    match options.mode.as_str() {
        "pretty" | "minify" => Ok(options),
        other => Err(format!("未知的格式化方式：{other}")),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonErrorInfo {
    /// 一句话中文原因。
    pub message: String,
    pub line: usize,
    pub column: usize,
    /// serde_json 的原始英文报错，便于排查。
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonStats {
    pub input_bytes: usize,
    /// 完整输出的字节数（预览被截断时仍是全量）。
    pub output_bytes: usize,
    pub lines: usize,
    /// 递归统计的对象键总数。
    pub keys: usize,
    /// 最大嵌套深度（顶层容器记为 1）。
    pub depth: usize,
    /// object / array / string / number / boolean / null。
    pub top_type: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonPreview {
    pub valid: bool,
    pub error: Option<JsonErrorInfo>,
    /// 格式化结果；无效或超出预览上限时可能为空/截断。
    pub output: String,
    pub truncated: bool,
    pub mode: String,
    pub stats: JsonStats,
}

/// 单个文件转换失败的两类原因：内容非法 vs 写入失败。
pub enum ConvertError {
    Invalid(JsonErrorInfo),
    /// 读取/编码/写入等 IO 问题。
    Io(String),
}

const PREVIEW_LIMIT: usize = 200_000;

/* ============================ 校验 ============================ */

fn humanize(raw: &str) -> String {
    let lower = raw.to_lowercase();
    let zh = if lower.starts_with("expected value") {
        "缺少合法的值（可能是多余的逗号，或漏了值）"
    } else if lower.starts_with("expected `,` or `}`") {
        "对象里缺少逗号 `,` 或右花括号 `}`"
    } else if lower.starts_with("expected `,` or `]`") {
        "数组里缺少逗号 `,` 或右方括号 `]`"
    } else if lower.starts_with("expected `:`") {
        "对象的键后面缺少冒号 `:`"
    } else if lower.starts_with("eof while parsing") {
        "JSON 内容不完整，提前结束了"
    } else if lower.starts_with("key must be a string") {
        "对象的键必须用双引号包起来"
    } else if lower.starts_with("trailing characters") {
        "JSON 结束后还有多余字符（一个文件只能有一个 JSON 值）"
    } else if lower.starts_with("trailing comma") {
        "多了一个尾随逗号"
    } else if lower.starts_with("invalid escape") {
        "字符串里的转义序列不合法"
    } else if lower.contains("control character") {
        "字符串里出现了未转义的控制字符"
    } else if lower.starts_with("number out of range") {
        "数字超出可表示范围"
    } else if lower.starts_with("expected ident") {
        "字面量只能是 true / false / null"
    } else if lower.starts_with("invalid number") {
        "数字格式不合法"
    } else if lower.contains("surrogate") {
        "Unicode 代理对不完整"
    } else {
        "JSON 语法错误"
    };
    zh.to_string()
}

fn parse(text: &str) -> Result<Value, JsonErrorInfo> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str::<Value>(text).map_err(|e| JsonErrorInfo {
        message: humanize(&e.to_string()),
        line: e.line(),
        column: e.column(),
        detail: e.to_string(),
    })
}

/* ============================ 保真格式化 ============================ */

struct Writer {
    pretty: bool,
    unit: String,
    out: String,
    depth: usize,
    /// 下一个 token 之前需要换行 + 缩进。
    pending_break: bool,
}

impl Writer {
    fn new(opts: &JsonOptions, capacity: usize) -> Self {
        Self { pretty: opts.pretty(), unit: opts.unit(), out: String::with_capacity(capacity), depth: 0, pending_break: false }
    }

    fn break_line(&mut self) {
        if !self.pretty { return; }
        self.out.push('\n');
        for _ in 0..self.depth {
            self.out.push_str(&self.unit);
        }
    }

    fn token(&mut self, text: &str) {
        if self.pending_break {
            self.break_line();
            self.pending_break = false;
        }
        self.out.push_str(text);
    }

    fn open(&mut self, bracket: u8) {
        if self.pending_break {
            self.break_line();
            self.pending_break = false;
        }
        self.out.push(bracket as char);
        self.depth += 1;
        self.pending_break = true;
    }

    fn close(&mut self, bracket: u8) {
        self.depth = self.depth.saturating_sub(1);
        if self.pending_break {
            // 刚开容器就闭合：空对象/空数组，保持 `{}` / `[]`。
            self.pending_break = false;
        } else {
            self.break_line();
        }
        self.out.push(bracket as char);
    }
}

fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

/// 输入必须已通过 `parse` 校验；只重排结构外空白，内容逐字节保留。
fn format_valid(text: &str, opts: &JsonOptions) -> String {
    let bytes = text.as_bytes();
    let mut writer = Writer::new(opts, text.len() + text.len() / 4 + 16);
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'"' => {
                let end = string_end(bytes, i);
                writer.token(&text[i..end]);
                i = end;
            }
            b'{' | b'[' => { writer.open(byte); i += 1; }
            b'}' | b']' => { writer.close(byte); i += 1; }
            b',' => { writer.out.push(','); writer.pending_break = true; i += 1; }
            b':' => {
                writer.out.push(':');
                if writer.pretty { writer.out.push(' '); }
                i += 1;
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !matches!(bytes[i], b',' | b'}' | b']' | b':' | b' ' | b'\t' | b'\r' | b'\n')
                {
                    i += 1;
                }
                writer.token(&text[start..i]);
            }
        }
    }
    let mut out = writer.out;
    if opts.trailing_newline && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// 校验并格式化；返回结果与原值（用于统计）。
pub fn format(text: &str, opts: &JsonOptions) -> Result<(String, Value), JsonErrorInfo> {
    let value = parse(text)?;
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok((format_valid(source, opts), value))
}

fn measure(value: &Value) -> (usize, usize) {
    /// 只统计容器层数：标量不额外加深度，`{"a":1}` 的深度是 1。
    fn walk(value: &Value, depth: usize, keys: &mut usize, max: &mut usize) {
        match value {
            Value::Object(map) => {
                if depth > *max { *max = depth; }
                *keys += map.len();
                for child in map.values() { walk(child, depth + 1, keys, max); }
            }
            Value::Array(items) => {
                if depth > *max { *max = depth; }
                for child in items { walk(child, depth + 1, keys, max); }
            }
            _ => {}
        }
    }
    let mut keys = 0;
    let mut max = 1;
    walk(value, 1, &mut keys, &mut max);
    (keys, max)
}

fn top_type(value: &Value) -> &'static str {
    match value {
        Value::Object(_) => "object",
        Value::Array(_) => "array",
        Value::String(_) => "string",
        Value::Number(_) => "number",
        Value::Bool(_) => "boolean",
        Value::Null => "null",
    }
}

fn truncate_preview(mut text: String) -> (String, bool) {
    if text.len() <= PREVIEW_LIMIT { return (text, false); }
    let mut cut = PREVIEW_LIMIT;
    while cut > 0 && !text.is_char_boundary(cut) { cut -= 1; }
    text.truncate(cut);
    (text, true)
}

fn preview_of(source: &str, text: &str, opts: &JsonOptions) -> JsonPreview {
    let input_bytes = text.len();
    match format(text, opts) {
        Ok((output, value)) => {
            let (keys, depth) = measure(&value);
            let stats = JsonStats {
                input_bytes,
                output_bytes: output.len(),
                lines: output.lines().count(),
                keys,
                depth,
                top_type: top_type(&value).to_string(),
            };
            let (output, truncated) = truncate_preview(output);
            JsonPreview {
                valid: true,
                error: None,
                output,
                truncated,
                mode: opts.mode.clone(),
                stats,
            }
        }
        Err(error) => JsonPreview {
            valid: false,
            error: Some(error),
            output: String::new(),
            truncated: false,
            mode: opts.mode.clone(),
            stats: JsonStats { input_bytes, ..Default::default() },
        },
    }
}

/* ============================ 文件工具与命令 ============================ */

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// 目标已存在时追加 -1、-2，绝不覆盖已有文件。
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() { return candidate; }
    let stem = candidate.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = candidate.extension().map(|e| e.to_string_lossy().into_owned());
    let mut index = 1u32;
    loop {
        let file = match &ext {
            Some(ext) => format!("{stem}-{index}.{ext}"),
            None => format!("{stem}-{index}"),
        };
        let candidate = dir.join(file);
        if !candidate.exists() { return candidate; }
        index += 1;
    }
}

/// 输出名固定 `.json`：`<主名>-格式化.json` / `<主名>-压缩.json`。
pub fn output_name_for(input: &Path, mode: &str) -> String {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let suffix = if mode == "minify" { "压缩" } else { "格式化" };
    format!("{stem}-{suffix}.json")
}

/// 把一个文件的内容转换并写入输出目录（任务中心调用）。
pub fn convert_to_file(data: &[u8], opts: &JsonOptions, dir: &Path, name: &str) -> Result<(JsonStats, PathBuf), ConvertError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ConvertError::Io("文件不是 UTF-8 文本，无法按 JSON 处理".into()))?;
    let (output, value) = format(text, opts).map_err(ConvertError::Invalid)?;
    fs::create_dir_all(dir).map_err(|e| ConvertError::Io(format!("无法创建输出文件夹：{e}")))?;
    let (keys, depth) = measure(&value);
    let stats = JsonStats {
        input_bytes: text.len(),
        output_bytes: output.len(),
        lines: output.lines().count(),
        keys,
        depth,
        top_type: top_type(&value).to_string(),
    };
    let dest = unique_dest(dir, name);
    fs::write(&dest, output).map_err(|e| ConvertError::Io(format!("写入结果失败：{e}")))?;
    Ok((stats, dest))
}

/// 只读预览：粘贴/编辑中的 JSON，只校验与格式化，绝不写文件。
#[tauri::command]
pub async fn preview_json_text(text: String, options: Value) -> Result<JsonPreview, String> {
    let opts = options_from(&options)?;
    Ok(tauri::async_runtime::spawn_blocking(move || preview_of("粘贴文本", &text, &opts))
        .await.map_err(|e| e.to_string())?)
}

/// 只读预览：JSON 文件（多文件时预览第一个，界面需提示）。
#[tauri::command]
pub async fn preview_json_file(path: String, options: Value) -> Result<JsonPreview, String> {
    let opts = options_from(&options)?;
    tauri::async_runtime::spawn_blocking(move || {
        let input = PathBuf::from(&path);
        if !input.exists() { return Err(format!("文件不存在：{path}")); }
        let data = fs::read(&input).map_err(|e| format!("读取文件失败：{e}"))?;
        let text = String::from_utf8_lossy(&data);
        Ok(preview_of(&file_name(&input), &text, &opts))
    }).await.map_err(|e| e.to_string())?
}

/// 导出单个结果文件（save 对话框路径由前端传入）。
///
/// 属于「导出」例外：只写用户明确选择的一个文件，不产生输出目录、不进任务中心。
#[tauri::command]
pub async fn export_json_text(path: String, text: String, options: Value) -> Result<String, String> {
    let opts = options_from(&options)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (output, _) = format(&text, &opts)
            .map_err(|e| format!("JSON 无效（第 {} 行第 {} 列）：{}", e.line, e.column, e.message))?;
        let dest = PathBuf::from(&path);
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("无法创建保存目录：{e}"))?;
            }
        }
        fs::write(&dest, output).map_err(|e| format!("保存文件失败：{e}"))?;
        Ok(dest.to_string_lossy().to_string())
    }).await.map_err(|e| e.to_string())?
}

/* ============================ 单元测试 ============================ */

#[cfg(test)]
mod tests {
    use super::*;

    fn pretty(indent: usize) -> JsonOptions {
        JsonOptions { mode: "pretty".into(), indent, tabs: false, trailing_newline: false }
    }

    fn minify() -> JsonOptions {
        JsonOptions { mode: "minify".into(), indent: 2, tabs: false, trailing_newline: false }
    }

    fn render(input: &str, opts: &JsonOptions) -> String {
        format(input, opts).unwrap().0
    }

    #[test]
    fn pretty_uses_two_space_indent() {
        assert_eq!(render("{\"a\":1,\"b\":[1,2]}", &pretty(2)), "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}");
    }

    #[test]
    fn empty_containers_stay_inline() {
        assert_eq!(render("{\"a\":{},\"b\":[]}", &pretty(2)), "{\n  \"a\": {},\n  \"b\": []\n}");
        assert_eq!(render("{ }", &pretty(2)), "{}");
        assert_eq!(render("[ ]", &pretty(2)), "[]");
    }

    #[test]
    fn minify_strips_outside_whitespace_only() {
        assert_eq!(render("{ \"a\" : \"x  y\" , \"b\" : 1 }", &minify()), "{\"a\":\"x  y\",\"b\":1}");
        assert_eq!(render("[\n 1,\n 2\n]", &minify()), "[1,2]");
    }

    #[test]
    fn keeps_key_order_and_number_original_text() {
        let source = "{\"b\":1.50,\"a\":1e3,\"c\":123456789012345678901234567890}";
        let out = render(source, &minify());
        assert_eq!(out, source);
    }

    #[test]
    fn keeps_string_escapes_untouched() {
        let source = "{\"s\":\"a\\\"b\\\\c\\u00e9\"}";
        assert_eq!(render(source, &minify()), source);
    }

    #[test]
    fn tab_indent() {
        let opts = JsonOptions { mode: "pretty".into(), indent: 4, tabs: true, trailing_newline: false };
        assert_eq!(render("{\"a\":[1]}", &opts), "{\n\t\"a\": [\n\t\t1\n\t]\n}");
    }

    #[test]
    fn trailing_newline_toggle() {
        let mut opts = pretty(2);
        opts.trailing_newline = true;
        assert_eq!(render("{}", &opts), "{}\n");
        opts.trailing_newline = false;
        assert_eq!(render("{}", &opts), "{}");
    }

    #[test]
    fn invalid_json_reports_line_and_column() {
        let err = format("{\n  \"a\": ,\n}", &pretty(2)).unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.column > 0);
        assert!(err.detail.contains("expected"), "detail: {}", err.detail);
        assert!(!err.message.is_empty());
    }

    #[test]
    fn stats_measure_keys_and_depth() {
        let preview = preview_of("paste", "{\"a\":{\"b\":[1,{\"c\":2}]}}", &pretty(2));
        assert!(preview.valid);
        assert_eq!(preview.stats.keys, 3);
        assert_eq!(preview.stats.depth, 4);
        assert_eq!(preview.stats.top_type, "object");
        assert_eq!(preview.stats.lines, 10);
        assert!(!preview.truncated);
    }

    #[test]
    fn invalid_preview_has_empty_output() {
        let preview = preview_of("paste", "{\"a\":", &pretty(2));
        assert!(!preview.valid);
        assert!(preview.output.is_empty());
        assert!(preview.error.is_some());
        assert_eq!(preview.stats.top_type, "");
    }

    #[test]
    fn unicode_content_round_trips() {
        let source = "{\"中文\":\"表情🙂\"}";
        assert_eq!(render(source, &minify()), source);
    }

    #[test]
    fn output_name_by_mode() {
        assert_eq!(output_name_for(Path::new("/tmp/data.json"), "pretty"), "data-格式化.json");
        assert_eq!(output_name_for(Path::new("/tmp/data.txt"), "minify"), "data-压缩.json");
    }

    #[test]
    fn bom_is_ignored() {
        assert_eq!(render("\u{feff}{\"a\":1}", &minify()), "{\"a\":1}");
    }
}
