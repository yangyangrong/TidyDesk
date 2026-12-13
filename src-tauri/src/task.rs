//! Unified task API: validate a registered tool, persist the task, then dispatch
//! through the runner key declared by that tool's manifest.

use crate::{
    contract::{AppError, ErrorCode, Progress, Task, TaskItem, TaskItemStatus, TaskRequest, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT},
    image_compress,
    organize,
    registry,
    storage::{TaskDetail, TaskStore},
};
use chrono::Utc;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, OnceLock}, time::UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Listener, State};
use uuid::Uuid;

static CANCELLATIONS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
fn cancellations() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    CANCELLATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct RunOutcome {
    total: usize,
    succeeded: usize,
    failed: usize,
    skipped: usize,
    output_dir: String,
    outputs: Vec<String>,
    errors: Vec<AppError>,
    items: Vec<TaskItem>,
    metrics: Option<Value>,
}

#[tauri::command]
pub fn get_tool_registry() -> registry::RegistrySnapshot { registry::snapshot() }

#[tauri::command]
pub async fn submit_task(
    app: AppHandle,
    store: State<'_, TaskStore>,
    req: TaskRequest,
) -> Result<Task, String> {
    let manifest = registry::find_tool(&req.tool_id).ok_or_else(|| "未注册的工具".to_string())?;
    if !manifest.enabled { return Err("该工具当前不可用".into()); }
    if manifest.task_runner.is_empty() { return Err("该工具尚未接入统一任务执行器".into()); }
    if req.inputs.is_empty() { return Err("请先选择输入文件".into()); }
    if req.output_dir.trim().is_empty() { return Err("请先选择输出目录".into()); }
    for input in &req.inputs {
        if !Path::new(input).exists() { return Err(format!("输入文件不存在：{}", Path::new(input).file_name().unwrap_or_default().to_string_lossy())); }
    }

    let id = req.task_id.clone().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| Uuid::new_v4().to_string());
    let names: Vec<String> = req.inputs.iter().map(|p| Path::new(p).file_name().unwrap_or_default().to_string_lossy().to_string()).collect();
    let task = Task {
        id: id.clone(), tool_id: req.tool_id.clone(), status: TaskStatus::Pending,
        created_at: Utc::now().to_rfc3339(), started_at: None, finished_at: None,
        total: req.inputs.len(), succeeded: 0, failed: 0, skipped: 0,
        output_dir: req.output_dir.clone(), error_summary: None,
    };
    store.insert_task(&task, &names)?;
    let cancel = Arc::new(AtomicBool::new(false));
    cancellations().lock().map_err(|e| e.to_string())?.insert(id.clone(), cancel.clone());

    let app_job = app.clone();
    let store_job = store.inner().clone();
    let task_job = task.clone();
    let req_job = req;
    let runner = manifest.task_runner;
    tauri::async_runtime::spawn(async move {
        let _ = run_task(app_job, store_job, task_job, req_job, runner, cancel).await;
    });
    Ok(task)
}

async fn run_task(app: AppHandle, store: TaskStore, task: Task, req: TaskRequest, runner: &'static str, cancel: Arc<AtomicBool>) -> Result<(), String> {
    store.set_running(&task.id)?;
    let task_id_for_listener = task.id.clone();
    let store_for_listener = store.clone();
    let listener = app.listen(EVENT_TASK_PROGRESS, move |event| {
        if let Ok(progress) = serde_json::from_str::<Progress>(event.payload()) {
            if progress.task_id == task_id_for_listener {
                let _ = store_for_listener.update_progress(&progress.task_id, progress.total, progress.succeeded, progress.failed);
            }
        }
    });

    let result = execute_runner(&app, &task.id, &req, runner, cancel.clone()).await;
    app.unlisten(listener);
    let now = Utc::now().to_rfc3339();
    let (status, outcome, top_error) = match result {
        Ok(outcome) => {
            let status = outcome_status(&outcome, cancel.load(Ordering::SeqCst));
            (status, Some(outcome), None)
        }
        Err(error) => (TaskStatus::Failed, None, Some(error)),
    };

    let (total, succeeded, failed, skipped, output_dir, items, outputs, errors, metrics) = if let Some(outcome) = outcome {
        (outcome.total, outcome.succeeded, outcome.failed, outcome.skipped, outcome.output_dir, outcome.items, outcome.outputs, outcome.errors, outcome.metrics)
    } else {
        let message = top_error.clone().unwrap_or_else(|| "任务失败".into());
        (task.total, 0, task.total, 0, task.output_dir.clone(), Vec::new(), Vec::new(), vec![AppError { code: ErrorCode::Unknown, message, file: None, detail: None }], None)
    };
    let summary = if errors.is_empty() { top_error } else { Some(errors.iter().take(3).map(|e| e.message.clone()).collect::<Vec<_>>().join("；")) };
    let finished = Task {
        id: task.id.clone(), tool_id: task.tool_id.clone(), status: status.clone(),
        created_at: task.created_at.clone(), started_at: Some(task.created_at.clone()), finished_at: Some(now),
        total, succeeded, failed, skipped, output_dir, error_summary: summary,
    };
    store.finish_task(&finished, &items)?;
    let mut payload = serde_json::to_value(TaskResult { task_id: task.id.clone(), status, outputs, failed: errors }).unwrap_or(Value::Null);
    if let Some(object) = payload.as_object_mut() {
        object.insert("managed".into(), json!(true));
        if let Some(metrics) = metrics { object.insert("metrics".into(), metrics); }
    }
    let _ = app.emit(EVENT_TASK_RESULT, payload);
    if let Ok(mut map) = cancellations().lock() { map.remove(&task.id); }
    Ok(())
}

async fn execute_runner(app: &AppHandle, task_id: &str, req: &TaskRequest, runner: &str, cancel: Arc<AtomicBool>) -> Result<RunOutcome, String> {
    match runner {
        "rename" => execute_rename(app.clone(), task_id.to_string(), req.clone(), cancel).await,
        "organize" => execute_organize(app.clone(), task_id.to_string(), req.clone()).await,
        "image_compress" => execute_compress(app.clone(), task_id.to_string(), req.clone()).await,
        _ => Err(format!("未找到任务执行器：{runner}")),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenameOptions { rule: String, value: String, find: Option<String>, replacement: Option<String>, start: Option<u32>, digits: Option<usize>, conflict: Option<String> }

async fn execute_rename(app: AppHandle, task_id: String, req: TaskRequest, cancel: Arc<AtomicBool>) -> Result<RunOutcome, String> {
    let options: RenameOptions = serde_json::from_value(req.options.clone()).map_err(|e| format!("重命名参数无效：{e}"))?;
    if options.rule == "replace" && options.find.as_deref().unwrap_or_default().is_empty() { return Err("查找内容不能为空".into()); }
    let output = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output).map_err(|e| format!("无法创建输出目录：{e}"))?;
    let app_job = app.clone();
    let id_job = task_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let total = req.inputs.len();
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut skipped = 0usize;
        let mut outputs = Vec::new();
        let mut errors = Vec::new();
        let mut items = Vec::new();
        let mut stopped = false;
        for (index, input) in req.inputs.iter().enumerate() {
            let source = PathBuf::from(input);
            let input_name = source.file_name().unwrap_or_default().to_string_lossy().to_string();
            if cancel.load(Ordering::SeqCst) || stopped {
                skipped += 1;
                items.push(TaskItem { task_id: id_job.clone(), input_name, output_name: None, status: TaskItemStatus::Cancelled, code: Some(ErrorCode::Cancelled), message: Some("任务已取消".into()) });
                continue;
            }
            let output_name = rename_name(&source, &options, index);
            let result = if !valid_leaf_name(&output_name) {
                Err((ErrorCode::InvalidName, "生成的文件名包含不允许的路径或字符".to_string()))
            } else {
                let dest = output.join(&output_name);
                if dest.exists() {
                    match options.conflict.as_deref().unwrap_or("fail") {
                        "skip" => { skipped += 1; items.push(TaskItem { task_id: id_job.clone(), input_name: input_name.clone(), output_name: Some(output_name.clone()), status: TaskItemStatus::Skipped, code: Some(ErrorCode::TargetExists), message: Some("目标文件已存在，已跳过".into()) }); emit_progress(&app_job, &id_job, index + 1, total, &input_name, succeeded, failed); continue; },
                        "stop" => { stopped = true; skipped += 1; items.push(TaskItem { task_id: id_job.clone(), input_name: input_name.clone(), output_name: Some(output_name.clone()), status: TaskItemStatus::Skipped, code: Some(ErrorCode::TargetExists), message: Some("目标文件已存在，已停止后续处理".into()) }); emit_progress(&app_job, &id_job, index + 1, total, &input_name, succeeded, failed); continue; },
                        _ => Err((ErrorCode::TargetExists, "目标文件已存在".to_string())),
                    }
                } else {
                    let temp = output.join(format!(".tidydesk-{id_job}-{index}.tmp"));
                    fs::copy(&source, &temp).and_then(|_| fs::rename(&temp, &dest)).map(|_| dest)
                        .map_err(|e| { let _ = fs::remove_file(&temp); (ErrorCode::OutputUnwritable, format!("写入输出文件失败：{e}")) })
                }
            };
            match result {
                Ok(dest) => { succeeded += 1; outputs.push(dest.to_string_lossy().to_string()); items.push(TaskItem { task_id: id_job.clone(), input_name: input_name.clone(), output_name: Some(output_name), status: TaskItemStatus::Succeeded, code: None, message: None }); }
                Err((code, message)) => { failed += 1; errors.push(AppError { code, message: message.clone(), file: Some(input_name.clone()), detail: None }); items.push(TaskItem { task_id: id_job.clone(), input_name: input_name.clone(), output_name: Some(output_name), status: TaskItemStatus::Failed, code: Some(code), message: Some(message) }); }
            }
            emit_progress(&app_job, &id_job, index + 1, total, &input_name, succeeded, failed);
        }
        Ok(RunOutcome { total, succeeded, failed, skipped, output_dir: output.to_string_lossy().to_string(), outputs, errors, items, metrics: None })
    }).await.map_err(|e| e.to_string())?
}

async fn execute_organize(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let settings: organize::OrganizeSettings = req.options.get("settings").cloned().map(serde_json::from_value)
        .transpose().map_err(|e| format!("文件整理参数无效：{e}"))?
        .ok_or_else(|| "缺少文件整理规则".to_string())?;
    let files = req.inputs.iter().filter_map(|path| {
        let p = PathBuf::from(path);
        let meta = fs::metadata(&p).ok()?;
        let modified = meta.modified().unwrap_or(UNIX_EPOCH).duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        Some(organize::ScannedFile { path: path.clone(), name: p.file_name().unwrap_or_default().to_string_lossy().to_string(), size: meta.len(), modified, is_dir: meta.is_dir() })
    }).collect::<Vec<_>>();
    if files.len() != req.inputs.len() { return Err("部分输入文件无法读取，请重新扫描后再试".into()); }
    let result = organize::run_organize(app, organize::RunRequest { files, settings, output_dir: req.output_dir.clone(), task_id: Some(task_id.clone()) }).await?;
    let items = result.errors.iter().map(|e| TaskItem { task_id: task_id.clone(), input_name: e.file.clone(), output_name: None, status: TaskItemStatus::Failed, code: parse_error_code(&e.code), message: Some(e.message.clone()) }).collect();
    let errors = result.errors.iter().map(|e| AppError { code: parse_error_code(&e.code).unwrap_or(ErrorCode::Unknown), message: e.message.clone(), file: Some(e.file.clone()), detail: Some(e.code.clone()) }).collect();
    Ok(RunOutcome { total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped, output_dir: result.output_dir, outputs: if result.report_path.is_empty() { Vec::new() } else { vec![result.report_path] }, errors, items, metrics: None })
}

async fn execute_compress(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let mut object = req.options.as_object().cloned().ok_or_else(|| "图片压缩参数必须是对象".to_string())?;
    object.insert("files".into(), json!(req.inputs));
    object.insert("outputDir".into(), json!(req.output_dir));
    object.insert("taskId".into(), json!(task_id));
    let typed: image_compress::CompressRequest = serde_json::from_value(Value::Object(object)).map_err(|e| format!("图片压缩参数无效：{e}"))?;
    let result = image_compress::compress_images(app, typed).await?;
    let items = result.errors.iter().map(|e| TaskItem { task_id: result.task_id.clone(), input_name: e.file.clone(), output_name: None, status: TaskItemStatus::Failed, code: parse_error_code(&e.code), message: Some(e.message.clone()) }).collect();
    let errors = result.errors.iter().map(|e| AppError { code: parse_error_code(&e.code).unwrap_or(ErrorCode::Unknown), message: e.message.clone(), file: Some(e.file.clone()), detail: Some(e.code.clone()) }).collect();
    Ok(RunOutcome { total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped, output_dir: result.output_dir, outputs: result.outputs, errors, items, metrics: Some(json!({"savedBytes": result.saved_bytes})) })
}

fn rename_name(source: &Path, options: &RenameOptions, index: usize) -> String {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let extension = source.extension().map(|e| e.to_string_lossy().to_string());
    let base = match options.rule.as_str() {
        "prefix" => format!("{}{}", options.value, stem),
        "suffix" => format!("{}{}", stem, options.value),
        "replace" => stem.replace(options.find.as_deref().unwrap_or_default(), options.replacement.as_deref().unwrap_or_default()),
        "sequence" => format!("{}{:0width$}", options.value, options.start.unwrap_or(1) + index as u32, width = options.digits.unwrap_or(2).clamp(1, 12)),
        _ => stem.to_string(),
    };
    match extension { Some(ext) => format!("{base}.{ext}"), None => base }
}

fn valid_leaf_name(name: &str) -> bool {
    !name.trim().is_empty() && name != "." && name != ".." && !name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '\0'))
}

fn emit_progress(app: &AppHandle, task_id: &str, completed: usize, total: usize, current: &str, succeeded: usize, failed: usize) {
    let _ = app.emit(EVENT_TASK_PROGRESS, Progress { task_id: task_id.into(), completed, total, current: current.into(), status: TaskStatus::Running, succeeded, failed });
}

fn outcome_status(outcome: &RunOutcome, cancelled: bool) -> TaskStatus {
    if cancelled && outcome.succeeded == 0 { TaskStatus::Cancelled }
    else if outcome.failed == 0 && outcome.skipped == 0 { TaskStatus::Succeeded }
    else if outcome.succeeded > 0 { TaskStatus::Partial }
    else { TaskStatus::Failed }
}

fn parse_error_code(code: &str) -> Option<ErrorCode> {
    match code {
        "SOURCE_NOT_FOUND" => Some(ErrorCode::SourceNotFound), "TARGET_EXISTS" => Some(ErrorCode::TargetExists),
        "INVALID_NAME" => Some(ErrorCode::InvalidName), "OUTPUT_UNWRITABLE" | "WRITE_FAILED" => Some(ErrorCode::OutputUnwritable),
        "PERMISSION_DENIED" => Some(ErrorCode::PermissionDenied), "DISK_FULL" => Some(ErrorCode::DiskFull),
        "UNSUPPORTED_FORMAT" => Some(ErrorCode::UnsupportedFormat), "CANCELLED" => Some(ErrorCode::Cancelled), _ => None,
    }
}

#[tauri::command]
pub fn cancel_managed_task(store: State<'_, TaskStore>, task_id: String) -> Result<(), String> {
    let mut found = false;
    if let Some(flag) = cancellations().lock().map_err(|e| e.to_string())?.get(&task_id) { flag.store(true, Ordering::SeqCst); found = true; }
    // Existing native adapters share this cancellation map while they are being migrated.
    if image_compress::cancel_task(task_id.clone()).is_ok() { found = true; }
    if found {
        if let Some(mut task) = store.get_task(&task_id)?.map(|d| d.task) { task.status = TaskStatus::Running; let _ = store.update_progress(&task_id, task.total, task.succeeded, task.failed); }
        Ok(())
    } else { Err("没有找到正在运行的任务".into()) }
}

#[tauri::command]
pub fn list_tasks(store: State<'_, TaskStore>, limit: Option<usize>) -> Result<Vec<Task>, String> {
    store.list_tasks(limit.unwrap_or(100))
}

#[tauri::command]
pub fn get_task(store: State<'_, TaskStore>, task_id: String) -> Result<Option<TaskDetail>, String> {
    store.get_task(&task_id)
}

#[tauri::command]
pub fn clear_tasks(store: State<'_, TaskStore>) -> Result<(), String> { store.clear_tasks() }

