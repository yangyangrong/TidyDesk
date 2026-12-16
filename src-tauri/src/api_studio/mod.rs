//! API Studio —— 本地 API 调试工作台（V1.0）。
//!
//! 作为独立业务模块组织，不直接依赖其他工具的内部实现；只复用公共的
//! SQLite 数据库（同一连接）和 Tauri 命令通道。请求由 Rust 网络层发出，
//! 绕开 WebView 的 CORS 限制。数据全部存本机，不上云。

pub mod models;
pub mod store;
pub mod variable;
pub mod executor;
pub mod commands;
