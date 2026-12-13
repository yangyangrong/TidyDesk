//! 文件分类整理：扫描目录、按规则生成预览、复制文件到分类子目录。
//! 源文件只读，第一版仅复制、不移动、不删除源文件。
use crate::contract::{
    AppError, ErrorCode, Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use crate::image_compress::cancel_map;
use chrono::Datelike;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, SystemTime},
};
use tauri::Emitter;

/* ==================== 请求与响应 ==================== */

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeSettings {
    /// 分类规则：type / date / custom。
    pub rule: String,
    /// 日期风格：year-month / year-quarter（rule=date 时生效）。
    pub date_style: String,
    /// 自定义规则：文件名包含 contains 时归入 folder（rule=custom 时生效）。
    pub custom_rules: Vec<CustomRule>,
    /// 冲突策略：number / skip / stop。
    pub conflict: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRule {
    pub contains: String,
    pub folder: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    pub dir: String,
    pub recursive: bool,
    pub ignore_hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// 修改时间（Unix 毫秒）。
    pub modified: i64,
    pub is_dir: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub files: Vec<ScannedFile>,
    pub errors: Vec<String>,
    pub skipped: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRequest {
    pub files: Vec<ScannedFile>,
    pub settings: OrganizeSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    /// 源文件完整路径。
    pub source: String,
    pub name: String,
    /// 归类子目录名。
    pub folder: String,
    /// 目标相对路径：folder/name。
    pub target_rel: String,
    /// ready / conflict。
    pub status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    pub items: Vec<PreviewItem>,
    pub total: usize,
    pub folders: usize,
    pub conflicts: usize,
    pub unclassified: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRequest {
    pub files: Vec<ScannedFile>,
    pub settings: OrganizeSettings,
    pub output_dir: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeErrorItem {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeResult {
    pub task_id: String,
    pub output_dir: String,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub report_path: String,
    pub errors: Vec<OrganizeErrorItem>,
}

/* ==================== 分类规则 ==================== */

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn folder_by_type(name: &str) -> &'static str {
    match ext_of(name).as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" | "tiff"
        | "tif" | "raw" => "图片",
        "doc" | "docx" | "pdf" | "txt" | "md" | "rtf" | "odt" | "pages" => "文档",
        "xls" | "xlsx" | "csv" | "ods" | "numbers" => "表格",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "wma" | "mp4" | "avi" | "mov"
        | "mkv" | "wmv" | "flv" | "webm" => "音视频",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "tgz" => "压缩包",
        _ => "其他",
    }
}

fn modified_millis(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn folder_by_date(modified: i64, style: &str) -> String {
    let secs = (modified.max(0) / 1000) as i64;
    let dt = chrono::DateTime::<chrono::Local>::from(std::time::UNIX_EPOCH + Duration::from_secs(secs as u64));
    let year = dt.format("%Y").to_string();
    if style == "year-quarter" {
        let quarter = (dt.month() - 1) / 3 + 1;
        format!("{year}/Q{quarter}")
    } else {
        format!("{year}/{:02}", dt.month())
    }
}

/// 依据规则算出某个文件应归入的子目录；无法归类时返回 None。
fn classify(file: &ScannedFile, settings: &OrganizeSettings) -> Option<String> {
    match settings.rule.as_str() {
        "type" => Some(folder_by_type(&file.name).to_string()),
        "date" => Some(folder_by_date(file.modified, &settings.date_style)),
        "custom" => settings
            .custom_rules
            .iter()
            .find(|r| !r.contains.trim().is_empty() && file.name.contains(r.contains.trim()))
            .map(|r| {
                let f = r.folder.trim();
                if f.is_empty() { "未分类".into() } else { f.to_string() }
            }),
        _ => None,
    }
}

/* ==================== 预览规划（前端预览与执行共用） ==================== */

fn plan(items: &[ScannedFile], settings: &OrganizeSettings) -> (Vec<PreviewItem>, usize, usize, usize) {
    let mut used = HashSet::new();
    let mut folders = HashSet::new();
    let mut conflicts = 0usize;
    let mut unclassified = 0usize;
    let mut out = Vec::with_capacity(items.len());

    for file in items {
        let folder = match classify(file, settings) {
            Some(f) => f,
            None => {
                unclassified += 1;
                "未分类".to_string()
            }
        };
        folders.insert(folder.clone());
        let base_target = format!("{folder}/{}", file.name);
        let mut name = file.name.clone();
        let mut status = "ready";

        // 同一批内目标相对路径重复即视为冲突（大小写不敏感，避免 Windows 下覆盖）。
        let key = base_target.to_lowercase();
        if used.contains(&key) {
            conflicts += 1;
            match settings.conflict.as_str() {
                "number" => {
                    let dot = file.name.rfind('.');
                    let (stem, ext) = match dot {
                        Some(i) if i > 0 => (&file.name[..i], &file.name[i..]),
                        _ => (file.name.as_str(), ""),
                    };
                    let mut n = 1;
                    loop {
                        let candidate = format!("{stem}-{n}{ext}");
                        if !used.contains(&format!("{folder}/{}", candidate).to_lowercase()) {
                            name = candidate;
                            break;
                        }
                        n += 1;
                    }
                }
                "skip" | "stop" => status = "conflict",
                _ => {}
            }
        }
        let target_rel = format!("{folder}/{name}");
        used.insert(target_rel.to_lowercase());
        out.push(PreviewItem {
            source: file.path.clone(),
            name: file.name.clone(),
            folder,
            target_rel,
            status: status.to_string(),
        });
    }
    (out, folders.len(), conflicts, unclassified)
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn scan_organize(req: ScanRequest) -> Result<ScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&req.dir);
        if !root.is_dir() {
            return Err("所选路径不是文件夹".into());
        }
        let mut files = Vec::new();
        let mut errors = Vec::new();
        let mut skipped = 0usize;
        scan_dir(&root, req.recursive, req.ignore_hidden, 0, &mut files, &mut errors, &mut skipped);
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(ScanResult { files, errors, skipped })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn scan_dir(
    dir: &Path,
    recursive: bool,
    ignore_hidden: bool,
    depth: usize,
    files: &mut Vec<ScannedFile>,
    errors: &mut Vec<String>,
    skipped: &mut usize,
) {
    if depth > 32 {
        errors.push(format!("目录层级过深，已停止扫描：{}", dir.display()));
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            errors.push(format!("无法读取文件夹「{}」：{e}", dir.display()));
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if ignore_hidden && name.starts_with('.') {
            *skipped += 1;
            continue;
        }
        // 符号链接不跟随，逐项说明，避免循环与越界。
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("无法读取「{name}」：{e}"));
                continue;
            }
        };
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            errors.push(format!("已跳过符号链接「{name}」"));
            *skipped += 1;
            continue;
        }
        if file_type.is_dir() {
            if recursive {
                scan_dir(&path, recursive, ignore_hidden, depth + 1, files, errors, skipped);
            }
            continue;
        }
        if !file_type.is_file() {
            *skipped += 1;
            continue;
        }
        let size = meta.len();
        let modified = modified_millis(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH));
        files.push(ScannedFile {
            path: path.to_string_lossy().to_string(),
            name,
            size,
            modified,
            is_dir: false,
        });
    }
}

#[tauri::command]
pub async fn preview_organize(req: PreviewRequest) -> Result<PreviewResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (items, folders, conflicts, unclassified) = plan(&req.files, &req.settings);
        let total = items.len();
        Ok(PreviewResult { items, total, folders, conflicts, unclassified })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_organize(
    app: tauri::AppHandle,
    req: RunRequest,
) -> Result<OrganizeResult, String> {
    if req.files.is_empty() {
        return Err("请先扫描并选择文件".into());
    }
    let output_dir = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output_dir).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("organize-{}", chrono::Utc::now().timestamp_millis()));
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(task_id.clone(), flag.clone());

    let emit_task = task_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (planned, _folders, _conflicts, _unclassified) = plan(&req.files, &req.settings);
        let total = planned.len();
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut errors: Vec<OrganizeErrorItem> = Vec::new();
        let mut report: Vec<String> = Vec::new();
        let stop_mode = req.settings.conflict == "stop";

        for (i, item) in planned.iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                skipped += total - i;
                break;
            }
            if item.status == "conflict" {
                if stop_mode {
                    // 停止：保留后续文件不处理，逐项在报告中标明。
                    skipped += total - i;
                    break;
                }
                // skip：跳过该冲突项。
                skipped += 1;
                report.push(format!("{},{},跳过（冲突）", csv(&item.name), csv(&item.target_rel)));
                let _ = app.emit(
                    EVENT_TASK_PROGRESS,
                    Progress {
                        task_id: emit_task.clone(),
                        completed: i + 1,
                        total,
                        current: item.name.clone(),
                        status: TaskStatus::Running,
                        succeeded,
                        failed,
                    },
                );
                continue;
            }

            let source = PathBuf::from(&item.source);
            let dest = output_dir.join(&item.target_rel);
            let one: Result<(), (String, String)> = (|| {
                if !source.exists() {
                    return Err(("SOURCE_NOT_FOUND".into(), "源文件不存在".into()));
                }
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| ("OUTPUT_UNWRITABLE".into(), format!("无法创建分类目录：{e}")))?;
                }
                if dest.exists() {
                    return Err(("TARGET_EXISTS".into(), "目标文件已存在".into()));
                }
                fs::copy(&source, &dest).map_err(|e| ("COPY_FAILED".into(), format!("复制失败：{e}")))?;
                Ok(())
            })();
            match one {
                Ok(()) => {
                    succeeded += 1;
                    report.push(format!("{},{},成功", csv(&item.name), csv(&item.target_rel)));
                }
                Err((code, message)) => {
                    failed += 1;
                    errors.push(OrganizeErrorItem {
                        file: item.name.clone(),
                        code,
                        message,
                    });
                    report.push(format!("{},{},失败", csv(&item.name), csv(&item.target_rel)));
                }
            }
            let _ = app.emit(
                EVENT_TASK_PROGRESS,
                Progress {
                    task_id: emit_task.clone(),
                    completed: i + 1,
                    total,
                    current: item.name.clone(),
                    status: TaskStatus::Running,
                    succeeded,
                    failed,
                },
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        // 导出整理报告（CSV，UTF-8 BOM 便于 Excel 打开）。
        let report_path = output_dir.join("整理报告.csv");
        let mut csv_text = String::from("\u{feff}文件名,目标相对路径,结果\n");
        for line in &report {
            csv_text.push_str(line);
            csv_text.push('\n');
        }
        let report_path = match fs::write(&report_path, csv_text) {
            Ok(()) => report_path.to_string_lossy().to_string(),
            Err(e) => {
                errors.push(OrganizeErrorItem {
                    file: "整理报告.csv".into(),
                    code: "OUTPUT_UNWRITABLE".into(),
                    message: format!("报告写入失败：{e}"),
                });
                String::new()
            }
        };

        let status = if failed == 0 && skipped == 0 {
            TaskStatus::Succeeded
        } else if succeeded > 0 {
            TaskStatus::Partial
        } else {
            TaskStatus::Failed
        };
        let _ = app.emit(
            EVENT_TASK_RESULT,
            TaskResult {
                task_id: emit_task.clone(),
                status: status.clone(),
                outputs: Vec::new(),
                failed: errors
                    .iter()
                    .map(|e| AppError {
                        code: match e.code.as_str() {
                            "SOURCE_NOT_FOUND" => ErrorCode::SourceNotFound,
                            "TARGET_EXISTS" => ErrorCode::TargetExists,
                            "OUTPUT_UNWRITABLE" => ErrorCode::OutputUnwritable,
                            _ => ErrorCode::Unknown,
                        },
                        message: e.message.clone(),
                        file: Some(e.file.clone()),
                        detail: Some(e.code.clone()),
                    })
                    .collect(),
            },
        );
        if let Ok(mut map) = cancel_map().lock() {
            map.remove(&emit_task);
        }

        OrganizeResult {
            task_id: emit_task,
            output_dir: output_dir.to_string_lossy().to_string(),
            total,
            succeeded,
            failed,
            skipped,
            report_path,
            errors,
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(result)
}

fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
