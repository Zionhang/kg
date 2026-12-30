pub mod akvault;
#[cfg(target_os = "android")]
mod android_import;
mod commands;
// Obsidian 伴侣通道基于 Windows 命名管道，只有 Windows 桌面编译完整实现；
// 移动端与 macOS 复用同名占位实现（接口一致，统一返回「暂不支持」）。
#[cfg(all(desktop, windows))]
mod companion;
#[cfg(any(mobile, all(desktop, not(windows))))]
mod companion_mobile;
#[cfg(any(mobile, all(desktop, not(windows))))]
use companion_mobile as companion;
mod db;
pub mod licensecloud;
mod license_runtime;
mod live;
mod patterns;
pub mod pdf_stamp;
mod platform;
mod vault_index;

use commands::AppState;
use std::sync::Mutex;
use tauri::Manager;
use vault_index::VaultState;

fn resolve_vault_path(conn: &rusqlite::Connection) -> Option<std::path::PathBuf> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'current_vault_path'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok();
    if let Some(s) = stored {
        let p = std::path::PathBuf::from(s);
        if p.exists() {
            return Some(p);
        }
    }
    let default = std::path::PathBuf::from(r"F:\obsidian真题脑库");
    if default.exists() {
        return Some(default);
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            // 客户端版本号以 tauri.conf.json 为准，供版本门禁与登录前预检上报
            licensecloud::set_client_version(&app.package_info().version.to_string());
            let data_dir = db::app_data_dir(app.handle());
            // 题库密钥目录：只能由授权服务下发后写入，客户端不内置密钥
            akvault::set_key_dir(data_dir.join("vault-keys"));
            let db_path = data_dir.join("user.sqlite");
            let conn = db::init_user_db(&db_path)
                .expect("Failed to initialize user database");

            let now = chrono::Utc::now().to_rfc3339();
            let _ = conn.execute(
                "INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES ('daily_target', '30', ?1)",
                rusqlite::params![now],
            );
            let _ = conn.execute(
                "INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES ('theme', 'light', ?1)",
                rusqlite::params![now],
            );

            #[allow(unused_mut)]
            let mut vault_path = resolve_vault_path(&conn);
            let vault = VaultState::new(data_dir.clone());

            // Android PoC：应用私有目录下的预置分片包优先打开。
            // 移动端没有文件系统绝对路径的概念（SAF 返回 content://），
            // 先用 adb 推包到 files/poc.akvault 验证解密、索引与做题。
            #[cfg(target_os = "android")]
            {
                // 没有导入过其他题库时，用 APK 内置的示例分片兜底
                if vault_path.is_none() {
                    let poc = data_dir.join("poc.akvault");
                    if poc.exists() {
                        vault_path = Some(poc);
                    }
                }
            }

            // 上次运行留下的监听端口已失效，启动时把运行状态复位
            let _ = conn.execute(
                "UPDATE runtime_state SET running = 0, healthy = 0, gateway_port = NULL",
                [],
            );

            let resource_dir = app.path().resource_dir().ok().filter(|p| p.exists());

            let gate_data_dir = data_dir.clone();
            app.manage(AppState {
                user_db: Mutex::new(conn),
                vault: vault.clone(),
                data_dir,
                resource_dir,
                companion: companion::Companion::new(),
            });

            // 应用启动即拉起飞书网关（已绑定且运行时就绪时），保证机器人随时可回复
            #[cfg(desktop)]
            {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    let state = app_handle.state::<AppState>();
                    // 先把伴侣知识库登记到 Obsidian 的 vault 列表，
                    // 这样即便 Obsidian 之后才启动也能识别邀请 URL。
                    companion::ensure_obsidian_vault_registered(&companion::companion_vault_dir());
                    live::prepare_openclaw_runtime(&state);
                    live::ensure_feishu_gateway(&state);
                });

                // 看护线程：应用运行期间每分钟确认一次飞书网关仍在运行，
                // 异常退出（崩溃、被旧进程占据 state 目录等）后自动重新拉起。
                let watchdog_handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(60));
                    let state = watchdog_handle.state::<AppState>();
                    live::ensure_feishu_gateway(&state);
                    live::auto_verify_feishu(&state);
                });
            }

            // 题库门禁：必须「卡密授权有效 + 题库密钥已下发」才打开题库。
            // 没有有效卡密的客户端拿不到内容密钥，也就解密不了题库。
            if let Some(path) = vault_path {
                let gated_vault = vault.clone();
                std::thread::spawn(move || {
                    match crate::license_runtime::await_vault_ready(&gate_data_dir, &path) {
                        Ok(pkg) => {
                            // 前端在启动期也可能已触发打开，避免重复建索引
                            let snap = gated_vault.snapshot();
                            let health = snap["health"].as_str().unwrap_or("");
                            if !matches!(health, "indexing" | "ready" | "warning") {
                                vault_index::begin_open(gated_vault, pkg);
                            }
                        }
                        Err(e) => {
                            log::warn!("题库未打开：{e}");
                            gated_vault.mark_error("题库连接失败", &e);
                        }
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // vault / practice
            live::vault_startup_begin,
            live::vault_startup_status,
            live::vault_open_begin,
            live::vault_open,
            live::vault_import_package,
            live::vault_validate,
            live::vault_rebuild_index,
            live::vault_list_installed,
            live::vault_switch_version,
            live::vault_rollback,
            live::vault_search_questions,
            live::adaptive_practice_create,
            live::vault_get_question,
            live::vault_get_question_summaries,
            live::vault_find_similar_questions,
            live::vault_get_asset_data_url,
            live::vault_get_material,
            live::vault_list_papers,
            live::vault_get_paper,
            live::vault_list_knowledge_points,
            live::vault_get_knowledge_point,
            live::vault_list_knowledge_cards,
            live::vault_get_knowledge_card,
            live::vault_pattern_center_overview,
            live::vault_list_patterns,
            live::vault_get_pattern,
            live::vault_list_pattern_relations,
            live::vault_shenlun_solution_overview,
            live::vault_list_shenlun_training_modules,
            live::vault_get_shenlun_training_module,
            // user
            live::user_record_attempt,
            live::user_record_attempt_cause,
            live::user_review_feedback,
            live::user_due_review_questions,
            live::user_review_overview,
            live::user_question_state,
            live::user_toggle_favorite,
            live::user_toggle_knowledge_favorite,
            live::user_list_favorite_questions,
            live::user_list_knowledge_favorites,
            live::user_list_curriculum_study,
            live::user_update_curriculum_study,
            live::user_practice_history,
            live::user_practice_history_wrong_questions,
            live::user_learning_profile,
            live::user_learning_report,
            live::user_export_learning_report,
            live::user_backup,
            live::user_restore,
            live::user_reset,
            commands::user_save_note,
            commands::user_set_daily_target,
            // learning
            live::learning_session_save,
            live::learning_session_resume,
            live::learning_session_complete,
            live::learning_session_abandon_unavailable,
            live::learning_plan_preview,
            live::learning_plan_apply,
            live::learning_plan_active,
            live::learning_plan_cancel,
            live::learning_plan_complete_reading,
            // exam
            live::exam_create,
            live::exam_resume,
            live::exam_resume_active,
            live::exam_save_answer,
            live::exam_finish,
            live::exam_history,
            // constructed response
            live::constructed_response_get_attempt,
            live::constructed_response_save_draft,
            live::constructed_response_submit,
            live::constructed_response_evaluate,
            // environment / diagnostics
            live::environment_status,
            live::environment_action,
            live::diagnostics_export,
            // qna / ai
            live::qna_task_active,
            live::qna_conversation_history,
            live::qna_conversation_append,
            live::qna_conversation_clear,
            live::ai_ask,
            live::ai_diagnose_learning,
            live::ai_generate_training,
            live::ai_record_training_attempt,
            live::ai_discover_models,
            live::ai_test_model,
            live::ai_configure_model,
            live::ai_clear_credential,
            live::ai_list_providers,
            live::teacher_browser_open,
            // feishu
            live::feishu_binding_status,
            live::feishu_binding_start,
            live::feishu_binding_cancel,
            live::feishu_binding_health,
            live::feishu_connection_set_active,
            live::feishu_connection_remove,
            // obsidian
            live::obsidian_project_status,
            live::obsidian_config_backup,
            live::obsidian_config_restore,
            live::obsidian_enable_safe_mode,
            live::obsidian_companion_start,
            live::obsidian_companion_status,
            live::obsidian_companion_stop,
            live::obsidian_open,
            // teacher / app / license
            live::teacher_skill_catalog,
            commands::app_bootstrap,
            live::app_check_update,
            live::app_install_update,
            commands::license_status,
            commands::license_activate,
            live::user_question_organization,
            live::user_save_question_organization,
            live::user_list_question_organizations,
            live::user_organized_questions,
            live::user_export_question_organizations,
            // 训练卷 PDF 导出
            live::practice_export_default_dir,
            live::practice_export_pdf,
            live::practice_reveal_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running application");
}
