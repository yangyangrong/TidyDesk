//! API Studio 统一数据模型。
//! 所有 payload 字段用 camelCase，与前端 TypeScript 契约一一对应。

use serde::{Deserialize, Serialize};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/* ============================ 请求配置（方案 5.2） ============================ */

/// 请求配置里的一行键值（Params / Headers 通用）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 认证方式。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum AuthType {
    #[default]
    None,
    Basic,
    Bearer,
    ApiKey,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfig {
    #[serde(default)]
    pub auth_type: AuthType,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub token: String,
    /// API Key 放在 header 还是 query。
    #[serde(default = "default_in_header")]
    pub key_in: String,
    #[serde(default)]
    pub key_name: String,
    #[serde(default)]
    pub key_value: String,
}

/// 请求体类型。
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum BodyType {
    #[default]
    None,
    Json,
    Text,
    Xml,
    FormUrlencoded,
    FormData,
    Binary,
}

impl BodyType {
    pub fn as_str(&self) -> &'static str {
        match self {
            BodyType::None => "none",
            BodyType::Json => "json",
            BodyType::Text => "text",
            BodyType::Xml => "xml",
            BodyType::FormUrlencoded => "form-urlencoded",
            BodyType::FormData => "form-data",
            BodyType::Binary => "binary",
        }
    }
    pub fn parse(value: &str) -> BodyType {
        match value {
            "json" => BodyType::Json,
            "text" | "raw" => BodyType::Text,
            "xml" => BodyType::Xml,
            "form" | "form-urlencoded" => BodyType::FormUrlencoded,
            "form-data" | "multipart" => BodyType::FormData,
            "binary" | "file" => BodyType::Binary,
            _ => BodyType::None,
        }
    }
}

/// form-data 的一个字段（文本或文件）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FormField {
    pub key: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// true 表示 value 是本地文件路径，读取文件内容作为文件字段。
    #[serde(default)]
    pub is_file: bool,
    #[serde(default)]
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BodyConfig {
    #[serde(default)]
    pub body_type: BodyType,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub form_data: Vec<FormField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsConfig {
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default = "default_true")]
    pub follow_redirects: bool,
    #[serde(default = "default_true")]
    pub verify_tls: bool,
}
impl Default for SettingsConfig {
    fn default() -> Self {
        SettingsConfig { timeout_ms: default_timeout_ms(), follow_redirects: true, verify_tls: true }
    }
}

/// 一份完整的请求配置（存进 api_request.request_config，也是发送时的输入）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RequestConfig {
    #[serde(default)]
    pub params: Vec<KeyValue>,
    #[serde(default)]
    pub headers: Vec<KeyValue>,
    #[serde(default)]
    pub body: BodyConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub settings: SettingsConfig,
}

/* ============================ 持久化实体 ============================ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub parent_id: Option<String>,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}
impl Collection {
    pub fn new(name: String, description: String, parent_id: Option<String>) -> Self {
        let t = now_ms();
        Collection { id: uuid::Uuid::new_v4().to_string(), name, description, parent_id, sort_order: t, created_at: t, updated_at: t }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: String,
    pub collection_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}
impl Folder {
    pub fn new(collection_id: String, parent_id: Option<String>, name: String) -> Self {
        let t = now_ms();
        Folder { id: uuid::Uuid::new_v4().to_string(), collection_id, parent_id, name, sort_order: t, created_at: t, updated_at: t }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRequest {
    pub id: String,
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub config: RequestConfig,
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
}
impl SavedRequest {
    pub fn new(collection_id: String, folder_id: Option<String>, name: String, method: String, url: String, config: RequestConfig) -> Self {
        let t = now_ms();
        SavedRequest { id: uuid::Uuid::new_v4().to_string(), collection_id, folder_id, name, method, url, config, sort_order: t, created_at: t, updated_at: t }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_active: bool,
    pub created_at: i64,
    pub updated_at: i64,
}
impl Environment {
    pub fn new(name: String, description: String) -> Self {
        let t = now_ms();
        Environment { id: uuid::Uuid::new_v4().to_string(), name, description, is_active: false, created_at: t, updated_at: t }
    }
}

/// 变量作用域。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum VarScope {
    Global,
    Collection,
    Environment,
    Local,
}
impl VarScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            VarScope::Global => "global",
            VarScope::Collection => "collection",
            VarScope::Environment => "environment",
            VarScope::Local => "local",
        }
    }
    pub fn parse(value: &str) -> VarScope {
        match value {
            "collection" => VarScope::Collection,
            "environment" => VarScope::Environment,
            "local" => VarScope::Local,
            _ => VarScope::Global,
        }
    }
    /// 优先级：Local > Environment > Collection > Global，数值越大越高。
    pub fn priority(&self) -> u8 {
        match self {
            VarScope::Global => 1,
            VarScope::Collection => 2,
            VarScope::Environment => 3,
            VarScope::Local => 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variable {
    pub id: String,
    pub scope_type: String,
    pub scope_id: String,
    pub key: String,
    pub value: String,
    pub is_secret: bool,
    pub enabled: bool,
    pub created_at: i64,
    pub updated_at: i64,
}
impl Variable {
    pub fn new(scope: &VarScope, scope_id: &str, key: String, value: String, is_secret: bool) -> Self {
        let t = now_ms();
        Variable {
            id: uuid::Uuid::new_v4().to_string(),
            scope_type: scope.as_str().into(),
            scope_id: scope_id.to_string(),
            key, value, is_secret, enabled: true,
            created_at: t, updated_at: t,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub request_id: String,
    pub name: String,
    pub method: String,
    pub url: String,
    pub status_code: i32,
    pub status_text: String,
    pub duration_ms: i64,
    pub response_size: i64,
    pub success: bool,
    pub error_message: String,
    pub request_snapshot: String,
    pub response_preview: String,
    pub created_at: i64,
}

/* ============================ 执行结果 ============================ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseHeaderItem {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieItem {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
}

/// 一次请求的执行结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionResult {
    pub request_id: String,       // 本次执行的唯一 ID，用于取消与历史关联
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<ResponseHeaderItem>,
    pub cookies: Vec<CookieItem>,
    pub body: String,
    pub size_bytes: usize,
    pub elapsed_ms: u128,
    pub final_url: String,
    pub redirected: bool,
    pub binary: bool,
    pub success: bool,
    pub error_message: String,
    pub started_at: i64,
    /// 实际发出的请求（变量已替换），用于历史快照展示。
    pub resolved_url: String,
}

/* ============================ 默认值 ============================ */

fn default_true() -> bool { true }
fn default_timeout_ms() -> u64 { 30000 }
fn default_in_header() -> String { "header".into() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_priority_order() {
        assert!(VarScope::Local.priority() > VarScope::Environment.priority());
        assert!(VarScope::Environment.priority() > VarScope::Collection.priority());
        assert!(VarScope::Collection.priority() > VarScope::Global.priority());
    }

    #[test]
    fn body_type_roundtrip() {
        assert_eq!(BodyType::parse("form-urlencoded"), BodyType::FormUrlencoded);
        assert_eq!(BodyType::parse("form"), BodyType::FormUrlencoded);
        assert_eq!(BodyType::parse("text"), BodyType::Text);
        assert_eq!(BodyType::None.as_str(), "none");
    }

    #[test]
    fn default_settings() {
        let s = SettingsConfig::default();
        assert_eq!(s.timeout_ms, 30000);
        assert!(s.verify_tls);
        assert!(s.follow_redirects);
    }
}
