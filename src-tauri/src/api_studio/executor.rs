//! HTTP 请求执行引擎（方案第五章）。
//!
//! - 由 Rust reqwest 发出请求，绕开 WebView 的 CORS 限制。
//! - 支持 Basic / Bearer / API Key 认证，多种 Body 类型，超时/重定向/TLS 开关。
//! - 取消：每个请求分配 requestId，全局保存 oneshot::Sender；取消命令发信号，
//!   执行侧用 tokio::select! 同时等待「请求完成」与「取消信号」，互不干扰。
//! - 响应做大小限制，非 UTF-8 标记为 binary，不假设所有响应都是 JSON。

use super::models::*;
use reqwest::{
    header::{HeaderName, HeaderValue},
    multipart::{Form, Part},
    redirect::Policy,
    Body, Client, Method,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// 全局取消句柄表：requestId -> 取消信号的发送端。
#[derive(Clone, Default)]
pub struct CancelRegistry(Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>);

impl CancelRegistry {
    pub fn register(&self, id: &str) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        self.0.lock().unwrap().insert(id.to_string(), tx);
        rx
    }

    pub fn cancel(&self, id: &str) -> bool {
        if let Some(tx) = self.0.lock().unwrap().remove(id) {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }

    pub fn remove(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }

    pub fn active_count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

/// 执行参数：已经完成变量替换的配置。
pub struct ExecuteInput {
    pub request_id: String,
    pub name: String,
    pub method: String,
    pub resolved_url: String,
    pub config: RequestConfig,
    /// 用于历史快照的原始配置（未替换变量）。
    pub original_config: RequestConfig,
    pub original_url: String,
}

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// 执行一次 HTTP 请求。返回 Result，取消也算一种「成功返回」的结果（success=false + 取消文案）。
pub async fn execute(
    input: ExecuteInput,
    cancel_rx: oneshot::Receiver<()>,
    cancellations: &CancelRegistry,
) -> ExecutionResult {
    let request_id = input.request_id.clone();
    let started_at = now_ms();
    let started = Instant::now();

    let result = execute_inner(input, cancel_rx, started_at, started).await;
    // 无论成功失败，执行结束后清掉取消句柄。
    cancellations.remove(&request_id);
    result
}

/// 执行结果的内部三态：成功拿到响应 / 请求失败 / 被取消。
enum ExecOutcome {
    Response(RawResponse),
    Failed(String),
    Cancelled,
}

async fn execute_inner(
    input: ExecuteInput,
    cancel_rx: oneshot::Receiver<()>,
    started_at: i64,
    started: Instant,
) -> ExecutionResult {
    let request_id = input.request_id.clone();
    let resolved_url = input.resolved_url.clone();

    // 用 select! 竞速：请求完成 或 收到取消信号。注意直接把 future 放进 select!，
    // 不先 await——否则 future 已被执行完毕，取消信号就没有竞速意义了。
    let request_future = run_request(&input);
    let final_outcome: ExecOutcome = tokio::select! {
        value = request_future => match value {
            Ok(resp) => ExecOutcome::Response(resp),
            Err(err) => ExecOutcome::Failed(err.0),
        },
        _ = cancel_rx => ExecOutcome::Cancelled,
    };

    let elapsed = started.elapsed().as_millis();
    let base = |success: bool, error_message: String| ExecutionResult {
        request_id: request_id.clone(),
        status: 0, status_text: String::new(), headers: vec![], cookies: vec![],
        body: String::new(), size_bytes: 0, elapsed_ms: elapsed,
        final_url: String::new(), redirected: false, binary: false,
        success, error_message, started_at, resolved_url: resolved_url.clone(),
    };

    match final_outcome {
        ExecOutcome::Response(resp) => ExecutionResult {
            request_id,
            status: resp.status,
            status_text: resp.status_text,
            headers: resp.headers,
            cookies: resp.cookies,
            body: resp.body,
            size_bytes: resp.size_bytes,
            elapsed_ms: elapsed,
            final_url: resp.final_url,
            redirected: resp.redirected,
            binary: resp.binary,
            success: true,
            error_message: String::new(),
            started_at,
            resolved_url,
        },
        ExecOutcome::Cancelled => base(false, "请求已取消".into()),
        ExecOutcome::Failed(msg) => base(false, msg),
    }
}

struct RequestError(String);

struct RawResponse {
    status: u16,
    status_text: String,
    headers: Vec<ResponseHeaderItem>,
    cookies: Vec<CookieItem>,
    body: String,
    size_bytes: usize,
    final_url: String,
    redirected: bool,
    binary: bool,
}

async fn run_request(input: &ExecuteInput) -> std::result::Result<RawResponse, RequestError> {
    let url = input.resolved_url.trim();
    if url.is_empty() {
        return Err(RequestError("请填写请求地址".into()));
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(RequestError("地址必须以 http:// 或 https:// 开头".into()));
    }
    let method = Method::from_bytes(input.method.trim().to_ascii_uppercase().as_bytes())
        .map_err(|_| RequestError(format!("无效的请求方法：{}", input.method)))?;

    let settings = &input.config.settings;
    let timeout_ms = settings.timeout_ms.clamp(1000, 120_000);
    let redirect = if settings.follow_redirects { Policy::limited(10) } else { Policy::none() };
    let client = Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .redirect(redirect)
        .danger_accept_invalid_certs(!settings.verify_tls)
        .build()
        .map_err(|e| RequestError(format!("创建 HTTP 客户端失败：{e}")))?;

    // 1) 先把所有影响 URL 的因素一次性算进 final_url：Params + query 方式的 API Key。
    //    RequestBuilder 没有公开的 method()/url() 读取接口，因此不能在 builder 上中途重建，
    //    必须在创建 builder 之前把 URL 完全确定下来。
    let mut final_url = reqwest::Url::parse(url)
        .map_err(|e| RequestError(format!("URL 不合法：{e}")))?;
    let enabled_params: Vec<&KeyValue> = input.config.params.iter()
        .filter(|p| p.enabled && !p.key.trim().is_empty()).collect();
    if !enabled_params.is_empty() {
        let mut pairs = final_url.query_pairs_mut();
        for p in &enabled_params {
            pairs.append_pair(p.key.trim(), &p.value);
        }
    }
    let auth = &input.config.auth;
    if auth.auth_type == AuthType::ApiKey
        && auth.key_in.eq_ignore_ascii_case("query")
        && !auth.key_name.trim().is_empty()
    {
        final_url.query_pairs_mut().append_pair(&auth.key_name, &auth.key_value);
    }

    let mut request = client.request(method, final_url);

    // 2) 认证。Basic / Bearer 用 reqwest 内置方法；API Key 的 header 方式并入下方 headers。
    match auth.auth_type {
        AuthType::Basic => {
            request = request.basic_auth(&auth.username, Some(&auth.password));
        }
        AuthType::Bearer => {
            if !auth.token.is_empty() {
                request = request.bearer_auth(&auth.token);
            }
        }
        AuthType::ApiKey | AuthType::None => {}
    }

    // 3) Headers：过滤禁用行与空 key，校验非法字符。用户显式设置的头优先于自动生成的。
    let mut user_headers: Vec<(String, String)> = Vec::new();
    for header in &input.config.headers {
        if !header.enabled || header.key.trim().is_empty() {
            continue;
        }
        let key = header.key.trim();
        user_headers.push((key.to_string(), header.value.trim().to_string()));
    }
    if auth.auth_type == AuthType::ApiKey
        && auth.key_in.eq_ignore_ascii_case("header")
        && !auth.key_name.trim().is_empty()
    {
        user_headers.push((auth.key_name.trim().to_string(), auth.key_value.clone()));
    }
    let has_content_type = user_headers.iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
    for (key, value) in &user_headers {
        let name = HeaderName::from_bytes(key.as_bytes())
            .map_err(|_| RequestError(format!("请求头名称不合法：{key}")))?;
        let val = HeaderValue::from_str(value)
            .map_err(|_| RequestError(format!("请求头「{key}」的值含非法字符")))?;
        request = request.header(name, val);
    }

    // 4) Body：按类型组装。form-data 是多部分，其余是普通字节体。
    let body_type = &input.config.body.body_type;
    match body_type {
        BodyType::None => {}
        BodyType::FormData => {
            let mut form = Form::new();
            for field in &input.config.body.form_data {
                if !field.enabled || field.key.trim().is_empty() {
                    continue;
                }
                if field.is_file {
                    let path = std::path::Path::new(&field.value);
                    let file_name = if field.file_name.is_empty() {
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string()
                    } else {
                        field.file_name.clone()
                    };
                    let bytes = std::fs::read(path)
                        .map_err(|e| RequestError(format!("读取文件字段「{}」失败：{e}", field.key)))?;
                    let part = Part::bytes(bytes).file_name(file_name);
                    form = form.part(field.key.trim().to_string(), part);
                } else {
                    form = form.text(field.key.trim().to_string(), field.value.clone());
                }
            }
            request = request.multipart(form);
        }
        BodyType::Binary => {
            let content = input.config.body.content.trim();
            let bytes = std::fs::read(std::path::Path::new(content))
                .map_err(|e| RequestError(format!("读取二进制文件失败：{e}")))?;
            request = request.body(Body::from(bytes));
        }
        other => {
            if !has_content_type {
                let ct = match other {
                    BodyType::Json => Some("application/json; charset=utf-8"),
                    BodyType::Text => Some("text/plain; charset=utf-8"),
                    BodyType::Xml => Some("application/xml; charset=utf-8"),
                    BodyType::FormUrlencoded => Some("application/x-www-form-urlencoded"),
                    _ => None,
                };
                if let Some(ct) = ct {
                    request = request.header("content-type", ct);
                }
            }
            request = request.body(input.config.body.content.clone());
        }
    }
    // form-data 由 reqwest 自动补带 boundary 的 content-type，无需手动设置。

    let response = request.send().await.map_err(|e| RequestError(describe_send_error(&e)))?;
    let redirected = response.url().as_str() != url;
    let final_url = response.url().to_string();
    let status = response.status().as_u16();
    let status_text = response.status().canonical_reason().unwrap_or("").to_string();
    let headers: Vec<ResponseHeaderItem> = response.headers().iter()
        .map(|(name, value)| ResponseHeaderItem {
            name: name.as_str().to_string(),
            value: value.to_str().unwrap_or("<非 UTF-8 值>").to_string(),
        }).collect();
    let cookies: Vec<CookieItem> = headers.iter()
        .filter(|h| h.name.eq_ignore_ascii_case("set-cookie"))
        .map(|h| parse_cookie(&h.value)).collect();

    let bytes = response.bytes().await.map_err(|e| RequestError(format!("读取响应体失败：{e}")))?;
    let size_bytes = bytes.len();
    let truncated = size_bytes > MAX_BODY_BYTES;
    let slice = if truncated { &bytes[..MAX_BODY_BYTES] } else { &bytes[..] };
    let (mut body, binary) = match std::str::from_utf8(slice) {
        Ok(text) => (text.to_string(), false),
        Err(_) => (String::from_utf8_lossy(slice).into_owned(), true),
    };
    if truncated {
        body.push_str(&format!("\n\n… 响应体超过 {} KB，仅显示前 {} KB。", MAX_BODY_BYTES / 1024, MAX_BODY_BYTES / 1024));
    }

    Ok(RawResponse {
        status,
        status_text,
        headers,
        cookies,
        body,
        size_bytes,
        final_url,
        redirected,
        binary,
    })
}

fn parse_cookie(raw: &str) -> CookieItem {
    let mut name = String::new();
    let mut value = String::new();
    let mut domain = String::new();
    let mut path = String::new();
    for (i, part) in raw.split(';').enumerate() {
        let part = part.trim();
        if i == 0 {
            if let Some((k, v)) = part.split_once('=') {
                name = k.to_string();
                value = v.to_string();
            }
        } else if let Some((k, v)) = part.split_once('=') {
            match k.trim().to_ascii_lowercase().as_str() {
                "domain" => domain = v.trim().to_string(),
                "path" => path = v.trim().to_string(),
                _ => {}
            }
        }
    }
    CookieItem { name, value, domain, path }
}

fn describe_send_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "请求超时：服务器在设定时间内没有响应，可尝试调大超时时间".into()
    } else if error.is_connect() {
        format!("连接失败：{error}（检查地址、网络或代理设置）")
    } else if error.is_request() {
        format!("请求无效：{error}")
    } else {
        format!("请求失败：{error}")
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_registry_tracks_requests() {
        let reg = CancelRegistry::default();
        let _rx = reg.register("req-1");
        assert_eq!(reg.active_count(), 1);
        assert!(reg.cancel("req-1"));
        assert_eq!(reg.active_count(), 0);
        assert!(!reg.cancel("req-1"), "取消不存在的请求应返回 false");
    }

    #[test]
    fn parse_cookie_fields() {
        let c = parse_cookie("session=abc123; Path=/api; Domain=example.com; HttpOnly");
        assert_eq!(c.name, "session");
        assert_eq!(c.value, "abc123");
        assert_eq!(c.path, "/api");
        assert_eq!(c.domain, "example.com");
    }

    #[test]
    fn rejects_non_http_url() {
        let input = ExecuteInput {
            request_id: "r".into(), name: "".into(), method: "GET".into(),
            resolved_url: "ftp://example.com".into(),
            config: RequestConfig::default(), original_config: RequestConfig::default(),
            original_url: "ftp://example.com".into(),
        };
        let (_tx, rx) = oneshot::channel();
        let reg = CancelRegistry::default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let result = rt.block_on(execute(input, rx, &reg));
        assert!(!result.success);
        assert!(result.error_message.contains("http://"));
    }
}
