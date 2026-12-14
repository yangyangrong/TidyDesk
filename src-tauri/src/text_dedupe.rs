//! 文本去重模块（本地执行，纯 Rust 标准库）。
//!
//! - 按整行去重：默认保留第一次出现，可选保留最后一次出现。
//! - 比较前可去除首尾空白、忽略大小写；空行默认参与去重，可选直接删除。
//! - 按字节处理：合法 UTF-8 用 Unicode 规则 trim / lowercase，非法字节按 ASCII 处理并原样透传。
//! - 预览与执行共用同一套核心算法，避免「看到的」和「写出的」不一致。
//! - 输出新文件且自动避开同名，绝不修改源文件。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/* ============================ 契约类型 ============================ */

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupeOptions {
    /// 比较前去除首尾空白，默认 true。
    #[serde(default = "default_trim")]
    pub trim: bool,
    /// 忽略大小写，默认 false。
    #[serde(default)]
    pub ignore_case: bool,
    /// 保留空行（参与去重，只留一条），false 时直接删除所有空行。默认 true。
    #[serde(default = "default_keep_empty")]
    pub keep_empty: bool,
    /// 重复策略：first（保留第一次出现）/ last（保留最后一次出现）。默认 first。
    #[serde(default = "default_strategy")]
    pub strategy: String,
}

fn default_trim() -> bool { true }
fn default_keep_empty() -> bool { true }
fn default_strategy() -> String { "first".into() }

const FALLBACK_OUTPUT_NAME: &str = "去重结果.txt";

impl Default for DedupeOptions {
    fn default() -> Self {
        Self { trim: true, ignore_case: false, keep_empty: true, strategy: "first".into() }
    }
}

pub fn options_from(value: &Value) -> Result<DedupeOptions, String> {
    if value.is_null() { return Ok(DedupeOptions::default()); }
    if !value.is_object() { return Err("去重参数必须是对象".into()); }
    serde_json::from_value(value.clone()).map_err(|e| format!("去重参数无效：{e}"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRef {
    /// 原文件行号（1 基）。
    pub line: usize,
    /// 行内容（仅用于展示，非法字节用替换符显示）。
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupePreview {
    pub source_name: String,
    pub original_lines: usize,
    pub result_lines: usize,
    pub removed_lines: usize,
    pub strategy: String,
    /// 结果前若干行（用于「按原顺序保留首次出现」的预览）。
    pub kept: Vec<LineRef>,
    /// 被删除行的位置与内容。
    pub removed: Vec<LineRef>,
    /// kept / removed 是否还有未展示的行。
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupeStats {
    pub original_lines: usize,
    pub result_lines: usize,
    pub removed_lines: usize,
}

const PREVIEW_LIMIT: usize = 40;

/* ============================ 核心算法 ============================ */

struct DedupeOutcome {
    /// 保留行的原始字节（不含换行符）。
    kept: Vec<Vec<u8>>,
    removed: Vec<LineRef>,
    original_lines: usize,
    trailing_newline: bool,
}

/// 按 `\n` 切行；`\r` 留在行尾以保留原始 CRLF。末尾换行符单独记录。
fn split_lines(data: &[u8]) -> (Vec<Vec<u8>>, bool) {
    if data.is_empty() { return (Vec::new(), false); }
    let trailing = data.ends_with(b"\n");
    let mut lines: Vec<Vec<u8>> = data.split(|b| *b == b'\n').map(|s| s.to_vec()).collect();
    if trailing { lines.pop(); }
    (lines, trailing)
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(|b| b.is_ascii_whitespace()) { bytes = &bytes[1..]; }
    while bytes.last().is_some_and(|b| b.is_ascii_whitespace()) { bytes = &bytes[..bytes.len() - 1]; }
    bytes
}

/// 生成用于比较的 key：合法 UTF-8 走 Unicode 规则，非法字节按 ASCII 处理。
fn normalize_key(line: &[u8], opts: &DedupeOptions) -> Vec<u8> {
    let mut slice = line;
    if opts.trim {
        slice = match std::str::from_utf8(slice) {
            Ok(text) => text.trim().as_bytes(),
            Err(_) => trim_ascii(slice),
        };
    }
    if opts.ignore_case {
        return match std::str::from_utf8(slice) {
            Ok(text) => text.to_lowercase().into_bytes(),
            Err(_) => slice.iter().map(|b| b.to_ascii_lowercase()).collect(),
        };
    }
    slice.to_vec()
}

fn dedupe(data: &[u8], opts: &DedupeOptions) -> DedupeOutcome {
    let (lines, trailing_newline) = split_lines(data);
    let original_lines = lines.len();
    let keys: Vec<Vec<u8>> = lines.iter().map(|line| normalize_key(line, opts)).collect();

    // last 策略：先记录每个 key 最后一次出现的位置，输出时仍按原顺序。
    let mut last_index: HashMap<Vec<u8>, usize> = HashMap::with_capacity(keys.len());
    for (index, key) in keys.iter().enumerate() {
        last_index.insert(key.clone(), index);
    }
    let keep_last = opts.strategy == "last";
    let mut seen: HashSet<Vec<u8>> = HashSet::with_capacity(keys.len());
    let mut keep = vec![false; lines.len()];

    for (index, key) in keys.iter().enumerate() {
        if !opts.keep_empty && key.is_empty() { continue; }
        if keep_last {
            if last_index.get(key) == Some(&index) { keep[index] = true; }
        } else if seen.insert(key.clone()) {
            keep[index] = true;
        }
    }

    let mut kept = Vec::with_capacity(keep.iter().filter(|v| **v).count());
    let mut removed = Vec::new();
    for (index, line) in lines.into_iter().enumerate() {
        if keep[index] {
            kept.push(line);
        } else if removed.len() < PREVIEW_LIMIT {
            removed.push(LineRef { line: index + 1, text: String::from_utf8_lossy(&line).into_owned() });
        }
    }
    DedupeOutcome { kept, removed, original_lines, trailing_newline }
}

/// 把保留行拼回字节流：`\r` 已在行尾，原样拼接即可还原 CRLF。
fn render(outcome: &DedupeOutcome) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, line) in outcome.kept.iter().enumerate() {
        if index > 0 { out.push(b'\n'); }
        out.extend_from_slice(line);
    }
    if outcome.trailing_newline && !outcome.kept.is_empty() { out.push(b'\n'); }
    out
}

fn stats(outcome: &DedupeOutcome) -> DedupeStats {
    DedupeStats {
        original_lines: outcome.original_lines,
        result_lines: outcome.kept.len(),
        removed_lines: outcome.original_lines.saturating_sub(outcome.kept.len()),
    }
}

fn preview_of(source_name: &str, data: &[u8], opts: &DedupeOptions) -> DedupePreview {
    let outcome = dedupe(data, opts);
    let stats = stats(&outcome);
    let kept = outcome.kept.iter().take(PREVIEW_LIMIT).enumerate().map(|(index, line)| LineRef {
        line: index + 1,
        text: String::from_utf8_lossy(line).into_owned(),
    }).collect::<Vec<_>>();
    DedupePreview {
        source_name: source_name.to_string(),
        original_lines: stats.original_lines,
        result_lines: stats.result_lines,
        removed_lines: stats.removed_lines,
        strategy: opts.strategy.clone(),
        kept,
        removed: outcome.removed,
        truncated: stats.result_lines > PREVIEW_LIMIT || stats.original_lines.saturating_sub(stats.result_lines) > PREVIEW_LIMIT,
    }
}

/* ============================ 文件工具与命令 ============================ */

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// 目标已存在时追加 -1、-2，绝不覆盖已有文件。
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let name = if name.trim().is_empty() { FALLBACK_OUTPUT_NAME } else { name };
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

/// 文件模式下的输出名：保留原扩展名，主文件名追加「-去重」。
fn output_name_for(input: &Path) -> String {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    format!("{stem}-去重{ext}")
}

/// 只读预览粘贴文本：只算统计与预览行，绝不写文件。
#[tauri::command]
pub async fn preview_dedupe_text(text: String, options: Value) -> Result<DedupePreview, String> {
    let opts = options_from(&options)?;
    tauri::async_runtime::spawn_blocking(move || Ok(preview_of("粘贴文本", text.as_bytes(), &opts)))
        .await.map_err(|e| e.to_string())?
}

/// 只读预览：文件（多文件时预览第一个，界面需提示）。
#[tauri::command]
pub async fn preview_dedupe_file(path: String, options: Value) -> Result<DedupePreview, String> {
    let opts = options_from(&options)?;
    tauri::async_runtime::spawn_blocking(move || {
        let input = PathBuf::from(&path);
        if !input.exists() { return Err(format!("文件不存在：{path}")); }
        let data = fs::read(&input).map_err(|e| format!("读取文件失败：{e}"))?;
        Ok(preview_of(&file_name(&input), &data, &opts))
    }).await.map_err(|e| e.to_string())?
}

/// 把一段字节去重后写入输出目录，返回统计与最终路径。
/// 由 task.rs 的 runner 适配器调用，工具本身不感知任务中心。
pub fn dedupe_to_file(data: &[u8], opts: &DedupeOptions, dir: &Path, name: &str) -> Result<(DedupeStats, PathBuf), String> {
    fs::create_dir_all(dir).map_err(|e| format!("无法创建输出文件夹：{e}"))?;
    let outcome = dedupe(data, opts);
    let stats = stats(&outcome);
    let dest = unique_dest(dir, name);
    fs::write(&dest, render(&outcome)).map_err(|e| format!("写入结果失败：{e}"))?;
    Ok((stats, dest))
}

pub fn output_name_for_input(path: &Path) -> String { output_name_for(path) }

/* ============================ 单元测试 ============================ */

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(trim: bool, ignore_case: bool, keep_empty: bool, strategy: &str) -> DedupeOptions {
        DedupeOptions { trim, ignore_case, keep_empty, strategy: strategy.into() }
    }

    fn result(input: &str, opts: &DedupeOptions) -> String {
        let outcome = dedupe(input.as_bytes(), opts);
        String::from_utf8(render(&outcome)).unwrap()
    }

    #[test]
    fn keeps_first_occurrence_by_default() {
        let o = opts(true, false, true, "first");
        assert_eq!(result("a\nb\na\nc\nb\n", &o), "a\nb\nc\n");
    }

    #[test]
    fn keeps_last_occurrence_and_original_order() {
        let o = opts(true, false, true, "last");
        assert_eq!(result("a\nb\na\nc\nb\n", &o), "a\nc\nb\n");
    }

    #[test]
    fn trim_and_ignore_case() {
        let o = opts(true, true, true, "first");
        assert_eq!(result(" Apple \napple\nBANANA\nbanana\n", &o), " Apple \nBANANA\n");
    }

    #[test]
    fn trim_off_distinguishes_spaces() {
        let o = opts(false, false, true, "first");
        assert_eq!(result(" a \na\n", &o), " a \na\n");
    }

    #[test]
    fn empty_lines_can_be_kept_or_removed() {
        let keep = opts(true, false, true, "first");
        assert_eq!(result("a\n\nb\n\n", &keep), "a\n\nb\n");
        let drop = opts(true, false, false, "first");
        assert_eq!(result("a\n\nb\n  \n", &drop), "a\nb\n");
    }

    #[test]
    fn preserves_crlf_and_missing_trailing_newline() {
        let o = opts(true, false, true, "first");
        assert_eq!(result("a\r\nb\r\na\r\n", &o), "a\r\nb\r\n");
        assert_eq!(result("a\na", &o), "a");
    }

    #[test]
    fn invalid_utf8_bytes_pass_through() {
        let o = opts(true, false, true, "first");
        let mut input = b"\xff\xfe line\n".to_vec();
        input.extend_from_slice(b"\xff\xfe line\n");
        let outcome = dedupe(&input, &o);
        assert_eq!(outcome.kept.len(), 1);
        assert_eq!(render(&outcome), b"\xff\xfe line\n");
    }

    #[test]
    fn preview_reports_positions_and_counts() {
        let o = opts(true, false, true, "first");
        let p = preview_of("sample.txt", "a\nb\na\n".as_bytes(), &o);
        assert_eq!((p.original_lines, p.result_lines, p.removed_lines), (3, 2, 1));
        assert_eq!(p.removed[0].line, 3);
        assert!(!p.truncated);
    }

    #[test]
    fn output_name_keeps_extension() {
        assert_eq!(output_name_for(Path::new("/tmp/notes.log")), "notes-去重.log");
        assert_eq!(output_name_for(Path::new("/tmp/README")), "README-去重");
    }
}
