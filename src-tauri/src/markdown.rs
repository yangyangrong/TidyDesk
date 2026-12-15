//! Markdown 文档读写（编辑器专用）
//!
//! 定位：编辑器是「工作区型」能力，不是「批量任务型」工具，因此**不进任务中心**。
//! - 单文档读写沿用项目既有的**单文件导出例外**（与 `export_json_text`、
//!   `export_duplicates_csv`、`export_compare_report` 同级）：不产生输出目录、不落任务明细。
//! - 图片粘贴落盘到文档同目录的 `assets/`，正文只写相对路径，保证文档可整体搬走。

use base64::Engine;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// 编辑上限：再大就不适合整篇载入文本框了。
const MAX_DOC_BYTES: u64 = 16 * 1024 * 1024;
/// 预览内嵌图片上限：base64 会膨胀 4/3，超过这个就别走 data URL。
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownDoc {
    pub path: String,
    pub name: String,
    pub content: String,
    pub bytes: usize,
    pub modified: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedMarkdown {
    pub path: String,
    pub name: String,
    pub bytes: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedImage {
    /// 正文里直接可用的相对路径，如 `assets/说明-20261214-211520.png`
    pub rel_path: String,
    pub abs_path: String,
    pub bytes: usize,
}

/// 外部修改检测用的文件指纹：修改时间（毫秒）+ 文件大小，轻量轮询即可。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStamp {
    pub modified_ms: u64,
    pub size: u64,
    pub modified: String,
}

#[tauri::command]
pub async fn markdown_stamp(path: String) -> Result<FileStamp, String> {
    tauri::async_runtime::spawn_blocking(move || stamp_of(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

fn stamp_of(source: &Path) -> Result<FileStamp, String> {
    let meta = fs::metadata(source).map_err(|e| format!("无法读取文件状态：{e}"))?;
    if !meta.is_file() {
        return Err("目标不是文件".into());
    }
    let modified = meta
        .modified()
        .map_err(|e| format!("无法读取修改时间：{e}"))?;
    let modified_ms = modified
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let local: chrono::DateTime<chrono::Local> = modified.into();
    Ok(FileStamp {
        modified_ms,
        size: meta.len(),
        modified: local.format("%Y-%m-%d %H:%M:%S").to_string(),
    })
}

/* ============================ 读取 ============================ */

#[tauri::command]
pub async fn read_markdown(path: String) -> Result<MarkdownDoc, String> {
    tauri::async_runtime::spawn_blocking(move || read_doc(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

fn read_doc(source: &Path) -> Result<MarkdownDoc, String> {
    let meta = fs::metadata(source).map_err(|e| format!("无法读取文件：{e}"))?;
    if !meta.is_file() {
        return Err("请选择一个 Markdown 文件".into());
    }
    if meta.len() > MAX_DOC_BYTES {
        return Err(format!(
            "文件偏大（{}），编辑器上限 16 MB",
            human_size(meta.len())
        ));
    }
    let bytes = fs::read(source).map_err(|e| format!("读取失败：{e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        "文件不是 UTF-8 编码，直接编辑会把中文写坏，先用文本工具转码".to_string()
    })?;
    // BOM 会让第一行标题失效，读入时剥掉；保存时不再写回。
    let content = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
    let modtime = meta.modified().ok().map(|t| {
        let local: chrono::DateTime<chrono::Local> = t.into();
        local.format("%Y-%m-%d %H:%M").to_string()
    });
    Ok(MarkdownDoc {
        path: source.to_string_lossy().to_string(),
        name: file_label(source),
        bytes: meta.len() as usize,
        content,
        modified: modtime,
    })
}

/* ============================ 保存 ============================ */

#[tauri::command]
pub async fn save_markdown(path: String, content: String) -> Result<SavedMarkdown, String> {
    tauri::async_runtime::spawn_blocking(move || write_doc(Path::new(&path), &content))
        .await
        .map_err(|e| e.to_string())?
}

fn write_doc(target: &Path, content: &str) -> Result<SavedMarkdown, String> {
    let dest = with_markdown_ext(target);
    write_atomic(&dest, content.as_bytes())?;
    Ok(SavedMarkdown {
        path: dest.to_string_lossy().to_string(),
        name: file_label(&dest),
        bytes: content.len(),
    })
}

/// 另存为时用户可能只填了名字，补上 `.md`；已有其它扩展名则尊重原样。
fn with_markdown_ext(target: &Path) -> PathBuf {
    match target.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => target.to_path_buf(),
        _ => target.with_extension("md"),
    }
}

/// 先写同目录临时文件再改名，避免写到一半崩溃把原文档截断。
fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("无法创建保存目录：{e}"))?;
        }
    }
    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "保存路径不合法".to_string())?;
    let tmp = dest.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| format!("写入临时文件失败：{e}"))?;
    if fs::rename(&tmp, dest).is_err() {
        // Windows 下目标已存在时改名会失败，退一步：先删再改，最后才直接覆盖写。
        let _ = fs::remove_file(dest);
        if fs::rename(&tmp, dest).is_err() {
            let _ = fs::remove_file(&tmp);
            fs::write(dest, bytes).map_err(|e| format!("保存失败：{e}"))?;
        }
    }
    Ok(())
}

/* ============================ 图片落盘 ============================ */

#[tauri::command]
pub async fn save_markdown_image(doc_path: String, data_base64: String) -> Result<SavedImage, String> {
    tauri::async_runtime::spawn_blocking(move || write_image(Path::new(&doc_path), &data_base64))
        .await
        .map_err(|e| e.to_string())?
}

fn write_image(doc: &Path, data_base64: &str) -> Result<SavedImage, String> {
    let payload = data_base64
        .split_once("base64,")
        .map(|(_, rest)| rest)
        .unwrap_or(data_base64)
        .trim();
    let bytes = decode_base64(payload)?;
    if bytes.is_empty() {
        return Err("剪贴板里的图片是空的".into());
    }
    let ext = sniff_image(&bytes).ok_or_else(|| "只支持 PNG / JPEG / GIF / WebP 图片".to_string())?;

    let dir = doc
        .parent()
        .ok_or_else(|| "文档路径不合法，请先保存文档".to_string())?
        .join("assets");
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建 assets 目录：{e}"))?;

    let stem = doc
        .file_stem()
        .and_then(|s| s.to_str())
        .map(safe_stem)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "image".to_string());
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("{stem}-{stamp}.{ext}");
    let mut index = 1;
    while dir.join(&name).exists() {
        index += 1;
        name = format!("{stem}-{stamp}-{index}.{ext}");
    }

    let abs = dir.join(&name);
    fs::write(&abs, &bytes).map_err(|e| format!("写入图片失败：{e}"))?;
    Ok(SavedImage {
        rel_path: format!("assets/{name}"),
        abs_path: abs.to_string_lossy().to_string(),
        bytes: bytes.len(),
    })
}

fn decode_base64(payload: &str) -> Result<Vec<u8>, String> {
    let engine = base64::engine::general_purpose::STANDARD;
    if let Ok(bytes) = engine.decode(payload) {
        return Ok(bytes);
    }
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(payload)
        .map_err(|_| "图片数据解码失败".to_string())
}

/// 文件名里只留字母数字和连字符下划线，避免空格/中文在 URL 里要转义。
fn safe_stem(stem: &str) -> String {
    let mut out = String::new();
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some("png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("gif");
    }
    if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

fn mime_of(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/* ============================ 预览图片 ============================ */

/// 预览里的相对图片转成 data URL：不依赖 asset 协议与 fs scope，桌面/浏览器行为一致。
#[tauri::command]
pub async fn read_image_data_url(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || image_data_url(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

fn image_data_url(source: &Path) -> Result<String, String> {
    let meta = fs::metadata(source).map_err(|e| format!("找不到图片：{e}"))?;
    if !meta.is_file() {
        return Err("图片路径不是文件".into());
    }
    if meta.len() > MAX_IMAGE_BYTES {
        return Err("图片超过 8 MB，预览跳过".into());
    }
    let bytes = fs::read(source).map_err(|e| format!("读取图片失败：{e}"))?;
    let ext = sniff_image(&bytes).ok_or_else(|| "不是可预览的图片格式".to_string())?;
    Ok(format!(
        "data:{};base64,{}",
        mime_of(ext),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/* ============================ 工具函数 ============================ */

fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("未命名.md")
        .to_string()
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tidydesk-md-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_then_read_roundtrip() {
        let dir = temp_dir("roundtrip");
        let file = dir.join("笔记.md");
        let saved = write_doc(&file, "# 标题\n\n正文。\n").unwrap();
        assert_eq!(saved.name, "笔记.md");
        let doc = read_doc(&file).unwrap();
        assert_eq!(doc.content, "# 标题\n\n正文。\n");
        assert_eq!(doc.name, "笔记.md");
        assert!(doc.modified.is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stamp_tracks_size_and_mtime() {
        let dir = temp_dir("stamp");
        let file = dir.join("a.md");
        fs::write(&file, "abc").unwrap();
        let first = stamp_of(&file).unwrap();
        assert_eq!(first.size, 3);
        assert!(first.modified_ms > 0);
        fs::write(&file, "abcdef").unwrap();
        let second = stamp_of(&file).unwrap();
        assert_eq!(second.size, 6);
        assert!(stamp_of(&dir).is_err(), "目录不是文件");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bom_is_stripped_on_read() {
        let dir = temp_dir("bom");
        let file = dir.join("bom.md");
        fs::write(&file, "\u{feff}# 标题".as_bytes()).unwrap();
        let doc = read_doc(&file).unwrap();
        assert_eq!(doc.content, "# 标题");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_utf8_is_rejected() {
        let dir = temp_dir("gbk");
        let file = dir.join("gbk.md");
        fs::write(&file, [0xFF, 0xFE, 0x00, 0x41]).unwrap();
        let err = read_doc(&file).unwrap_err();
        assert!(err.contains("UTF-8"), "应提示编码问题：{err}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_adds_extension_and_creates_parent() {
        let dir = temp_dir("ext");
        let target = dir.join("深层/目录/草稿");
        let saved = write_doc(&target, "内容").unwrap();
        assert!(saved.path.ends_with("草稿.md"), "应补 .md：{}", saved.path);
        assert!(Path::new(&saved.path).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overwrite_keeps_content_and_leaves_no_tmp() {
        let dir = temp_dir("overwrite");
        let file = dir.join("a.md");
        write_doc(&file, "旧内容旧内容").unwrap();
        write_doc(&file, "新").unwrap();
        assert_eq!(read_doc(&file).unwrap().content, "新");
        let leftovers = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0, "临时文件必须清理干净");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn image_goes_to_assets_with_relative_path() {
        let dir = temp_dir("image");
        let doc = dir.join("我的文档.md");
        fs::write(&doc, "# x").unwrap();
        // 1x1 PNG
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8AAAwAB/wF/1o1PAAAAAElFTkSuQmCC";
        let saved = write_image(&doc, &format!("data:image/png;base64,{png}")).unwrap();
        assert!(saved.rel_path.starts_with("assets/"), "{}", saved.rel_path);
        assert!(saved.rel_path.ends_with(".png"));
        assert!(saved.rel_path.contains("image-" ) || saved.rel_path.contains('-'), "文件名应带时间戳");
        assert!(Path::new(&saved.abs_path).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_image_names_are_numbered() {
        let dir = temp_dir("image2");
        let doc = dir.join("d.md");
        fs::write(&doc, "# x").unwrap();
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8AAAwAB/wF/1o1PAAAAAElFTkSuQmCC";
        let first = write_image(&doc, png).unwrap();
        let second = write_image(&doc, png).unwrap();
        assert_ne!(first.rel_path, second.rel_path, "同一秒内不应互相覆盖");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn non_image_payload_is_rejected() {
        let dir = temp_dir("wrong");
        let doc = dir.join("d.md");
        let err = write_image(&doc, "aGVsbG8gd29ybGQ=").unwrap_err();
        assert!(err.contains("只支持"), "{err}");
        assert!(fs::read_dir(&dir).unwrap().count() == 0, "失败不应留下目录或文件");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stem_is_sanitized() {
        // 空格/括号/中文都会被压成连字符，且不留首尾连字符
        assert_eq!(safe_stem("my doc (1)"), "my-doc-1");
        assert_eq!(safe_stem("  "), "");
        assert!(safe_stem(&"长".repeat(80)).len() <= 42);
    }

    #[test]
    fn data_url_mime_detected() {
        let dir = temp_dir("dataurl");
        let file = dir.join("a.png");
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8AAAwAB/wF/1o1PAAAAAElFTkSuQmCC";
        fs::write(&file, decode_base64(png).unwrap()).unwrap();
        let url = image_data_url(&file).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        fs::remove_dir_all(dir).unwrap();
    }
}
