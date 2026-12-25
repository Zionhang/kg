//! Shared application state and the few commands still owned by this module.
//!
//! Content-facing commands live in `live`; this file only keeps the learner
//! note / daily-target helpers plus app bootstrap and the always-active
//! license endpoint.

use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::State;

/// Windows 下以无窗口方式拉起子进程；其它平台保持原样。
pub trait CommandNoWindow {
    fn hide_window(&mut self) -> &mut Self;
}

impl CommandNoWindow for std::process::Command {
    #[cfg(windows)]
    fn hide_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }

    #[cfg(not(windows))]
    fn hide_window(&mut self) -> &mut Self {
        self
    }
}

pub struct AppState {
    pub user_db: Mutex<rusqlite::Connection>,
    pub vault: std::sync::Arc<crate::vault_index::VaultState>,
    pub data_dir: std::path::PathBuf,
    /// 安装包自带的资源目录（含 OpenClaw 运行时），开发态为 None
    pub resource_dir: Option<std::path::PathBuf>,
    /// Obsidian 伴侣管道服务
    pub companion: crate::companion::Companion,
}

#[tauri::command]
pub fn user_save_note(
    question_id: String,
    note_markdown: String,
    state: State<'_, AppState>,
) -> Value {
    let conn = state.user_db.lock().unwrap();
    let now = chrono::Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO user_notes (question_id, note_markdown, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(question_id) DO UPDATE SET note_markdown = ?2, updated_at = ?3",
        rusqlite::params![question_id, note_markdown, now],
    );
    json!({"saved": true})
}

#[tauri::command]
pub fn user_set_daily_target(target: u32, state: State<'_, AppState>) -> Value {
    let conn = state.user_db.lock().unwrap();
    let now = chrono::Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES ('daily_target', ?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = ?1, updated_at = ?2",
        rusqlite::params![target.to_string(), now],
    );
    json!({"daily_target": target})
}

#[tauri::command]
pub fn app_bootstrap(state: State<'_, AppState>) -> Value {
    let version = env!("CARGO_PKG_VERSION");
    json!({
        "appVersion": version,
        "version": version,
        "vaultStartup": crate::live::startup_snapshot(&state),
        "vault": state.vault.meta_value(),
        "dashboard": crate::live::dashboard_json(&state),
        "environment": crate::live::environment_json(&state),
    })
}

#[tauri::command]
pub fn license_status(state: State<'_, AppState>) -> Value {
    crate::license_runtime::status(&state.data_dir)
}

#[tauri::command]
pub fn license_activate(activation_code: String, state: State<'_, AppState>) -> Value {
    crate::license_runtime::activate(&state.data_dir, &activation_code)
}
