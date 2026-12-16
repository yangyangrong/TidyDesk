//! API Studio 的 SQLite 持久化层。
//! 与 TaskStore 共用同一个 SQLite 文件和同一个 Mutex<Connection>（在 main.rs 传入），
//! 避免多连接锁竞争；初始化时执行 002_api_studio.sql 建表。

use super::models::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::{Arc, Mutex};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct ApiStore(Arc<Mutex<Connection>>);

impl ApiStore {
    pub fn new(conn: Arc<Mutex<Connection>>) -> Result<Self, String> {
        {
            let guard = conn.lock().map_err(|e| e.to_string())?;
            guard.execute_batch(include_str!("../../migrations/002_api_studio.sql"))
                .map_err(|e| format!("初始化 API Studio 数据表失败：{e}"))?;
        }
        Ok(Self(conn))
    }

    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.0.lock().map_err(|e| format!("数据库锁不可用：{e}"))
    }

    /* ------------------------------ 集合 ------------------------------ */

    pub fn list_collections(&self) -> Result<Vec<Collection>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,name,description,parent_id,sort_order,created_at,updated_at FROM api_collection ORDER BY sort_order,created_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(Collection {
            id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, parent_id: r.get(3)?,
            sort_order: r.get(4)?, created_at: r.get(5)?, updated_at: r.get(6)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn insert_collection(&self, c: &Collection) -> Result<(), String> {
        self.conn()?.execute(
            "INSERT INTO api_collection(id,name,description,parent_id,sort_order,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![c.id, c.name, c.description, c.parent_id, c.sort_order, c.created_at, c.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_collection(&self, c: &Collection) -> Result<(), String> {
        self.conn()?.execute(
            "UPDATE api_collection SET name=?2,description=?3,parent_id=?4,sort_order=?5,updated_at=?6 WHERE id=?1",
            params![c.id, c.name, c.description, c.parent_id, c.sort_order, c.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 删除集合：手动级联删除文件夹、请求及其变量，避免开启外键级联的复杂依赖。
    pub fn delete_collection(&self, id: &str) -> Result<(), String> {
        let conn = self.conn()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_variable WHERE scope_type='collection' AND scope_id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_request WHERE collection_id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_folder WHERE collection_id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_collection WHERE id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    /* ------------------------------ 文件夹 ------------------------------ */

    pub fn list_folders(&self) -> Result<Vec<Folder>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,collection_id,parent_id,name,sort_order,created_at,updated_at FROM api_folder ORDER BY sort_order,created_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(Folder {
            id: r.get(0)?, collection_id: r.get(1)?, parent_id: r.get(2)?, name: r.get(3)?,
            sort_order: r.get(4)?, created_at: r.get(5)?, updated_at: r.get(6)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn insert_folder(&self, f: &Folder) -> Result<(), String> {
        self.conn()?.execute(
            "INSERT INTO api_folder(id,collection_id,parent_id,name,sort_order,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![f.id, f.collection_id, f.parent_id, f.name, f.sort_order, f.created_at, f.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_folder(&self, f: &Folder) -> Result<(), String> {
        self.conn()?.execute(
            "UPDATE api_folder SET name=?2,parent_id=?3,sort_order=?4,updated_at=?5 WHERE id=?1",
            params![f.id, f.name, f.parent_id, f.sort_order, f.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 删除文件夹：递归删除子文件夹与其中的请求。
    pub fn delete_folder(&self, id: &str) -> Result<(), String> {
        let conn = self.conn()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut stmt = tx.prepare("SELECT id FROM api_folder WHERE parent_id=?1").map_err(|e| e.to_string())?;
        let children: Vec<String> = stmt.query_map(params![id], |r| r.get(0)).map_err(|e| e.to_string())?
            .map(|r| r.map_err(|e| e.to_string())).collect::<Result<_,_>>()?;
        drop(stmt);
        tx.execute("DELETE FROM api_request WHERE folder_id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_folder WHERE id=?1", params![id]).map_err(|e| e.to_string())?;
        for child in children {
            tx.execute("DELETE FROM api_request WHERE folder_id=?1", params![child]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM api_folder WHERE id=?1", params![child]).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    /* ------------------------------ 请求 ------------------------------ */

    pub fn list_requests(&self) -> Result<Vec<SavedRequest>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,collection_id,folder_id,name,method,url,request_config,sort_order,created_at,updated_at FROM api_request ORDER BY sort_order,created_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| {
            let config_json: String = r.get(6)?;
            let config = serde_json::from_str(&config_json).unwrap_or_default();
            Ok(SavedRequest {
                id: r.get(0)?, collection_id: r.get(1)?, folder_id: r.get(2)?, name: r.get(3)?,
                method: r.get(4)?, url: r.get(5)?, config, sort_order: r.get(7)?,
                created_at: r.get(8)?, updated_at: r.get(9)?,
            })
        }).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn get_request(&self, id: &str) -> Result<Option<SavedRequest>, String> {
        let conn = self.conn()?;
        conn.query_row("SELECT id,collection_id,folder_id,name,method,url,request_config,sort_order,created_at,updated_at FROM api_request WHERE id=?1", params![id], |r| {
            let config_json: String = r.get(6)?;
            let config = serde_json::from_str(&config_json).unwrap_or_default();
            Ok(SavedRequest {
                id: r.get(0)?, collection_id: r.get(1)?, folder_id: r.get(2)?, name: r.get(3)?,
                method: r.get(4)?, url: r.get(5)?, config, sort_order: r.get(7)?,
                created_at: r.get(8)?, updated_at: r.get(9)?,
            })
        }).optional().map_err(|e| e.to_string())
    }

    pub fn insert_request(&self, req: &SavedRequest) -> Result<(), String> {
        let config = serde_json::to_string(&req.config).map_err(|e| e.to_string())?;
        self.conn()?.execute(
            "INSERT INTO api_request(id,collection_id,folder_id,name,method,url,request_config,sort_order,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![req.id, req.collection_id, req.folder_id, req.name, req.method, req.url, config, req.sort_order, req.created_at, req.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_request(&self, req: &SavedRequest) -> Result<(), String> {
        let config = serde_json::to_string(&req.config).map_err(|e| e.to_string())?;
        self.conn()?.execute(
            "UPDATE api_request SET name=?2,folder_id=?3,method=?4,url=?5,request_config=?6,updated_at=?7 WHERE id=?1",
            params![req.id, req.name, req.folder_id, req.method, req.url, config, req.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn delete_request(&self, id: &str) -> Result<(), String> {
        self.conn()?.execute("DELETE FROM api_request WHERE id=?1", params![id])
            .map(|_| ()).map_err(|e| e.to_string())
    }

    /* ------------------------------ 环境 ------------------------------ */

    pub fn list_environments(&self) -> Result<Vec<Environment>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,name,description,is_active,created_at,updated_at FROM api_environment ORDER BY created_at")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(Environment {
            id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, is_active: r.get::<_, i64>(3)? != 0,
            created_at: r.get(4)?, updated_at: r.get(5)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn insert_environment(&self, e: &Environment) -> Result<(), String> {
        self.conn()?.execute(
            "INSERT INTO api_environment(id,name,description,is_active,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![e.id, e.name, e.description, e.is_active as i64, e.created_at, e.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_environment(&self, e: &Environment) -> Result<(), String> {
        self.conn()?.execute(
            "UPDATE api_environment SET name=?2,description=?3,updated_at=?4 WHERE id=?1",
            params![e.id, e.name, e.description, e.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    /// 激活某个环境（同时取消其他环境的激活状态），原子操作。
    pub fn activate_environment(&self, id: &str) -> Result<(), String> {
        let conn = self.conn()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let now = now_ms();
        tx.execute("UPDATE api_environment SET is_active=0, updated_at=?1 WHERE is_active=1", params![now]).map_err(|e| e.to_string())?;
        tx.execute("UPDATE api_environment SET is_active=1, updated_at=?1 WHERE id=?2", params![now, id]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn delete_environment(&self, id: &str) -> Result<(), String> {
        let conn = self.conn()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_variable WHERE scope_type='environment' AND scope_id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM api_environment WHERE id=?1", params![id]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    /* ------------------------------ 变量 ------------------------------ */

    pub fn list_variables(&self) -> Result<Vec<Variable>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,scope_type,scope_id,key,value,is_secret,enabled,created_at,updated_at FROM api_variable ORDER BY scope_type,scope_id,key")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(Variable {
            id: r.get(0)?, scope_type: r.get(1)?, scope_id: r.get(2)?, key: r.get(3)?, value: r.get(4)?,
            is_secret: r.get::<_, i64>(5)? != 0, enabled: r.get::<_, i64>(6)? != 0,
            created_at: r.get(7)?, updated_at: r.get(8)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn list_variables_for_scope(&self, scope: &str, scope_id: &str) -> Result<Vec<Variable>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,scope_type,scope_id,key,value,is_secret,enabled,created_at,updated_at FROM api_variable WHERE scope_type=?1 AND scope_id=?2 ORDER BY key")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![scope, scope_id], |r| Ok(Variable {
            id: r.get(0)?, scope_type: r.get(1)?, scope_id: r.get(2)?, key: r.get(3)?, value: r.get(4)?,
            is_secret: r.get::<_, i64>(5)? != 0, enabled: r.get::<_, i64>(6)? != 0,
            created_at: r.get(7)?, updated_at: r.get(8)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn insert_variable(&self, v: &Variable) -> Result<(), String> {
        self.conn()?.execute(
            "INSERT INTO api_variable(id,scope_type,scope_id,key,value,is_secret,enabled,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![v.id, v.scope_type, v.scope_id, v.key, v.value, v.is_secret as i64, v.enabled as i64, v.created_at, v.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn update_variable(&self, v: &Variable) -> Result<(), String> {
        self.conn()?.execute(
            "UPDATE api_variable SET value=?2,is_secret=?3,enabled=?4,updated_at=?5 WHERE id=?1",
            params![v.id, v.value, v.is_secret as i64, v.enabled as i64, v.updated_at],
        ).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn delete_variable(&self, id: &str) -> Result<(), String> {
        self.conn()?.execute("DELETE FROM api_variable WHERE id=?1", params![id])
            .map(|_| ()).map_err(|e| e.to_string())
    }

    /* ------------------------------ 历史 ------------------------------ */

    /// 写入一条历史；按容量上限清理最旧的记录（默认保留 200 条）。
    pub fn insert_history(&self, h: &HistoryEntry, keep: usize) -> Result<(), String> {
        let conn = self.conn()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO api_history(id,request_id,name,method,url,status_code,status_text,duration_ms,response_size,success,error_message,request_snapshot,response_preview,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![h.id, h.request_id, h.name, h.method, h.url, h.status_code, h.status_text, h.duration_ms, h.response_size, h.success as i64, h.error_message, h.request_snapshot, h.response_preview, h.created_at],
        ).map_err(|e| e.to_string())?;
        // 删除超出上限的最旧记录
        tx.execute(
            "DELETE FROM api_history WHERE id NOT IN (SELECT id FROM api_history ORDER BY created_at DESC LIMIT ?1)",
            params![keep.clamp(1, 5000) as i64],
        ).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, String> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT id,request_id,name,method,url,status_code,status_text,duration_ms,response_size,success,error_message,request_snapshot,response_preview,created_at FROM api_history ORDER BY created_at DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![limit.clamp(1, 1000) as i64], |r| Ok(HistoryEntry {
            id: r.get(0)?, request_id: r.get(1)?, name: r.get(2)?, method: r.get(3)?, url: r.get(4)?,
            status_code: r.get(5)?, status_text: r.get(6)?, duration_ms: r.get(7)?, response_size: r.get(8)?,
            success: r.get::<_, i64>(9)? != 0, error_message: r.get(10)?, request_snapshot: r.get(11)?,
            response_preview: r.get(12)?, created_at: r.get(13)?,
        })).map_err(|e| e.to_string())?;
        rows.map(|r| r.map_err(|e| e.to_string())).collect()
    }

    pub fn clear_history(&self) -> Result<(), String> {
        self.conn()?.execute("DELETE FROM api_history", [])
            .map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_store() -> ApiStore {
        let conn = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        ApiStore::new(conn).unwrap()
    }

    #[test]
    fn collection_crud() {
        let s = mem_store();
        let c = Collection::new("用户服务".into(), "".into(), None);
        s.insert_collection(&c).unwrap();
        assert_eq!(s.list_collections().unwrap().len(), 1);
        s.delete_collection(&c.id).unwrap();
        assert!(s.list_collections().unwrap().is_empty());
    }

    #[test]
    fn request_crud_and_config_roundtrip() {
        let s = mem_store();
        let mut req = SavedRequest::new("col".into(), None, "登录".into(), "POST".into(), "{{baseUrl}}/login".into(), RequestConfig::default());
        req.config.params.push(KeyValue { key: "page".into(), value: "1".into(), description: "".into(), enabled: true });
        s.insert_request(&req).unwrap();
        let got = s.get_request(&req.id).unwrap().unwrap();
        assert_eq!(got.config.params.len(), 1);
        assert_eq!(got.url, "{{baseUrl}}/login");
    }

    #[test]
    fn variable_unique_scope() {
        let s = mem_store();
        let v = Variable::new(&VarScope::Global, "", "token".into(), "abc".into(), true);
        s.insert_variable(&v).unwrap();
        assert!(s.insert_variable(&v).is_err(), "同作用域重复变量应被唯一索引拒绝");
    }

    #[test]
    fn environment_activation_is_exclusive() {
        let s = mem_store();
        let a = Environment::new("Local".into(), "".into());
        let b = Environment::new("Prod".into(), "".into());
        s.insert_environment(&a).unwrap();
        s.insert_environment(&b).unwrap();
        s.activate_environment(&a.id).unwrap();
        s.activate_environment(&b.id).unwrap();
        let list = s.list_environments().unwrap();
        assert_eq!(list.iter().filter(|e| e.is_active).count(), 1);
        assert!(list.iter().find(|e| e.id == b.id).unwrap().is_active);
    }

    #[test]
    fn history_keeps_only_newest() {
        let s = mem_store();
        for i in 0..5 {
            let h = HistoryEntry {
                id: uuid::Uuid::new_v4().to_string(), request_id: "".into(), name: "".into(),
                method: "GET".into(), url: "http://x".into(), status_code: 200, status_text: "OK".into(),
                duration_ms: i, response_size: 0, success: true, error_message: "".into(),
                request_snapshot: "{}".into(), response_preview: "".into(), created_at: i,
            };
            s.insert_history(&h, 2).unwrap();
        }
        assert_eq!(s.list_history(100).unwrap().len(), 2);
    }
}
