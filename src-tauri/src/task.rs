//! Unified task API: validate a registered tool, persist the task, then dispatch
//! through the runner key declared by that tool's manifest.

use crate::{
    contract::{AppError, ErrorCode, Progress, Task, TaskItem, TaskItemStatus, TaskRequest, TaskResult, TaskStatus, EVENT_TASK_PROGRESS, EVENT_TASK_RESULT},
    duplicates,
    excel_merge,
    image_compress,
    image_convert,
    organize,
    pdf_merge,
    portrait_bg,
    registry,
    storage::{TaskDetail, TaskStore},
    text_compare,
    text_dedupe,
    text_json,
    watermark,
    watermark_remove,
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

/// 分派表里已实现的所有 runner key。注册中心新增 key 时必须同步实现，否则测试会失败。
pub(crate) const SUPPORTED_RUNNERS: &[&str] = &[
    "rename", "organize", "image_compress", "duplicates",
    "image_convert", "image_watermark", "image_watermark_remove", "portrait_bg", "pdf_merge",
    "excel_merge", "text_dedupe", "text_json", "text_compare",
];

async fn execute_runner(app: &AppHandle, task_id: &str, req: &TaskRequest, runner: &str, cancel: Arc<AtomicBool>) -> Result<RunOutcome, String> {
    match runner {
        "rename" => execute_rename(app.clone(), task_id.to_string(), req.clone(), cancel).await,
        "organize" => execute_organize(app.clone(), task_id.to_string(), req.clone()).await,
        "image_compress" => execute_compress(app.clone(), task_id.to_string(), req.clone()).await,
        "duplicates" => execute_duplicates(app.clone(), task_id.to_string(), req.clone()).await,
        "image_convert" => execute_convert(app.clone(), task_id.to_string(), req.clone()).await,
        "image_watermark" => execute_watermark(app.clone(), task_id.to_string(), req.clone()).await,
        "image_watermark_remove" => execute_remove(app.clone(), task_id.to_string(), req.clone(), cancel).await,
        "portrait_bg" => execute_portrait(app.clone(), task_id.to_string(), req.clone()).await,
        "pdf_merge" => execute_pdf_merge(app.clone(), task_id.to_string(), req.clone()).await,
        "excel_merge" => execute_excel_merge(app.clone(), task_id.to_string(), req.clone()).await,
        "text_dedupe" => execute_text_dedupe(app.clone(), task_id.to_string(), req.clone()).await,
        "text_json" => execute_text_json(app.clone(), task_id.to_string(), req.clone()).await,
        "text_compare" => execute_text_compare(app.clone(), task_id.to_string(), req.clone()).await,
        _ => Err(format!("未找到任务执行器：{runner}（已实现：{}）", SUPPORTED_RUNNERS.join("、"))),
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

/* ==================== 已迁移工具的统一适配层 ====================
 * 每个 adapter 只做三件事：把 TaskRequest 翻译成该工具的原生请求、
 * 调用已有实现、把结果映射回 RunOutcome。工具本身不感知任务中心。
 */

/// 逐文件结果：成功与失败都落一条，任务详情才完整。
fn items_from(inputs: &[String], task_id: &str, failures: &[(String, Option<ErrorCode>, String)]) -> Vec<TaskItem> {
    inputs.iter().map(|input| {
        let name = Path::new(input).file_name().unwrap_or_default().to_string_lossy().to_string();
        let hit = failures.iter().find(|(file, _, _)| {
            file == input || Path::new(file).file_name().map(|n| n.to_string_lossy().to_string()) == Some(name.clone())
        });
        match hit {
            Some((_, code, message)) => TaskItem { task_id: task_id.into(), input_name: name, output_name: None, status: TaskItemStatus::Failed, code: *code, message: Some(message.clone()) },
            None => TaskItem { task_id: task_id.into(), input_name: name, output_name: None, status: TaskItemStatus::Succeeded, code: None, message: None },
        }
    }).collect()
}

/// 重复文件：执行的是「把重复项移入隔离文件夹」这一步，只读扫描不进任务中心。
async fn execute_duplicates(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let quarantine_dir = req.options.get("quarantineDir").and_then(|v| v.as_str()).map(str::to_string)
        .unwrap_or_else(|| req.output_dir.clone());
    emit_progress(&app, &task_id, 0, req.inputs.len(), "", 0, 0);
    let result = duplicates::quarantine_files(duplicates::QuarantineRequest {
        files: req.inputs.clone(), quarantine_dir: quarantine_dir.clone(), task_id: Some(task_id.clone()),
    }).await?;
    let mut errors = Vec::new();
    let mut failures = Vec::new();
    for item in &result.errors {
        let code = parse_error_code(&item.code);
        errors.push(AppError { code: code.unwrap_or(ErrorCode::Unknown), message: item.message.clone(), file: Some(item.file.clone()), detail: Some(item.code.clone()) });
        failures.push((item.file.clone(), code, item.message.clone()));
    }
    let items = items_from(&req.inputs, &task_id, &failures);
    emit_progress(&app, &task_id, req.inputs.len(), req.inputs.len(), "", result.moved, result.failed);
    Ok(RunOutcome {
        total: req.inputs.len(), succeeded: result.moved, failed: result.failed, skipped: 0,
        output_dir: quarantine_dir, outputs: vec![result.manifest_path.clone()], errors, items,
        metrics: Some(json!({ "moved": result.moved, "manifestPath": result.manifest_path })),
    })
}

/// 图片格式转换
async fn execute_convert(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let mut object = req.options.as_object().cloned().ok_or_else(|| "图片转换参数必须是对象".to_string())?;
    object.insert("files".into(), json!(req.inputs.clone()));
    object.insert("outputDir".into(), json!(req.output_dir));
    object.insert("taskId".into(), json!(task_id));
    let typed: image_convert::ConvertRequest = serde_json::from_value(Value::Object(object)).map_err(|e| format!("图片转换参数无效：{e}"))?;
    let result = image_convert::convert_images(app, typed).await?;
    let mut errors = Vec::new();
    let mut failures = Vec::new();
    for item in &result.errors {
        let code = parse_error_code(&item.code);
        errors.push(AppError { code: code.unwrap_or(ErrorCode::Unknown), message: item.message.clone(), file: Some(item.file.clone()), detail: Some(item.code.clone()) });
        failures.push((item.file.clone(), code, item.message.clone()));
    }
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped,
        output_dir: result.output_dir, outputs: result.outputs, errors, items, metrics: None,
    })
}

/// 批量加水印：每张图可单独旋转，旋转角度随 options.rotations 传入。
async fn execute_watermark(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let mut object = req.options.as_object().cloned().ok_or_else(|| "水印参数必须是对象".to_string())?;
    let rotations: HashMap<String, i32> = object.remove("rotations")
        .and_then(|value| value.as_array().cloned())
        .map(|list| list.iter().filter_map(|item| {
            Some((item.get("path")?.as_str()?.to_string(), item.get("rotation")?.as_i64()? as i32))
        }).collect())
        .unwrap_or_default();
    let files = req.inputs.iter().map(|path| json!({ "path": path, "rotation": rotations.get(path).copied().unwrap_or(0) })).collect::<Vec<_>>();
    object.insert("files".into(), Value::Array(files));
    object.insert("outputDir".into(), json!(req.output_dir));
    object.insert("taskId".into(), json!(task_id));
    let typed: watermark::WatermarkRequest = serde_json::from_value(Value::Object(object)).map_err(|e| format!("水印参数无效：{e}"))?;
    let result = watermark::watermark_images(app, typed).await?;
    let mut errors = Vec::new();
    let mut failures = Vec::new();
    for item in &result.errors {
        let code = parse_error_code(&item.code);
        errors.push(AppError { code: code.unwrap_or(ErrorCode::Unknown), message: item.message.clone(), file: Some(item.file.clone()), detail: Some(item.code.clone()) });
        failures.push((item.file.clone(), code, item.message.clone()));
    }
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped,
        output_dir: result.output_dir, outputs: result.outputs, errors, items, metrics: None,
    })
}

/// 图片去水印：选区为归一化坐标，按同样比例应用到每张输入图片。
async fn execute_remove(app: AppHandle, task_id: String, req: TaskRequest, cancel: Arc<AtomicBool>) -> Result<RunOutcome, String> {
    let mut object = req.options.as_object().cloned().ok_or_else(|| "去水印参数必须是对象".to_string())?;
    object.insert("files".into(), json!(req.inputs.clone()));
    object.insert("outputDir".into(), json!(req.output_dir));
    object.insert("taskId".into(), json!(task_id));
    let typed: watermark_remove::RemoveRequest = serde_json::from_value(Value::Object(object)).map_err(|e| format!("去水印参数无效：{e}"))?;
    let result = watermark_remove::run_remove(app, task_id.clone(), typed, cancel).await?;
    let mut errors = Vec::new();
    let mut failures = Vec::new();
    for item in &result.errors {
        let code = parse_error_code(&item.code);
        errors.push(AppError { code: code.unwrap_or(ErrorCode::Unknown), message: item.message.clone(), file: Some(item.file.clone()), detail: Some(item.code.clone()) });
        failures.push((item.file.clone(), code, item.message.clone()));
    }
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped,
        output_dir: result.output_dir, outputs: result.outputs, errors, items, metrics: None,
    })
}

/// 证件照换背景（依赖 ONNX 模型，模型路径由工具自己解析）
async fn execute_portrait(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let mut object = req.options.as_object().cloned().ok_or_else(|| "证件照参数必须是对象".to_string())?;
    object.insert("files".into(), json!(req.inputs.clone()));
    object.insert("outputDir".into(), json!(req.output_dir));
    object.insert("taskId".into(), json!(task_id));
    let typed: portrait_bg::PortraitRequest = serde_json::from_value(Value::Object(object)).map_err(|e| format!("证件照参数无效：{e}"))?;
    let result = portrait_bg::change_portrait_bg(app, typed).await?;
    let mut errors = Vec::new();
    let mut failures = Vec::new();
    for item in &result.errors {
        let code = parse_error_code(&item.code);
        errors.push(AppError { code: code.unwrap_or(ErrorCode::Unknown), message: item.message.clone(), file: Some(item.file.clone()), detail: Some(item.code.clone()) });
        failures.push((item.file.clone(), code, item.message.clone()));
    }
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: result.total, succeeded: result.succeeded, failed: result.failed, skipped: result.skipped,
        output_dir: result.output_dir, outputs: result.outputs, errors, items, metrics: None,
    })
}

/// PDF 合并：一次调用产出一个文件，进度按输入文件数收敛。
async fn execute_pdf_merge(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let output_name = req.options.get("outputName").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let keep_bookmarks = req.options.get("keepBookmarks").and_then(|v| v.as_bool()).unwrap_or(true);
    emit_progress(&app, &task_id, 0, req.inputs.len(), "", 0, 0);
    let result = pdf_merge::merge_pdfs(pdf_merge::MergePdfRequest {
        files: req.inputs.clone(), output_name, output_dir: req.output_dir.clone(), keep_bookmarks,
    }).await?;
    let items = req.inputs.iter().map(|input| TaskItem {
        task_id: task_id.clone(),
        input_name: Path::new(input).file_name().unwrap_or_default().to_string_lossy().to_string(),
        output_name: None, status: TaskItemStatus::Succeeded, code: None, message: None,
    }).collect();
    emit_progress(&app, &task_id, result.files_count, result.files_count, "", result.files_count, 0);
    Ok(RunOutcome {
        total: result.files_count, succeeded: result.files_count, failed: 0, skipped: 0,
        output_dir: result.output_dir, outputs: vec![result.output_path.clone()], errors: Vec::new(), items,
        metrics: Some(json!({ "outputPath": result.output_path, "totalPages": result.total_pages, "bytes": result.bytes })),
    })
}

/// Excel 合并：一次调用产出一个文件，进度按输入文件数收敛。
async fn execute_excel_merge(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let get_str = |key: &str| req.options.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let output_name = get_str("outputName");
    let mode = get_str("mode");
    let sheet = get_str("sheet");
    let has_header = req.options.get("hasHeader").and_then(|v| v.as_bool()).unwrap_or(true);
    emit_progress(&app, &task_id, 0, req.inputs.len(), "", 0, 0);
    let result = excel_merge::merge_excel(excel_merge::MergeExcelRequest {
        files: req.inputs.clone(), output_name, output_dir: req.output_dir.clone(),
        mode, sheet, has_header,
    }).await?;
    let items = items_from(&req.inputs, &task_id, &[]);
    emit_progress(&app, &task_id, result.files_count, result.files_count, "", result.files_count, 0);
    Ok(RunOutcome {
        total: result.files_count, succeeded: result.files_count, failed: 0, skipped: 0,
        output_dir: result.output_dir, outputs: vec![result.output_path.clone()], errors: Vec::new(), items,
        metrics: Some(json!({
            "outputPath": result.output_path,
            "totalRows": result.total_rows,
            "totalCols": result.total_cols,
            "bytes": result.bytes,
            "mode": result.mode,
        })),
    })
}

/// 文本去重：选中的文件逐个去重并写出新文件，源文件只读不改。
/// 输入只允许文件路径；粘贴文本只走只读预览命令，不进任务中心。
async fn execute_text_dedupe(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let opts = text_dedupe::options_from(&req.options)?;
    let output = PathBuf::from(&req.output_dir);
    emit_progress(&app, &task_id, 0, req.inputs.len(), "", 0, 0);

    let task_id_job = task_id.clone();
    let app_job = app.clone();
    let inputs = req.inputs.clone();
    let run = tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut outputs = Vec::new();
        let mut errors = Vec::new();
        let mut failures = Vec::new();
        let mut original_lines = 0usize;
        let mut result_lines = 0usize;

        for (index, input) in inputs.iter().enumerate() {
            let source = PathBuf::from(input);
            let name = Path::new(input).file_name().unwrap_or_default().to_string_lossy().to_string();
            let outcome = fs::read(&source)
                .map_err(|e| (ErrorCode::SourceNotFound, format!("读取文件失败：{e}")))
                .and_then(|data| {
                    let out_name = text_dedupe::output_name_for_input(&source);
                    text_dedupe::dedupe_to_file(&data, &opts, &output, &out_name)
                        .map_err(|e| (ErrorCode::OutputUnwritable, e))
                });
            match outcome {
                Ok((stats, path)) => {
                    succeeded += 1;
                    original_lines += stats.original_lines;
                    result_lines += stats.result_lines;
                    outputs.push(path.to_string_lossy().to_string());
                }
                Err((code, message)) => {
                    failed += 1;
                    errors.push(AppError { code, message: message.clone(), file: Some(name.clone()), detail: None });
                    failures.push((input.clone(), Some(code), message));
                }
            }
            emit_progress(&app_job, &task_id_job, index + 1, inputs.len(), &name, succeeded, failed);
        }
        (succeeded, failed, outputs, errors, failures, original_lines, result_lines)
    }).await.map_err(|e| e.to_string())?;

    let (succeeded, failed, outputs, errors, failures, original_lines, result_lines) = run;
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: req.inputs.len(), succeeded, failed, skipped: 0,
        output_dir: req.output_dir.clone(), outputs, errors, items,
        metrics: Some(json!({
            "originalLines": original_lines,
            "resultLines": result_lines,
            "removedLines": original_lines.saturating_sub(result_lines),
        })),
    })
}

async fn execute_text_json(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    let opts = text_json::options_from(&req.options)?;
    let output = PathBuf::from(&req.output_dir);
    emit_progress(&app, &task_id, 0, req.inputs.len(), "", 0, 0);

    let task_id_job = task_id.clone();
    let app_job = app.clone();
    let inputs = req.inputs.clone();
    let run = tauri::async_runtime::spawn_blocking(move || {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut outputs = Vec::new();
        let mut errors = Vec::new();
        let mut failures = Vec::new();
        let mut input_bytes = 0usize;
        let mut output_bytes = 0usize;
        let mut keys = 0usize;

        for (index, input) in inputs.iter().enumerate() {
            let source = PathBuf::from(input);
            let name = Path::new(input).file_name().unwrap_or_default().to_string_lossy().to_string();
            let out_name = text_json::output_name_for(&source, &opts.mode);
            let outcome = fs::read(&source)
                .map_err(|e| (ErrorCode::SourceNotFound, format!("读取文件失败：{e}")))
                .and_then(|data| {
                    text_json::convert_to_file(&data, &opts, &output, &out_name).map_err(|e| match e {
                        text_json::ConvertError::Invalid(info) => (
                            ErrorCode::InvalidInput,
                            format!("第 {} 行第 {} 列：{}", info.line, info.column, info.message),
                        ),
                        text_json::ConvertError::Io(message) => (ErrorCode::OutputUnwritable, message),
                    })
                });
            match outcome {
                Ok((stats, path)) => {
                    succeeded += 1;
                    input_bytes += stats.input_bytes;
                    output_bytes += stats.output_bytes;
                    keys += stats.keys;
                    outputs.push(path.to_string_lossy().to_string());
                }
                Err((code, message)) => {
                    failed += 1;
                    errors.push(AppError { code, message: message.clone(), file: Some(name.clone()), detail: None });
                    failures.push((input.clone(), Some(code), message));
                }
            }
            emit_progress(&app_job, &task_id_job, index + 1, inputs.len(), &name, succeeded, failed);
        }
        (succeeded, failed, outputs, errors, failures, input_bytes, output_bytes, keys)
    }).await.map_err(|e| e.to_string())?;

    let (succeeded, failed, outputs, errors, failures, input_bytes, output_bytes, keys) = run;
    let items = items_from(&req.inputs, &task_id, &failures);
    Ok(RunOutcome {
        total: req.inputs.len(), succeeded, failed, skipped: 0,
        output_dir: req.output_dir.clone(), outputs, errors, items,
        metrics: Some(json!({
            "inputBytes": input_bytes,
            "outputBytes": output_bytes,
            "keys": keys,
        })),
    })
}

/// 文本比较的报告生成：一次任务 = 两个输入（左/右）→ 一份对照报告。
async fn execute_text_compare(app: AppHandle, task_id: String, req: TaskRequest) -> Result<RunOutcome, String> {
    if req.inputs.len() != 2 {
        return Err("文本比较需要正好两个文件（左侧、右侧各一个）".into());
    }
    let opts = text_compare::options_from(&req.options)?;
    let output = PathBuf::from(&req.output_dir);
    fs::create_dir_all(&output).map_err(|e| format!("无法创建输出目录：{e}"))?;

    let left_path = PathBuf::from(&req.inputs[0]);
    let right_path = PathBuf::from(&req.inputs[1]);
    let name_of = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let stem_of = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let (left_name, right_name) = (name_of(&left_path), name_of(&right_path));
    let dest = text_compare::report_dest(&output, &stem_of(&left_path), &stem_of(&right_path));

    emit_progress(&app, &task_id, 0, 2, "", 0, 0);
    let app_job = app.clone();
    let task_id_job = task_id.clone();
    let read = move |path: &Path| -> Result<String, String> {
        let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败：{e}", path.display()))?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    };
    let left_text = read(&left_path)?;
    let right_text = read(&right_path)?;
    let headers = (left_name.clone(), right_name.clone());

    let run = tauri::async_runtime::spawn_blocking(move || {
        text_compare::write_report(&left_text, &right_text, &headers.0, &headers.1, &opts, &dest)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("生成对比报告失败：{e}"))?;

    emit_progress(&app_job, &task_id_job, 2, 2, &right_name, 1, 0);
    let (report, stats) = run;
    Ok(RunOutcome {
        total: 2,
        succeeded: 2,
        failed: 0,
        skipped: 0,
        output_dir: req.output_dir.clone(),
        outputs: vec![report.to_string_lossy().to_string()],
        errors: Vec::new(),
        items: items_from(&req.inputs, &task_id, &[]),
        metrics: Some(json!({
            "hunks": stats.hunks,
            "added": stats.added,
            "removed": stats.removed,
            "modified": stats.modified,
            "equal": stats.equal,
        })),
    })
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


#[cfg(test)]
mod tests {
    use super::*;

    /// 注册中心声明的 runner key 必须都在分派表里实现，否则任务会以「未找到任务执行器」失败。
    #[test]
    fn registry_runners_are_all_implemented() {
        for tool in registry::tools() {
            if !tool.task_runner.is_empty() {
                assert!(
                    SUPPORTED_RUNNERS.contains(&tool.task_runner),
                    "工具 {} 的 runner「{}」没有实现",
                    tool.id,
                    tool.task_runner
                );
            }
        }
    }

    /// 逐文件结果必须覆盖全部输入，成功项也要有记录，否则任务详情会缺行。
    #[test]
    fn items_cover_every_input() {
        let inputs = vec!["/tmp/a.txt".to_string(), "/tmp/b.txt".to_string()];
        let failures = vec![("/tmp/b.txt".to_string(), Some(ErrorCode::PermissionDenied), "拒绝访问".to_string())];
        let items = items_from(&inputs, "t-1", &failures);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].status, TaskItemStatus::Succeeded);
        assert_eq!(items[1].status, TaskItemStatus::Failed);
        assert_eq!(items[1].code, Some(ErrorCode::PermissionDenied));
    }
}
