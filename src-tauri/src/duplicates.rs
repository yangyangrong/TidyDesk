//! 重复文件查找：按大小分桶 + SHA-256 精确比对识别重复文件。
//! 只读扫描，默认只报告；可选把重复项移动到隔离文件夹（可撤回），不提供永久删除。
use crate::contract::{
    AppError, Progress, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT,
};
use crate::image_compress::cancel_map;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, SystemTime},
};
use tauri::Emitter;

const QUARANTINE_DIR: &str = "TidyDesk 隔离文件夹";
const MANIFEST_NAME: &str = "quarantine-manifest.json";

/* ==================== 请求与响应 ==================== */

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    pub dirs: Vec<String>,
    pub recursive: bool,
    /// 排除的目录名（不含路径）。
    pub exclude_dirs: Vec<String>,
    /// 最小文件大小（字节），小于此值跳过。
    pub min_size: u64,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// 修改时间（Unix 毫秒）。
    pub modified: i64,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: u64,
    pub files: Vec<DuplicateFile>,
    /// 建议保留项的索引（最短路径；相同则最早修改）。
    pub keep_index: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub task_id: String,
    pub groups: Vec<DuplicateGroup>,
    pub total_files: usize,
    pub duplicate_groups: usize,
    /// 重复文件可释放的空间（不含建议保留项）。
    pub wasted_bytes: u64,
    pub scanned: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineRequest {
    /// 要隔离的文件完整路径（不含建议保留项，由用户勾选）。
    pub files: Vec<String>,
    /// 隔离根目录；为空时使用每个文件所在盘/父目录下的默认值。
    pub quarantine_dir: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineRecord {
    pub original: String,
    pub quarantined: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineResult {
    pub task_id: String,
    pub moved: usize,
    pub failed: usize,
    pub manifest_path: String,
    pub errors: Vec<OrganizeErrorItem>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeErrorItem {
    pub file: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRequest {
    /// 指定要撤回的清单文件；为空则使用最近一次。
    pub manifest_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub restored: usize,
    pub failed: usize,
    pub errors: Vec<OrganizeErrorItem>,
}

/* ==================== 工具 ==================== */

fn modified_millis(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_tidydesk_output(name: &str) -> bool {
    name == QUARANTINE_DIR || name == "TidyDesk 整理输出" || name == "整理报告.csv"
}

/// 分块计算文件 SHA-256，避免一次性加载大文件。
fn hash_file(path: &Path) -> Result<String, std::io::Error> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn scan_one_dir(
    dir: &Path,
    recursive: bool,
    exclude_dirs: &[String],
    min_size: u64,
    bucket: &mut HashMap<u64, Vec<DuplicateFile>>,
    scanned: &mut usize,
    skipped: &mut usize,
    errors: &mut Vec<String>,
) {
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
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("无法读取「{name}」：{e}"));
                continue;
            }
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            *skipped += 1;
            continue;
        }
        if ft.is_dir() {
            if recursive && !is_tidydesk_output(&name) && !exclude_dirs.iter().any(|x| x == &name) {
                scan_one_dir(&path, recursive, exclude_dirs, min_size, bucket, scanned, skipped, errors);
            }
            continue;
        }
        if !ft.is_file() || meta.len() < min_size {
            *skipped += 1;
            continue;
        }
        // 按大小分桶：相同大小才进入后续哈希比对。
        let f = DuplicateFile {
            path: path.to_string_lossy().to_string(),
            name,
            size: meta.len(),
            modified: modified_millis(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)),
            hash: String::new(),
        };
        bucket.entry(meta.len()).or_default().push(f);
        *scanned += 1;
    }
}

/* ==================== 命令 ==================== */

#[tauri::command]
pub async fn scan_duplicates(
    app: tauri::AppHandle,
    req: ScanRequest,
) -> Result<ScanResult, String> {
    if req.dirs.is_empty() {
        return Err("请先选择扫描文件夹".into());
    }
    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("dup-{}", chrono::Utc::now().timestamp_millis()));
    let flag = Arc::new(AtomicBool::new(false));
    cancel_map()
        .lock()
        .map_err(|e| e.to_string())?
        .insert(task_id.clone(), flag.clone());
    let emit_task = task_id.clone();

    let total_dirs = req.dirs.len();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut bucket: HashMap<u64, Vec<DuplicateFile>> = HashMap::new();
        let mut scanned = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();

        for (di, d) in req.dirs.iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            scan_one_dir(
                Path::new(d),
                req.recursive,
                &req.exclude_dirs,
                req.min_size,
                &mut bucket,
                &mut scanned,
                &mut skipped,
                &mut errors,
            );
            let _ = app.emit(
                EVENT_TASK_PROGRESS,
                Progress {
                    task_id: emit_task.clone(),
                    completed: di + 1,
                    total: total_dirs,
                    current: d.clone(),
                    status: TaskStatus::Running,
                    succeeded: di + 1,
                    failed: 0,
                },
            );
        }

        // 只对大小 >= 2 的桶做哈希（单个文件不可能重复）。
        let buckets_with_dups: Vec<_> = bucket
            .into_iter()
            .filter(|(_, v)| v.len() >= 2)
            .collect();
        let bucket_total = buckets_with_dups.len();
        let mut groups: Vec<DuplicateGroup> = Vec::new();
        let mut wasted = 0u64;

        for (bi, (_size, mut files)) in buckets_with_dups.into_iter().enumerate() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            let mut by_hash: HashMap<String, Vec<DuplicateFile>> = HashMap::new();
            for mut f in files.drain(..) {
                match hash_file(Path::new(&f.path)) {
                    Ok(h) => {
                        f.hash = h.clone();
                        by_hash.entry(h).or_default().push(f);
                    }
                    Err(e) => errors.push(format!("无法读取「{}」：{e}", f.name)),
                }
            }
            for (hash, group_files) in by_hash {
                if group_files.len() < 2 {
                    continue;
                }
                // 建议保留：路径最短；相同则修改时间最早。
                let keep_index = group_files
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        let pa = a.1.path.len().cmp(&b.1.path.len());
                        if pa == std::cmp::Ordering::Equal {
                            a.1.modified.cmp(&b.1.modified)
                        } else {
                            pa
                        }
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let size = group_files.first().map(|f| f.size).unwrap_or(0);
                wasted += size * (group_files.len() as u64 - 1);
                groups.push(DuplicateGroup { hash, size, files: group_files, keep_index });
            }
            let _ = app.emit(
                EVENT_TASK_PROGRESS,
                Progress {
                    task_id: emit_task.clone(),
                    completed: bi + 1,
                    total: bucket_total,
                    current: format!("比对第 {}/{} 组", bi + 1, bucket_total),
                    status: TaskStatus::Running,
                    succeeded: groups.len(),
                    failed: 0,
                },
            );
            std::thread::sleep(Duration::from_millis(3));
        }
        groups.sort_by(|a, b| b.size.cmp(&a.size));
        let duplicate_groups = groups.len();

        let _ = app.emit(
            EVENT_TASK_RESULT,
            TaskResult {
                task_id: emit_task.clone(),
                status: TaskStatus::Succeeded,
                outputs: Vec::new(),
                failed: Vec::<AppError>::new(),
            },
        );
        if let Ok(mut map) = cancel_map().lock() {
            map.remove(&emit_task);
        }

        ScanResult {
            task_id: emit_task,
            groups,
            total_files: scanned,
            duplicate_groups,
            wasted_bytes: wasted,
            scanned,
            skipped,
            errors,
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(result)
}

#[tauri::command]
pub async fn restore_files(req: RestoreRequest) -> Result<RestoreResult, String> {
    let manifest = if req.manifest_path.trim().is_empty() {
        return Err("未指定撤回清单".into());
    } else {
        PathBuf::from(&req.manifest_path)
    };
    if !manifest.exists() {
        return Err("撤回清单不存在或已被移动".into());
    }
    let text = fs::read_to_string(&manifest).map_err(|e| format!("读取撤回清单失败：{e}"))?;
    let records: Vec<QuarantineRecord> =
        serde_json::from_str(&text).map_err(|e| format!("撤回清单格式错误：{e}"))?;

    let mut restored = 0usize;
    let mut failed = 0usize;
    let mut errors = Vec::new();
    for rec in &records {
        let quarantined = PathBuf::from(&rec.quarantined);
        let original = PathBuf::from(&rec.original);
        if !quarantined.exists() {
            failed += 1;
            errors.push(OrganizeErrorItem { file: rec.name.clone(), code: "SOURCE_NOT_FOUND".into(), message: "隔离文件不存在，可能已被移动".into() });
            continue;
        }
        if let Some(parent) = original.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                failed += 1;
                errors.push(OrganizeErrorItem { file: rec.name.clone(), code: "OUTPUT_UNWRITABLE".into(), message: format!("无法恢复原目录：{e}") });
                continue;
            }
        }
        if original.exists() {
            failed += 1;
            errors.push(OrganizeErrorItem { file: rec.name.clone(), code: "TARGET_EXISTS".into(), message: "原位置已存在同名文件".into() });
            continue;
        }
        if let Err(e) = fs::rename(&quarantined, &original) {
            failed += 1;
            errors.push(OrganizeErrorItem { file: rec.name.clone(), code: "MOVE_FAILED".into(), message: format!("恢复失败：{e}") });
            continue;
        }
        restored += 1;
    }
    // 恢复后删除清单（若已全部恢复）。
    if failed == 0 {
        let _ = fs::remove_file(&manifest);
    }
    Ok(RestoreResult { restored, failed, errors })
}

#[tauri::command]
pub async fn quarantine_files(req: QuarantineRequest) -> Result<QuarantineResult, String> {
    if req.files.is_empty() {
        return Err("请先勾选要隔离的文件".into());
    }
    let task_id = req
        .task_id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("quarantine-{}", chrono::Utc::now().timestamp_millis()));
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let q_root = if req.quarantine_dir.trim().is_empty() {
        // 默认放在第一个文件的同级目录下，便于查找与撤回。
        let first = PathBuf::from(&req.files[0]);
        first.parent().unwrap_or(Path::new(".")).join(QUARANTINE_DIR)
    } else {
        PathBuf::from(&req.quarantine_dir).join(QUARANTINE_DIR)
    };
    let session_dir = q_root.join(&stamp);
    fs::create_dir_all(&session_dir).map_err(|e| format!("无法创建隔离目录：{e}"))?;

    let mut moved = 0usize;
    let mut failed = 0usize;
    let mut errors = Vec::new();
    let mut records = Vec::new();

    for src_str in &req.files {
        let src = PathBuf::from(src_str);
        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| src_str.clone());
        if !src.exists() {
            failed += 1;
            errors.push(OrganizeErrorItem { file: name, code: "SOURCE_NOT_FOUND".into(), message: "文件不存在".into() });
            continue;
        }
        // 同名冲突时编号。
        let mut dest = session_dir.join(&name);
        let mut n = 1;
        while dest.exists() {
            let dot = name.rfind('.');
            let candidate = match dot {
                Some(i) if i > 0 => format!("{}-{}{}", &name[..i], n, &name[i..]),
                _ => format!("{name}-{n}"),
            };
            dest = session_dir.join(candidate);
            n += 1;
        }
        if let Err(e) = fs::rename(&src, &dest) {
            failed += 1;
            errors.push(OrganizeErrorItem { file: name, code: "MOVE_FAILED".into(), message: format!("移动失败：{e}") });
            continue;
        }
        records.push(QuarantineRecord {
            original: src.to_string_lossy().to_string(),
            quarantined: dest.to_string_lossy().to_string(),
            name,
        });
        moved += 1;
    }

    // 写撤回清单：记录本次移动的原始位置。
    let manifest_path = session_dir.join(MANIFEST_NAME);
    let manifest = serde_json::to_string_pretty(&records).map_err(|e| e.to_string())?;
    let manifest_path = match fs::write(&manifest_path, manifest) {
        Ok(()) => manifest_path.to_string_lossy().to_string(),
        Err(e) => {
            errors.push(OrganizeErrorItem { file: MANIFEST_NAME.into(), code: "OUTPUT_UNWRITABLE".into(), message: format!("清单写入失败：{e}") });
            String::new()
        }
    };

    Ok(QuarantineResult { task_id, moved, failed, manifest_path, errors })
}

#[tauri::command]
pub async fn export_duplicates_csv(path: String, groups: Vec<DuplicateGroup>) -> Result<String, String> {
    let p = PathBuf::from(&path);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("无法创建目录：{e}"))?;
    }
    let mut text = String::from("\u{feff}哈希,文件名,完整路径,大小(字节),修改时间,建议保留\n");
    for g in &groups {
        for (i, f) in g.files.iter().enumerate() {
            text.push_str(&format!(
                "{},{},{},{},{},{}\n",
                &f.hash[..12.min(f.hash.len())],
                csv(&f.name),
                csv(&f.path),
                f.size,
                f.modified,
                if i == g.keep_index { "是" } else { "否" }
            ));
        }
    }
    fs::write(&p, text).map_err(|e| format!("导出失败：{e}"))?;
    Ok(p.to_string_lossy().to_string())
}

fn csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
