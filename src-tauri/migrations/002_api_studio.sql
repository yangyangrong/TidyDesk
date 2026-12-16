-- API Studio 数据表（V1.0）
-- 统一使用 api_ 前缀，与任务中心的表隔离；同一 SQLite 文件、同一连接上执行。

CREATE TABLE IF NOT EXISTS api_collection (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    parent_id   TEXT,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_collection_parent ON api_collection(parent_id, sort_order);

CREATE TABLE IF NOT EXISTS api_folder (
    id           TEXT PRIMARY KEY NOT NULL,
    collection_id TEXT NOT NULL,
    parent_id     TEXT,
    name          TEXT NOT NULL,
    sort_order    INTEGER NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_folder_collection ON api_folder(collection_id, parent_id, sort_order);

CREATE TABLE IF NOT EXISTS api_request (
    id             TEXT PRIMARY KEY NOT NULL,
    collection_id  TEXT NOT NULL,
    folder_id      TEXT,
    name           TEXT NOT NULL,
    method         TEXT NOT NULL DEFAULT 'GET',
    url            TEXT NOT NULL DEFAULT '',
    request_config TEXT NOT NULL DEFAULT '{}',
    sort_order     INTEGER NOT NULL DEFAULT 0,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_request_collection ON api_request(collection_id, folder_id, sort_order);
CREATE INDEX IF NOT EXISTS idx_api_request_name ON api_request(name);

CREATE TABLE IF NOT EXISTS api_environment (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_active   INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS api_variable (
    id         TEXT PRIMARY KEY NOT NULL,
    scope_type TEXT NOT NULL,           -- global | collection | environment | local
    scope_id   TEXT NOT NULL DEFAULT '', -- 作用域 ID；global 用空串
    key        TEXT NOT NULL,
    value      TEXT NOT NULL DEFAULT '',
    is_secret  INTEGER NOT NULL DEFAULT 0,
    enabled    INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_variable_scope ON api_variable(scope_type, scope_id, key);
-- 同一作用域内变量名唯一，避免替换歧义。
CREATE UNIQUE INDEX IF NOT EXISTS idx_api_variable_unique ON api_variable(scope_type, scope_id, key);

CREATE TABLE IF NOT EXISTS api_history (
    id            TEXT PRIMARY KEY NOT NULL,
    request_id    TEXT NOT NULL DEFAULT '', -- 关联的请求配置 ID（可能已被删除）
    name          TEXT NOT NULL DEFAULT '',
    method        TEXT NOT NULL,
    url           TEXT NOT NULL,
    status_code   INTEGER NOT NULL DEFAULT 0,
    status_text   TEXT NOT NULL DEFAULT '',
    duration_ms   INTEGER NOT NULL DEFAULT 0,
    response_size INTEGER NOT NULL DEFAULT 0,
    success       INTEGER NOT NULL DEFAULT 0,
    error_message TEXT NOT NULL DEFAULT '',
    -- 请求快照与响应正文摘要：用于「从历史恢复请求」和查看详情。
    -- 默认不永久保存完整响应正文，由写入侧截断控制体积。
    request_snapshot  TEXT NOT NULL DEFAULT '{}',
    response_preview  TEXT NOT NULL DEFAULT '',
    created_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_history_created ON api_history(created_at DESC);
