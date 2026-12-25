//! 移动端 / macOS 下的 Obsidian 伴侣占位实现。
//!
//! 伴侣通道基于 Windows 命名管道与 Obsidian 桌面客户端，这些平台没有对应能力，
//! 这里只保留与桌面版一致的调用接口，统一返回「暂不支持」。

use crate::vault_index::VaultState;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Companion;

impl Companion {
    pub fn new() -> Self {
        Self
    }

    pub fn status_json(&self) -> Value {
        json!({
            "running": false,
            "connected": false,
            "phase": "idle",
            "message": "当前平台暂不支持 Obsidian 伴侣通道，可直接在应用内做题。",
        })
    }

    pub fn stop(&self) -> Value {
        self.status_json()
    }

    pub fn start(&self, _vault: Arc<VaultState>, _exe: Option<PathBuf>) -> Value {
        self.status_json()
    }
}

pub fn companion_vault_dir() -> PathBuf {
    std::env::temp_dir().join("akaogong-companion-vault")
}

pub fn ensure_obsidian_vault_registered(_dir: &std::path::Path) {}
