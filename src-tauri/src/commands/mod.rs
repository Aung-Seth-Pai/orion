//! Backend IPC command facade.
//!
//! Re-exports every `#[tauri::command]` and its connection-level contract core
//! from six cohesive domain modules (`workspaces`, `resources`, `scripts`,
//! `search`, `timers`, `backup`) so `lib.rs` and integration tests interact
//! with a single stable surface regardless of internal layout.

mod backup;
mod packs;
mod resources;
mod scripts;
mod search;
mod timers;
mod workspaces;

pub use backup::*;
pub use packs::*;
pub use resources::*;
pub use scripts::*;
pub use search::*;
pub use timers::*;
pub use workspaces::*;

use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::types::{ToSql, ToSqlOutput};
use tauri::{AppHandle, Manager};

use crate::models::PlatformInfo;
use crate::platform;

use search::{
    build_like_pattern, delete_vectors, model_root_dir, resource_index_text, spawn_index_item,
    spawn_index_items, INDEX_SCRIPT, INDEX_WORKSPACE, MAX_QUERY_CHARS,
};

enum SqlValue {
    Text(String),
    Int(i64),
    Null,
}

impl ToSql for SqlValue {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        match self {
            SqlValue::Text(s) => s.to_sql(),
            SqlValue::Int(i) => i.to_sql(),
            SqlValue::Null => Option::<String>::None.to_sql(),
        }
    }
}

fn lock_db(
    db: &Arc<Mutex<rusqlite::Connection>>,
) -> Result<MutexGuard<'_, rusqlite::Connection>, String> {
    db.lock().map_err(|_| "database mutex poisoned".to_string())
}

#[tauri::command]
pub async fn open_log_folder(app: AppHandle) -> Result<(), String> {
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|e| format!("failed to resolve log directory: {e}"))?;

    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create log directory: {e}"))?;

    platform::reveal_path(&dir)
}

/// Reports what this platform can do, for a frontend that must not guess.
///
/// Synchronous work, but kept a command rather than baked into the bundle so a
/// single build of the frontend is correct on either platform.
#[tauri::command]
pub fn get_platform_info() -> PlatformInfo {
    let own = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect();
    PlatformInfo {
        os: platform::OS.to_string(),
        runnable_script_types: own(platform::RUNNABLE_SCRIPT_TYPES),
        all_script_types: own(platform::ALL_SCRIPT_TYPES),
        browsers: own(platform::PREFERRED_APPS),
        terminal_label: platform::TERMINAL_LABEL.to_string(),
        file_manager_label: platform::FILE_MANAGER_LABEL.to_string(),
        path_separator: platform::PATH_SEPARATOR.to_string(),
        default_shortcut: platform::DEFAULT_SPOTLIGHT_SHORTCUT.to_string(),
    }
}
