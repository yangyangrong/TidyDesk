//! SQLite persistence for tasks and local settings.

use crate::contract::{Task, TaskItem, TaskStatus};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::{Arc, Mutex}};

#[derive(Clone)]
pub struct TaskStore(Arc<Mutex<Connection>>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetail {
    pub task: Task,
    pub items: Vec<TaskItem>,
}

impl TaskStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("无法创建本地数据目录：{e}"))?;
        }
        let conn = Connection::open(path).map_err(|e| format!("无法打开任务数据库：{e}"))?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
        conn.pragma_update(None, "foreign_keys", "ON").map_err(|e| e.to_string())?;
        conn.execute_batch(include_str!("../migrations/001_initial.sql"))
            .map_err(|e| format!("初始化任务数据库失败：{e}"))?;
        conn.execute(
            "UPDATE tasks SET status='failed', finished_at=?1, error_summary='应用关闭前任务中断' WHERE status IN ('pending','running')",
            params![Utc::now().to_rfc3339()],
        ).map_err(|e| e.to_string())?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    pub fn insert_task(&self, task: &Task, input_names: &[String]) -> Result<(), String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO tasks(id,tool_id,status,created_at,started_at,finished_at,total,succeeded,failed,skipped,output_dir,error_summary) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![task.id, task.tool_id, status_str(&task.status), task.created_at, task.started_at, task.finished_at, task.total as i64, task.succeeded as i64, task.failed as i64, task.skipped as i64, task.output_dir, task.error_summary],
        ).map_err(|e| e.to_string())?;
        for name in input_names {
            tx.execute("INSERT INTO task_items(task_id,input_name,status) VALUES (?1,?2,'pending')", params![task.id, name])
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn set_running(&self, id: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "UPDATE tasks SET status='running', started_at=?2 WHERE id=?1 AND status='pending'",
            params![id, Utc::now().to_rfc3339()],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_progress(&self, id: &str, total: usize, succeeded: usize, failed: usize) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "UPDATE tasks SET total=?2,succeeded=?3,failed=?4 WHERE id=?1 AND status='running'",
            params![id, total as i64, succeeded as i64, failed as i64],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn finish_task(&self, task: &Task, items: &[TaskItem]) -> Result<(), String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE tasks SET status=?2,finished_at=?3,total=?4,succeeded=?5,failed=?6,skipped=?7,output_dir=?8,error_summary=?9 WHERE id=?1",
            params![task.id, status_str(&task.status), task.finished_at, task.total as i64, task.succeeded as i64, task.failed as i64, task.skipped as i64, task.output_dir, task.error_summary],
        ).map_err(|e| e.to_string())?;
        tx.execute("UPDATE task_items SET status='succeeded' WHERE task_id=?1", params![task.id]).map_err(|e| e.to_string())?;
        for item in items {
            let code = item.code.map(|value| serde_json::to_value(value).unwrap_or_default().as_str().unwrap_or_default().to_string());
            tx.execute(
                "UPDATE task_items SET output_name=?3,status=?4,code=?5,message=?6 WHERE task_id=?1 AND input_name=?2",
                params![item.task_id, item.input_name, item.output_name, item_status_str(&item.status), code, item.message],
            ).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn list_tasks(&self, limit: usize) -> Result<Vec<Task>, String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT id,tool_id,status,created_at,started_at,finished_at,total,succeeded,failed,skipped,output_dir,error_summary FROM tasks ORDER BY created_at DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![limit.clamp(1, 1000) as i64], row_task).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn get_task(&self, id: &str) -> Result<Option<TaskDetail>, String> {
        let conn = self.0.lock().map_err(|e| e.to_string())?;
        let task = conn.query_row("SELECT id,tool_id,status,created_at,started_at,finished_at,total,succeeded,failed,skipped,output_dir,error_summary FROM tasks WHERE id=?1", params![id], row_task)
            .optional().map_err(|e| e.to_string())?;
        let Some(task) = task else { return Ok(None) };
        let mut stmt = conn.prepare("SELECT task_id,input_name,output_name,status,code,message FROM task_items WHERE task_id=?1 ORDER BY id")
            .map_err(|e| e.to_string())?;
        let items = stmt.query_map(params![id], |row| {
            Ok(TaskItem { task_id: row.get(0)?, input_name: row.get(1)?, output_name: row.get(2)?, status: parse_item_status(&row.get::<_, String>(3)?), code: row.get::<_, Option<String>>(4)?.and_then(|code| serde_json::from_value(serde_json::Value::String(code)).ok()), message: row.get(5)? })
        }).map_err(|e| e.to_string())?;
        Ok(Some(TaskDetail { task, items: items.map(|r| r.map_err(|e| e.to_string())).collect::<Result<_,_>>()? }))
    }

    pub fn clear_tasks(&self) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.execute("DELETE FROM tasks", []).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 暴露底层连接，供 API Studio 等模块复用同一 SQLite 连接，避免多连接锁竞争。
    pub fn shared_connection(&self) -> Arc<Mutex<Connection>> {
        self.0.clone()
    }
}

fn row_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?, tool_id: row.get(1)?, status: parse_status(&row.get::<_, String>(2)?),
        created_at: row.get(3)?, started_at: row.get(4)?, finished_at: row.get(5)?,
        total: row.get::<_, i64>(6)?.max(0) as usize, succeeded: row.get::<_, i64>(7)?.max(0) as usize,
        failed: row.get::<_, i64>(8)?.max(0) as usize, skipped: row.get::<_, i64>(9)?.max(0) as usize,
        output_dir: row.get(10)?, error_summary: row.get(11)?,
    })
}

fn status_str(status: &TaskStatus) -> &'static str {
    match status { TaskStatus::Pending => "pending", TaskStatus::Running => "running", TaskStatus::Succeeded => "succeeded", TaskStatus::Partial => "partial", TaskStatus::Failed => "failed", TaskStatus::Cancelled => "cancelled" }
}
fn parse_status(value: &str) -> TaskStatus {
    match value { "pending" => TaskStatus::Pending, "running" => TaskStatus::Running, "succeeded" => TaskStatus::Succeeded, "partial" => TaskStatus::Partial, "cancelled" => TaskStatus::Cancelled, _ => TaskStatus::Failed }
}
fn item_status_str(status: &crate::contract::TaskItemStatus) -> &'static str {
    use crate::contract::TaskItemStatus::*;
    match status { Pending => "pending", Running => "running", Succeeded => "succeeded", Failed => "failed", Skipped => "skipped", Cancelled => "cancelled" }
}
fn parse_item_status(value: &str) -> crate::contract::TaskItemStatus {
    use crate::contract::TaskItemStatus::*;
    match value { "running" => Running, "succeeded" => Succeeded, "failed" => Failed, "skipped" => Skipped, "cancelled" => Cancelled, _ => Pending }
}
