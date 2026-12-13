//! TidyDesk 共享契约（Phase 0 冻结版，Rust 侧镜像）
//!
//! 与 `src/types/index.ts` 一一对应。所有模块从这里取类型和常量，
//! 不要各自发明字段。当前仅供后续模块使用，所以允许未引用的定义。
#![allow(dead_code)]

use serde::{Deserialize, Serialize};

/* ============ 命名契约 ============ */

pub const PROTOCOL_VERSION: u32 = 1;

pub const CMD_SUBMIT_TASK: &str = "submit_task";
pub const CMD_CANCEL_TASK: &str = "cancel_task";
pub const CMD_LIST_TASKS: &str = "list_tasks";
pub const CMD_GET_TASK: &str = "get_task";
pub const CMD_CLEAR_TASKS: &str = "clear_tasks";
pub const CMD_REVEAL_DIRECTORY: &str = "reveal_directory";
/// 现有重命名命令，Phase 2 统一到 submit_task 前保持兼容。
pub const CMD_RUN_RENAME: &str = "run_rename";

pub const EVENT_TASK_PROGRESS: &str = "task-progress";
pub const EVENT_TASK_RESULT: &str = "task-result";
/// 现有重命名进度事件，Phase 2 统一到 task-progress 前保持兼容。
pub const EVENT_RENAME_PROGRESS: &str = "rename-progress";

/* ============ 通用状态与错误码 ============ */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Succeeded,
    Partial,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskItemStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidInput,
    SourceNotFound,
    TargetExists,
    InvalidName,
    OutputUnwritable,
    PermissionDenied,
    DiskFull,
    UnsupportedFormat,
    Timeout,
    WorkerCrash,
    ProtocolMismatch,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub file: Option<String>,
    pub detail: Option<String>,
}

/* ============ 任务 ============ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRequest {
    #[serde(default)]
    pub task_id: Option<String>,
    pub tool_id: String,
    pub inputs: Vec<String>,
    pub output_dir: String,
    pub options: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub tool_id: String,
    pub status: TaskStatus,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub output_dir: String,
    pub error_summary: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItem {
    pub task_id: String,
    pub input_name: String,
    pub output_name: Option<String>,
    pub status: TaskItemStatus,
    pub code: Option<ErrorCode>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub task_id: String,
    pub completed: usize,
    pub total: usize,
    pub current: String,
    pub status: TaskStatus,
    pub succeeded: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskResult {
    pub task_id: String,
    pub status: TaskStatus,
    pub outputs: Vec<String>,
    pub failed: Vec<AppError>,
}

/* ============ 设置 ============ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: String,
    pub default_output_strategy: String,
    pub keep_history: bool,
    pub worker_concurrency: usize,
}

/* ============ Python Sidecar 协议（JSON Lines，snake_case） ============ */

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerRequest {
    Run {
        protocol_version: u32,
        task_id: String,
        tool_id: String,
        inputs: Vec<String>,
        output_dir: String,
        options: serde_json::Value,
    },
    Cancel {
        protocol_version: u32,
        task_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerEvent {
    Accepted {
        protocol_version: u32,
        task_id: String,
    },
    Progress {
        protocol_version: u32,
        task_id: String,
        completed: usize,
        total: usize,
        current: String,
    },
    Result {
        protocol_version: u32,
        task_id: String,
        status: TaskStatus,
        outputs: Vec<String>,
        failed: Vec<AppError>,
    },
    Error {
        protocol_version: u32,
        task_id: String,
        code: ErrorCode,
        message: String,
    },
}
