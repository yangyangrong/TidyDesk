//! PDF 合并模块（本地执行，使用 lopdf）。
//!
//! - probe_pdfs：探测每个 PDF 的页数、大小、是否需要密码（V1 不支持加密文件）。
//! - merge_pdfs：按用户给定顺序把多个 PDF 合并为一个新文件，可选保留书签（每个输入文件首页一个书签）。
//! - 不修改输入文件；目标文件已存在时自动编号，避免覆盖。
//! - 中途任一文件加载失败即整体失败，不生成伪成功输出。

use lopdf::{Bookmark, Document, Object};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/* ============================ 契约类型 ============================ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfProbe {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    /// 页数；解析失败或加密时为 0。
    pub pages: usize,
    /// 是否需要密码（V1 不支持）。
    pub encrypted: bool,
    /// 探测错误信息（可为空）。
    pub error: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePdfRequest {
    /// 按用户排序后的输入文件路径。
    pub files: Vec<String>,
    /// 输出文件名（可含或不含 .pdf 后缀）。为空时用默认名。
    pub output_name: String,
    /// 输出文件夹。为空时取第一个输入文件的所在目录。
    pub output_dir: String,
    /// 是否为每个输入文件首页生成书签。
    pub keep_bookmarks: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSegment {
    pub name: String,
    /// 起始页（1 基，合并后文档中的页号）。
    pub from: usize,
    /// 结束页（含）。
    pub to: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePdfResult {
    pub task_id: String,
    pub output_path: String,
    pub output_dir: String,
    pub files_count: usize,
    pub total_pages: usize,
    pub bytes: u64,
    pub segments: Vec<PageSegment>,
}

/* ============================ 工具函数 ============================ */

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_string()
}

/// 判断 trailer 是否含 Encrypt（加密文件）。
fn is_encrypted(doc: &Document) -> bool {
    doc.trailer.get(b"Encrypt").is_ok()
}

/// 探测单个 PDF。
fn probe_one(path: &Path) -> PdfProbe {
    let name = file_name(path);
    let bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let base = || PdfProbe {
        path: path.to_string_lossy().to_string(),
        name: name.clone(),
        bytes,
        pages: 0,
        encrypted: false,
        error: String::new(),
    };
    if !path.exists() {
        let mut p = base();
        p.error = "文件不存在".into();
        return p;
    }
    match Document::load(path) {
        Ok(doc) => {
            let encrypted = is_encrypted(&doc);
            let pages = if encrypted { 0 } else { doc.get_pages().len() };
            let mut probe = base();
            probe.pages = pages;
            probe.encrypted = encrypted;
            if encrypted {
                probe.error = "此文件需要密码，V1 暂不支持加密 PDF".into();
            }
            probe
        }
        Err(e) => {
            let mut p = base();
            p.error = format!("无法读取 PDF：{e}");
            p
        }
    }
}

/// 若目标文件已存在，追加 -1、-2 ... 后缀避免覆盖。
fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let candidate = if name.trim().is_empty() {
        dir.join("合并文档.pdf")
    } else if name.to_ascii_lowercase().ends_with(".pdf") {
        dir.join(name)
    } else {
        dir.join(format!("{name}.pdf"))
    };
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = candidate.extension().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pdf".into());
    let parent = candidate.parent().unwrap_or(Path::new("."));
    let mut i = 1u32;
    loop {
        let candidate = parent.join(format!("{}_{}.{}", stem, i, ext));
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
    }
}

/* ============================ 命令 ============================ */

/// 探测多个 PDF（只读，不修改文件）。
#[tauri::command]
pub async fn probe_pdfs(paths: Vec<String>) -> Result<Vec<PdfProbe>, String> {
    let paths = paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if paths.is_empty() {
            return Err("请先选择 PDF 文件".into());
        }
        let mut out = Vec::with_capacity(paths.len());
        for p in &paths {
            out.push(probe_one(Path::new(p)));
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 合并 PDF。按 files 顺序合并，返回输出信息与页段范围。
#[tauri::command]
pub async fn merge_pdfs(req: MergePdfRequest) -> Result<MergePdfResult, String> {
    tauri::async_runtime::spawn_blocking(move || merge_inner(req))
        .await
        .map_err(|e| e.to_string())?
}

fn merge_inner(req: MergePdfRequest) -> Result<MergePdfResult, String> {
    if req.files.len() < 2 {
        return Err("至少需要 2 个 PDF 才能合并".into());
    }

    // 解析并校验所有输入
    let mut docs: Vec<(String, Document)> = Vec::new();
    for f in &req.files {
        let path = Path::new(f);
        if !path.exists() {
            return Err(format!("文件不存在：{}", file_name(path)));
        }
        let doc = Document::load(path)
            .map_err(|e| format!("无法读取 {}：{e}", file_name(path)))?;
        if is_encrypted(&doc) {
            return Err(format!("「{}」需要密码，V1 暂不支持加密 PDF", file_name(path)));
        }
        if doc.get_pages().is_empty() {
            return Err(format!("「{}」没有可合并的页面", file_name(path)));
        }
        docs.push((file_name(path), doc));
    }

    // 输出目录：优先用户指定，否则取第一个输入文件所在目录
    let output_dir = if req.output_dir.trim().is_empty() {
        Path::new(&req.files[0])
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(&req.output_dir)
    };
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出文件夹：{e}"))?;
    let dest = unique_dest(&output_dir, &req.output_name);

    // ===== 合并（参照 lopdf 官方 merge 示例）=====
    let mut max_id = 1u32;
    let mut documents_pages: BTreeMap<(u32, u16), Object> = BTreeMap::new();
    let mut documents_objects: Vec<((u32, u16), Object)> = Vec::new();
    let mut catalog_object: Option<((u32, u16), Object)> = None;
    let mut pages_object: Option<((u32, u16), Object)> = None;
    let mut segments: Vec<PageSegment> = Vec::new();
    let mut total_pages = 0usize;
    // 按合并顺序收集的页面对象 ID。
    let mut page_kids: Vec<(u32, u16)> = Vec::new();

    let mut merged = Document::with_version("1.5");

    for (name, mut doc) in docs.into_iter() {
        let page_count = doc.get_pages().len();
        let from = total_pages + 1;
        let to = total_pages + page_count;
        segments.push(PageSegment { name: name.clone(), from, to });
        total_pages += page_count;

        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let pages = doc.get_pages();
        if let Some((_, first_page_id)) = pages.iter().next() {
            let first_page_id = *first_page_id;
            if req.keep_bookmarks {
                merged.add_bookmark(
                    Bookmark::new(name.clone(), [0.0, 0.0, 0.0], 0, first_page_id),
                    None,
                );
            }
        }
        for (_, object_id) in pages {
            if let Ok(obj) = doc.get_object(object_id) {
                documents_pages.insert(object_id, obj.to_owned());
                page_kids.push(object_id);
            }
        }
        documents_objects.extend(doc.objects);
    }

    // 处理非 Page 对象：挑一个 Catalog 和一个 Pages 作为根节点
    for (object_id, object) in documents_objects.into_iter() {
        match object.type_name().unwrap_or("") {
            "Catalog" => {
                if catalog_object.is_none() {
                    catalog_object = Some((object_id, object));
                }
            }
            "Pages" => {
                if let Ok(dict) = object.as_dict() {
                    let mut dict = dict.clone();
                    if let Some((_, ref existing)) = pages_object {
                        if let Ok(old) = existing.as_dict() {
                            dict.extend(old);
                        }
                    }
                    pages_object = Some((
                        if let Some((id, _)) = pages_object { id } else { object_id },
                        Object::Dictionary(dict),
                    ));
                }
            }
            "Page" | "Outlines" | "Outline" => {}
            _ => {
                merged.objects.insert(object_id, object);
            }
        }
    }

    let (catalog_id, catalog_object) = catalog_object.ok_or("合并失败：未找到 Catalog")?;
    let (pages_id, pages_object) = pages_object.ok_or("合并失败：未找到 Pages 根节点")?;

    // 每个 Page 的 Parent 指向新的 Pages 根
    for (object_id, object) in documents_pages.into_iter() {
        if let Ok(dict) = object.as_dict() {
            let mut dict = dict.clone();
            dict.set("Parent", pages_id);
            merged.objects.insert(object_id, Object::Dictionary(dict));
        }
    }

    // 重建 Pages：Count + Kids
    if let Ok(dict) = pages_object.as_dict() {
        let mut dict = dict.clone();
        dict.set("Count", total_pages as u32);
        // 页面 ID 在 renumber 前先按合并顺序收集；此处构造 Kids。
        // 注意：merged.renumber_objects() 之后所有引用会同步更新。
        let kids: Vec<Object> = page_kids.iter().map(|id| Object::Reference(*id)).collect();
        dict.set("Kids", kids);
        merged.objects.insert(pages_id, Object::Dictionary(dict));
    }

    // 重建 Catalog
    if let Ok(dict) = catalog_object.as_dict() {
        let mut dict = dict.clone();
        dict.set("Pages", pages_id);
        dict.remove(b"Outlines");
        if req.keep_bookmarks {
            dict.set("PageMode", "UseOutlines");
        }
        merged.objects.insert(catalog_id, Object::Dictionary(dict));
    }
    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.len() as u32;
    merged.renumber_objects();
    merged.adjust_zero_pages();
    if req.keep_bookmarks {
        if let Some(n) = merged.build_outline() {
            if let Ok(Object::Dictionary(ref mut dict)) = merged.get_object_mut(catalog_id) {
                dict.set("Outlines", Object::Reference(n));
            }
        }
    }

    merged.save(&dest).map_err(|e| format!("保存合并结果失败：{e}"))?;

    let bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let task_id = format!("task-{}", chrono::Utc::now().timestamp_millis());
    Ok(MergePdfResult {
        task_id,
        output_path: dest.to_string_lossy().to_string(),
        output_dir: output_dir.to_string_lossy().to_string(),
        files_count: segments.len(),
        total_pages,
        bytes,
        segments,
    })
}

/// 用系统默认程序打开文件或目录。
#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(&path).status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer").arg(&path).status();
    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open").arg(&path).status();
    status.map(|_| ()).map_err(|e| e.to_string())
}

