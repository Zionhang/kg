use rusqlite::Connection;
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Initialize the user database with all 21 tables.
/// This replaces the original license-gated initialization.
pub fn init_user_db(db_path: &Path) -> Result<Connection, DbError> {
    let conn = Connection::open(db_path)?;

    // Enable WAL mode for concurrent read/write
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    // Wait up to 5s instead of failing instantly when another process
    // (e.g. the official app sharing this DB) holds the write lock.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;

    conn.execute_batch(SCHEMA_SQL)?;
    // 旧库补列：feishu_connections 增加设备授权凭据列（列已存在时忽略报错）
    for col in ["app_id", "client_secret", "open_id"] {
        let _ = conn.execute(
            &format!("ALTER TABLE feishu_connections ADD COLUMN {col} TEXT NOT NULL DEFAULT ''"),
            [],
        );
    }
    log::info!("Database initialized at {}", db_path.display());

    Ok(conn)
}

const SCHEMA_SQL: &str = r#"
-- ============================================================
-- user.sqlite — 21 tables
-- ============================================================

-- 做题记录
CREATE TABLE IF NOT EXISTS attempts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    question_id TEXT NOT NULL,
    content_version TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    selected_answer_json TEXT NOT NULL,
    is_correct INTEGER NOT NULL CHECK (is_correct IN (0, 1)),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    mode TEXT NOT NULL,
    created_at TEXT NOT NULL,
    cause_tag TEXT CHECK (cause_tag IS NULL OR cause_tag IN
        ('knowledge_gap', 'concept_confusion', 'misread', 'time_pressure', 'guessed', 'unknown'))
);
CREATE INDEX IF NOT EXISTS idx_attempts_question ON attempts(question_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_attempts_created ON attempts(created_at DESC);

-- SM-2 间隔重复
CREATE TABLE IF NOT EXISTS review_feedback (
    attempt_id INTEGER PRIMARY KEY REFERENCES attempts(id),
    rating TEXT NOT NULL CHECK (rating IN ('forgot', 'hard', 'normal', 'easy')),
    created_at TEXT NOT NULL
);

-- 错题本
CREATE TABLE IF NOT EXISTS wrong_questions (
    question_id TEXT PRIMARY KEY,
    wrong_count INTEGER NOT NULL DEFAULT 0,
    correct_streak INTEGER NOT NULL DEFAULT 0,
    next_review_at TEXT NOT NULL,
    last_attempt_at TEXT NOT NULL,
    mastered INTEGER NOT NULL DEFAULT 0 CHECK (mastered IN (0, 1))
);
CREATE INDEX IF NOT EXISTS idx_wrong_due ON wrong_questions(mastered, next_review_at);

-- 收藏
CREATE TABLE IF NOT EXISTS favorites (
    question_id TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS knowledge_favorites (
    knowledge_card_id TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

-- 知识页学习记录（收藏 / 薄弱 / 已复习）
CREATE TABLE IF NOT EXISTS curriculum_study (
    node_id TEXT PRIMARY KEY,
    favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1)),
    weak INTEGER NOT NULL DEFAULT 0 CHECK (weak IN (0, 1)),
    favorite_map_node_id TEXT,
    weak_map_node_id TEXT,
    last_map_node_id TEXT,
    last_visited_at TEXT,
    favorite_at TEXT,
    due_at TEXT,
    reviewed_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_curriculum_due ON curriculum_study(weak, due_at);

-- AI 模型配置
CREATE TABLE IF NOT EXISTS ai_config (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    provider TEXT,
    model TEXT,
    base_url TEXT,
    api_key TEXT,
    region TEXT,
    protocol TEXT,
    healthy INTEGER NOT NULL DEFAULT 0,
    last_verified_at TEXT,
    updated_at TEXT NOT NULL
);

-- 运行时（OpenClaw / Obsidian）托管状态
CREATE TABLE IF NOT EXISTS runtime_state (
    runtime TEXT PRIMARY KEY,
    installed INTEGER NOT NULL DEFAULT 0,
    version TEXT,
    running INTEGER NOT NULL DEFAULT 0,
    healthy INTEGER NOT NULL DEFAULT 0,
    model_configured INTEGER NOT NULL DEFAULT 0,
    workspace_ready INTEGER NOT NULL DEFAULT 0,
    knowledge_base_connected INTEGER NOT NULL DEFAULT 0,
    gateway_port INTEGER,
    updated_at TEXT NOT NULL
);

-- 飞书绑定连接
CREATE TABLE IF NOT EXISTS feishu_connections (
    id TEXT PRIMARY KEY,
    app_name TEXT NOT NULL,
    app_id_masked TEXT NOT NULL,
    tenant_brand TEXT NOT NULL DEFAULT 'feishu',
    configured_at TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 0,
    message_verified INTEGER NOT NULL DEFAULT 0,
    -- 设备授权回传的完整凭据（发布版同步到 Windows 凭据管理器）
    app_id TEXT NOT NULL DEFAULT '',
    client_secret TEXT NOT NULL DEFAULT '',
    open_id TEXT NOT NULL DEFAULT ''
);

-- 复习任务
CREATE TABLE IF NOT EXISTS review_tasks (
    id TEXT PRIMARY KEY,
    question_id TEXT NOT NULL,
    due_at TEXT NOT NULL,
    completed_at TEXT,
    created_at TEXT NOT NULL
);

-- 会话
CREATE TABLE IF NOT EXISTS sessions (
    session_id TEXT PRIMARY KEY,
    mode TEXT NOT NULL,
    state_json TEXT NOT NULL,
    started_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS session_invalidations (
    session_id TEXT PRIMARY KEY REFERENCES sessions(session_id),
    mode TEXT NOT NULL,
    reason_code TEXT NOT NULL,
    reason_detail TEXT NOT NULL,
    invalidated_at TEXT NOT NULL
);

-- 笔记
CREATE TABLE IF NOT EXISTS user_notes (
    question_id TEXT PRIMARY KEY,
    note_markdown TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 设置
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- AI Q&A 学习信号
CREATE TABLE IF NOT EXISTS qna_learning_signals (
    knowledge_point_id TEXT NOT NULL,
    signal_type TEXT NOT NULL CHECK (signal_type IN
        ('concept_confusion', 'method_gap', 'option_discrimination',
         'time_pressure', 'repeated_error', 'knowledge_question')),
    evidence_count INTEGER NOT NULL CHECK (evidence_count >= 1),
    evidence_question_ids_json TEXT NOT NULL,
    first_seen_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    PRIMARY KEY (knowledge_point_id, signal_type)
);

CREATE TABLE IF NOT EXISTS qna_learning_signal_sessions (
    session_id TEXT NOT NULL,
    knowledge_point_id TEXT NOT NULL,
    signal_type TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (session_id, knowledge_point_id, signal_type)
);

-- Q&A 聊天
CREATE TABLE IF NOT EXISTS qna_chat_messages (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_key TEXT NOT NULL,
    message_id TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content TEXT NOT NULL,
    response_json TEXT,
    created_at TEXT NOT NULL
);

-- 学习计划
CREATE TABLE IF NOT EXISTS learning_plans (
    id TEXT PRIMARY KEY,
    profile_version TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active', 'completed', 'cancelled', 'expired')),
    duration_days INTEGER NOT NULL CHECK (duration_days BETWEEN 1 AND 30),
    daily_question_limit INTEGER NOT NULL CHECK (daily_question_limit BETWEEN 1 AND 50),
    focus_knowledge_point_ids_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    target_end_at TEXT NOT NULL,
    completed_at TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_learning_plans_single_active
    ON learning_plans(status) WHERE status = 'active';

CREATE TABLE IF NOT EXISTS learning_plan_items (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL REFERENCES learning_plans(id) ON DELETE CASCADE,
    knowledge_point_id TEXT NOT NULL,
    item_type TEXT NOT NULL CHECK (item_type IN
        ('read_knowledge', 'official_practice', 'official_review', 'ai_variant')),
    question_ids_json TEXT NOT NULL,
    target_count INTEGER NOT NULL CHECK (target_count BETWEEN 1 AND 50),
    completed_count INTEGER NOT NULL DEFAULT 0 CHECK (completed_count >= 0),
    due_at TEXT NOT NULL,
    required INTEGER NOT NULL CHECK (required IN (0, 1)),
    status TEXT NOT NULL CHECK (status IN ('pending', 'in_progress', 'completed', 'skipped', 'invalid')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS learning_plan_item_completions (
    plan_item_id TEXT NOT NULL REFERENCES learning_plan_items(id) ON DELETE CASCADE,
    question_id TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('official', 'ai')),
    completed_at TEXT NOT NULL,
    PRIMARY KEY (plan_item_id, question_id, source)
);

-- AI 训练
CREATE TABLE IF NOT EXISTS ai_training_attempts (
    session_id TEXT NOT NULL,
    question_hash TEXT NOT NULL,
    knowledge_point_id TEXT NOT NULL,
    source_question_ids_json TEXT NOT NULL,
    is_correct INTEGER NOT NULL CHECK (is_correct IN (0, 1)),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    plan_item_id TEXT NOT NULL REFERENCES learning_plan_items(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    PRIMARY KEY (session_id, question_hash)
);

-- 主观题
CREATE TABLE IF NOT EXISTS constructed_attempts (
    session_id TEXT NOT NULL,
    question_id TEXT NOT NULL,
    content_version TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    response_text TEXT NOT NULL,
    character_count INTEGER NOT NULL CHECK (character_count >= 0),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    status TEXT NOT NULL CHECK (status IN ('draft', 'submitted')),
    ai_feedback_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    submitted_at TEXT,
    PRIMARY KEY (session_id, question_id)
);

-- 题目整理：我的分类 / 个人标签
CREATE TABLE IF NOT EXISTS question_organizations (
    vault_id TEXT NOT NULL,
    question_id TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT '',
    tags_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (vault_id, question_id)
);

CREATE INDEX IF NOT EXISTS idx_question_orgs_updated
    ON question_organizations(vault_id, updated_at DESC);
"#;

/// Get the app data directory for storing databases.
/// On Windows this is typically %APPDATA%/<app_name>
pub fn app_data_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    dir
}
