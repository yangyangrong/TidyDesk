//! API Studio 的 Tauri 命令层。
//! 前端通过 invoke 调用这些命令；所有命令的参数与返回值都是 camelCase payload。

use super::executor::{execute, CancelRegistry, ExecuteInput};
use super::models::*;
use super::store::ApiStore;
use super::variable::build_variable_set;
use reqwest::Client;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};

/// 执行请求时注入的运行时：取消句柄表 + 请求序号。
#[derive(Clone)]
pub struct ApiRuntime {
    pub cancellations: CancelRegistry,
    seq: Arc<AtomicUsize>,
}
impl ApiRuntime {
    pub fn new() -> Self {
        ApiRuntime { cancellations: CancelRegistry::default(), seq: Arc::new(AtomicUsize::new(0)) }
    }
    fn next_id(&self) -> String {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        format!("exec-{}-{}", now_ms(), n)
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/* ============================ 集合 ============================ */

#[tauri::command]
pub fn api_list_collections(store: State<'_, ApiStore>) -> Result<Vec<Collection>, String> {
    store.list_collections()
}

#[tauri::command]
pub fn api_create_collection(store: State<'_, ApiStore>, name: String, description: Option<String>, parent_id: Option<String>) -> Result<Collection, String> {
    let c = Collection::new(name, description.unwrap_or_default(), parent_id);
    store.insert_collection(&c)?;
    Ok(c)
}

#[tauri::command]
pub fn api_update_collection(store: State<'_, ApiStore>, collection: Collection) -> Result<(), String> {
    store.update_collection(&collection)
}

#[tauri::command]
pub fn api_delete_collection(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.delete_collection(&id)
}

/* ============================ 文件夹 ============================ */

#[tauri::command]
pub fn api_list_folders(store: State<'_, ApiStore>) -> Result<Vec<Folder>, String> {
    store.list_folders()
}

#[tauri::command]
pub fn api_create_folder(store: State<'_, ApiStore>, collection_id: String, parent_id: Option<String>, name: String) -> Result<Folder, String> {
    let f = Folder::new(collection_id, parent_id, name);
    store.insert_folder(&f)?;
    Ok(f)
}

#[tauri::command]
pub fn api_update_folder(store: State<'_, ApiStore>, folder: Folder) -> Result<(), String> {
    store.update_folder(&folder)
}

#[tauri::command]
pub fn api_delete_folder(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.delete_folder(&id)
}

/* ============================ 请求 ============================ */

#[tauri::command]
pub fn api_list_requests(store: State<'_, ApiStore>) -> Result<Vec<SavedRequest>, String> {
    store.list_requests()
}

#[tauri::command]
pub fn api_get_request(store: State<'_, ApiStore>, id: String) -> Result<Option<SavedRequest>, String> {
    store.get_request(&id)
}

#[tauri::command]
pub fn api_create_request(
    store: State<'_, ApiStore>,
    collection_id: String,
    folder_id: Option<String>,
    name: String,
    method: Option<String>,
    url: Option<String>,
    config: Option<RequestConfig>,
) -> Result<SavedRequest, String> {
    let req = SavedRequest::new(
        collection_id, folder_id, name,
        method.unwrap_or_else(|| "GET".into()),
        url.unwrap_or_default(),
        config.unwrap_or_default(),
    );
    store.insert_request(&req)?;
    Ok(req)
}

#[tauri::command]
pub fn api_update_request(store: State<'_, ApiStore>, request: SavedRequest) -> Result<(), String> {
    store.update_request(&request)
}

#[tauri::command]
pub fn api_delete_request(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.delete_request(&id)
}

/* ============================ 环境 ============================ */

#[tauri::command]
pub fn api_list_environments(store: State<'_, ApiStore>) -> Result<Vec<Environment>, String> {
    store.list_environments()
}

#[tauri::command]
pub fn api_create_environment(store: State<'_, ApiStore>, name: String, description: Option<String>) -> Result<Environment, String> {
    let env = Environment::new(name, description.unwrap_or_default());
    store.insert_environment(&env)?;
    Ok(env)
}

#[tauri::command]
pub fn api_update_environment(store: State<'_, ApiStore>, environment: Environment) -> Result<(), String> {
    store.update_environment(&environment)
}

#[tauri::command]
pub fn api_activate_environment(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.activate_environment(&id)
}

#[tauri::command]
pub fn api_delete_environment(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.delete_environment(&id)
}

/* ============================ 变量 ============================ */

#[tauri::command]
pub fn api_list_variables(store: State<'_, ApiStore>) -> Result<Vec<Variable>, String> {
    store.list_variables()
}

#[tauri::command]
pub fn api_list_variables_for_scope(store: State<'_, ApiStore>, scope_type: String, scope_id: String) -> Result<Vec<Variable>, String> {
    store.list_variables_for_scope(&scope_type, &scope_id)
}

#[tauri::command]
pub fn api_create_variable(
    store: State<'_, ApiStore>,
    scope_type: String,
    scope_id: String,
    key: String,
    value: String,
    is_secret: Option<bool>,
) -> Result<Variable, String> {
    let scope = VarScope::parse(&scope_type);
    let v = Variable::new(&scope, &scope_id, key, value, is_secret.unwrap_or(false));
    store.insert_variable(&v)?;
    Ok(v)
}

#[tauri::command]
pub fn api_update_variable(store: State<'_, ApiStore>, variable: Variable) -> Result<(), String> {
    store.update_variable(&variable)
}

#[tauri::command]
pub fn api_delete_variable(store: State<'_, ApiStore>, id: String) -> Result<(), String> {
    store.delete_variable(&id)
}

/* ============================ 变量预览（不发送） ============================ */

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvePreview {
    pub resolved_url: String,
    pub config: RequestConfig,
    pub missing_variables: Vec<String>,
    pub available_keys: Vec<String>,
}

/// 在发送前预览变量替换结果，供 UI 展示「实际发出的请求」与未定义变量提示。
#[tauri::command]
pub fn api_resolve_request(
    store: State<'_, ApiStore>,
    url: String,
    config: RequestConfig,
    collection_id: Option<String>,
) -> Result<ResolvePreview, String> {
    let all = store.list_variables()?;
    let active_env = store.list_environments()?.into_iter().find(|e| e.is_active).map(|e| e.id);
    let set = build_variable_set(&all, collection_id.as_deref(), active_env.as_deref(), &[]);
    let (resolved_config, resolved_url, missing) = set.apply_to_config(&config, &url);
    Ok(ResolvePreview {
        resolved_url,
        config: resolved_config,
        missing_variables: missing,
        available_keys: set.keys(),
    })
}

/* ============================ 执行 / 取消 ============================ */

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutePayload {
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub config: RequestConfig,
    pub collection_id: Option<String>,
}

/// 发起请求时立即返回的句柄，前端据此取消并匹配响应事件。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteAck {
    pub request_id: String,
}

/// Tauri 事件名：请求完成后携带 ExecutionResult 推送给前端。
pub const EVENT_REQUEST_RESULT: &str = "api:request-result";

/// 发起请求（非阻塞）：先做变量替换，未定义变量直接报错；通过后立即返回 requestId，
/// 真正的网络请求在后台任务里执行，完成后通过 `api:request-result` 事件推送结果。
/// 这样前端能拿到 requestId 去调用取消命令——满足 V1.0「可取消」验收点。
#[tauri::command]
pub fn api_execute_request(
    app: tauri::AppHandle,
    store: State<'_, ApiStore>,
    runtime: State<'_, ApiRuntime>,
    payload: ExecutePayload,
) -> Result<ExecuteAck, String> {
    let all = store.list_variables()?;
    let active_env = store.list_environments()?.into_iter().find(|e| e.is_active).map(|e| e.id);
    let set = build_variable_set(&all, payload.collection_id.as_deref(), active_env.as_deref(), &[]);
    let (resolved_config, resolved_url, missing) = set.apply_to_config(&payload.config, &payload.url);
    if !missing.is_empty() {
        return Err(format!("以下变量未定义，已停止发送：{}。请在环境或全局变量中配置。", missing.join("、")));
    }

    let request_id = runtime.next_id();
    let cancel_rx = runtime.cancellations.register(&request_id);
    let req_name = payload.name.clone().unwrap_or_default();
    let input = ExecuteInput {
        request_id: request_id.clone(),
        name: req_name.clone(),
        method: payload.method.clone(),
        resolved_url,
        config: resolved_config,
        original_config: payload.config.clone(),
        original_url: payload.url.clone(),
    };

    // 后台任务需要的数据：从 State 里 clone 出拥有所有权的副本（都是 Clone 类型）。
    let bg_store = store.inner().clone();
    let bg_runtime = runtime.inner().clone();
    let bg_method = payload.method.clone();
    let bg_url = payload.url.clone();
    let bg_config = payload.config.clone();

    tauri::async_runtime::spawn(async move {
        let result = execute(input, cancel_rx, &bg_runtime.cancellations).await;

        // 写历史（脱敏：敏感变量值不写进快照）。
        let snapshot_value = serde_json::to_string(&bg_config).unwrap_or_else(|_| "{}".into());
        let preview: String = result.body.chars().take(2000).collect();
        let history = HistoryEntry {
            id: uuid::Uuid::new_v4().to_string(),
            request_id: String::new(),
            name: req_name,
            method: bg_method,
            url: bg_url,
            status_code: result.status as i32,
            status_text: result.status_text.clone(),
            duration_ms: result.elapsed_ms as i64,
            response_size: result.size_bytes as i64,
            success: result.success,
            error_message: result.error_message.clone(),
            request_snapshot: snapshot_value,
            response_preview: preview,
            created_at: result.started_at,
        };
        let _ = bg_store.insert_history(&history, 200);
        let _ = app.emit(EVENT_REQUEST_RESULT, &result);
    });

    Ok(ExecuteAck { request_id })
}

#[tauri::command]
pub fn api_cancel_request(runtime: State<'_, ApiRuntime>, request_id: String) -> Result<bool, String> {
    Ok(runtime.cancellations.cancel(&request_id))
}

#[tauri::command]
pub fn api_active_requests(runtime: State<'_, ApiRuntime>) -> Result<usize, String> {
    Ok(runtime.cancellations.active_count())
}

/* ============================ 历史 ============================ */

#[tauri::command]
pub fn api_list_history(store: State<'_, ApiStore>, limit: Option<usize>) -> Result<Vec<HistoryEntry>, String> {
    store.list_history(limit.unwrap_or(100))
}

#[tauri::command]
pub fn api_clear_history(store: State<'_, ApiStore>) -> Result<(), String> {
    store.clear_history()
}

/* ============================ 连通性自检 ============================ */

/// 仅供前端检测桌面端网络命令是否可用（浏览器调试模式下不可用）。
#[tauri::command]
pub fn api_probe_network() -> Result<bool, String> {
    // 构造一个 Client 但不发请求，验证 reqwest 运行时可用。
    let _ = Client::builder().build().map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_generates_unique_ids() {
        let rt = ApiRuntime::new();
        let a = rt.next_id();
        let b = rt.next_id();
        assert_ne!(a, b);
        assert!(a.starts_with("exec-"));
    }
}
