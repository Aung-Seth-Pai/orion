//! Backend IPC command facade.
//!
//! Re-exports every `#[tauri::command]` and its connection-level contract core
//! so `lib.rs` and integration tests interact with a single stable surface
//! regardless of how commands are partitioned internally.
//!
//! COMPROMISE(007): This facade temporarily holds both re-exports of extracted
//! domain modules (`workspaces`, `resources`, `scripts`, `search`) and the
//! remaining unmoved legacy commands until all six domain modules are extracted
//! (tracked in `issues/compromises.md`, resolved by issue 011).

mod resources;
mod scripts;
mod search;
mod workspaces;

pub use resources::*;
pub use scripts::*;
pub use search::*;
pub use workspaces::*;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::params;
use rusqlite::types::{ToSql, ToSqlOutput};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tokio::task::spawn_blocking;

use crate::crypto;
use crate::db::Db;
use crate::models::{
    AutomationScript, BackupInfo, BackupPayload, EnvVar, ImportSummary, NewTimerLog, PlatformInfo,
    Resource, Task, TimerLog, Workspace,
};
use crate::platform;

use resources::{row_to_resource, RESOURCE_COLUMNS};
use scripts::{row_to_script, SCRIPT_COLUMNS};
use search::{
    build_like_pattern, clear_vector_index, delete_vectors, model_root_dir, resource_index_text,
    spawn_index_item, INDEX_SCRIPT, INDEX_WORKSPACE, MAX_QUERY_CHARS,
};
use workspaces::{row_to_task, row_to_workspace, COLUMNS};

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

const VALID_SESSION_TYPES: &[&str] = &["stopwatch", "pomodoro"];

fn lock_db(
    db: &Arc<Mutex<rusqlite::Connection>>,
) -> Result<MutexGuard<'_, rusqlite::Connection>, String> {
    db.lock().map_err(|_| "database mutex poisoned".to_string())
}

// --- Global shortcut -------------------------------------------------------

/// The stored spotlight accelerator, or the default when nothing is stored.
/// Used at startup and as the rollback target when a new one cannot be
/// registered. Pinned by `tests/commands_contract.rs`; keep re-exported from
/// `commands`.
pub fn stored_spotlight_shortcut(conn: &rusqlite::Connection) -> String {
    use rusqlite::OptionalExtension;

    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![crate::tray::SPOTLIGHT_SHORTCUT_KEY],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
    .unwrap_or_else(|| crate::tray::DEFAULT_SPOTLIGHT_SHORTCUT.to_string())
}

/// Changes the shortcut that summons the Spotlight window.
///
/// Registration is attempted before anything is persisted, and the previous
/// accelerator is put back if it fails — otherwise a combination already owned
/// by another application would be saved and leave the user with no working
/// shortcut, and no obvious way to discover why.
#[tauri::command]
pub async fn set_spotlight_shortcut(
    app: AppHandle,
    db: State<'_, Db>,
    accelerator: String,
) -> Result<(), String> {
    let accelerator = accelerator.trim().to_string();
    if accelerator.is_empty() {
        return Err("Shortcut cannot be empty".into());
    }
    if accelerator.len() > 64 {
        return Err("Shortcut is too long".into());
    }

    let conn = db.0.clone();
    let previous = {
        let read = conn.clone();
        spawn_blocking(move || {
            let guard = lock_db(&read)?;
            Ok::<String, String>(stored_spotlight_shortcut(&guard))
        })
        .await
        .map_err(|e| format!("background task failed: {e}"))??
    };

    if let Err(e) = crate::tray::apply_spotlight_shortcut(&app, &accelerator) {
        // Put the working shortcut back so the app is not left with none.
        if let Err(restore) = crate::tray::apply_spotlight_shortcut(&app, &previous) {
            log::error!("Failed to restore the previous shortcut '{previous}': {restore}");
        }
        return Err(e);
    }

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        guard
            .execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![crate::tray::SPOTLIGHT_SHORTCUT_KEY, accelerator],
            )
            .map_err(|e| format!("failed to save the shortcut: {e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`log_timer_session`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn log_timer_session_in_conn(
    conn: &rusqlite::Connection,
    input: NewTimerLog,
) -> Result<TimerLog, String> {
    if input.duration_seconds <= 0 {
        return Err("Timer duration must be positive".into());
    }
    if input.duration_seconds > 86_400 {
        return Err("Timer duration exceeds 24 hours".into());
    }
    let session_type = input.session_type.trim().to_lowercase();
    if !VALID_SESSION_TYPES.contains(&session_type.as_str()) {
        return Err(format!(
            "Invalid session type '{session_type}' (expected 'stopwatch' or 'pomodoro')"
        ));
    }

    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO timer_logs (id, workspace_id, duration_seconds, session_type, started_at)
         VALUES (?1, ?2, ?3, ?4, datetime('now', '-' || ?5 || ' seconds'))",
        params![
            id,
            input.workspace_id,
            input.duration_seconds,
            session_type,
            input.duration_seconds
        ],
    )
    .map_err(|e| {
        if e.to_string().contains("FOREIGN KEY constraint failed") {
            "Workspace does not exist".to_string()
        } else {
            format!("failed to insert timer log: {e}")
        }
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, duration_seconds, session_type, started_at, ended_at
             FROM timer_logs WHERE id = ?1",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], |row| {
        Ok(TimerLog {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            duration_seconds: row.get(2)?,
            session_type: row.get(3)?,
            started_at: row.get(4)?,
            ended_at: row.get(5)?,
        })
    })
    .map_err(|e| format!("failed to read back timer log: {e}"))
}

#[tauri::command]
pub async fn log_timer_session(db: State<'_, Db>, input: NewTimerLog) -> Result<TimerLog, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        log_timer_session_in_conn(&guard, input)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Sums the sessions a workspace has logged since its reset marker.
///
/// `timer_logs.started_at` is a UTC datetime string while `timer_reset_at` is
/// unix seconds, so the timestamp is converted before comparing — SQLite would
/// otherwise sort every TEXT value above every INTEGER and count all sessions.
///
/// Sessions are attributed by when they *started*: a session already running
/// when the user resets is excluded in full, not prorated.
const WORKSPACE_TIME_SQL: &str = "
    SELECT COALESCE(SUM(duration_seconds), 0) FROM timer_logs
    WHERE workspace_id = ?1
      AND CAST(strftime('%s', started_at) AS INTEGER) >
          COALESCE((SELECT timer_reset_at FROM workspaces WHERE id = ?1), 0)";

/// Connection-level core behind [`get_workspace_time`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_workspace_time_from_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<i64, String> {
    conn.query_row(WORKSPACE_TIME_SQL, params![workspace_id], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(|e| format!("failed to total workspace time: {e}"))
}

/// Total logged seconds for a workspace since its last "Total time" reset.
#[tauri::command]
pub async fn get_workspace_time(db: State<'_, Db>, workspace_id: String) -> Result<i64, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_workspace_time_from_conn(&guard, &workspace_id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Every workspace's total in one query, keyed by workspace id.
///
/// The sidebar draws a constellation per workspace whose brightness comes from
/// that workspace's accumulated time, so calling `get_workspace_time` once per
/// row would be an N+1 across the whole list on every load.
///
/// The join condition carries each workspace's OWN reset marker, which is what
/// keeps this identical to `WORKSPACE_TIME_SQL` rather than merely similar. It
/// is a LEFT JOIN on purpose: a workspace that has never been timed must come
/// back as zero rather than be absent from the map, because a caller cannot
/// tell a missing key from a missing workspace.
const ALL_WORKSPACE_TIMES_SQL: &str = "
    SELECT w.id, COALESCE(SUM(l.duration_seconds), 0)
    FROM workspaces w
    LEFT JOIN timer_logs l
      ON l.workspace_id = w.id
     AND CAST(strftime('%s', l.started_at) AS INTEGER) >
         COALESCE(w.timer_reset_at, 0)
    GROUP BY w.id";

/// Connection-level core behind [`get_all_workspace_times`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_all_workspace_times_from_conn(
    conn: &rusqlite::Connection,
) -> Result<HashMap<String, i64>, String> {
    let mut stmt = conn
        .prepare(ALL_WORKSPACE_TIMES_SQL)
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| format!("failed to total workspace times: {e}"))?;

    let mut totals = HashMap::new();
    for row in rows {
        let (id, seconds) = row.map_err(|e| format!("failed to read total row: {e}"))?;
        totals.insert(id, seconds);
    }
    Ok(totals)
}

/// Total logged seconds for every workspace, each since its own reset marker.
#[tauri::command]
pub async fn get_all_workspace_times(db: State<'_, Db>) -> Result<HashMap<String, i64>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_all_workspace_times_from_conn(&guard)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`reset_workspace_time`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn reset_workspace_time_in_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<(), String> {
    let rows = conn
        .execute(
            "UPDATE workspaces
             SET timer_reset_at = CAST(strftime('%s', 'now') AS INTEGER)
             WHERE id = ?1",
            params![workspace_id],
        )
        .map_err(|e| format!("failed to reset workspace time: {e}"))?;

    if rows == 0 {
        return Err(format!("Workspace '{workspace_id}' not found"));
    }
    log::info!("Accumulated time reset for workspace '{workspace_id}'");
    Ok(())
}

/// Zeroes a workspace's accumulated time by moving its reset marker to now.
/// The underlying `timer_logs` rows are kept, so history and backups stay intact.
#[tauri::command]
pub async fn reset_workspace_time(db: State<'_, Db>, workspace_id: String) -> Result<(), String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        reset_workspace_time_in_conn(&guard, &workspace_id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

const NOTIFICATION_ICON_PNG: &[u8] = include_bytes!("../../icons/128x128.png");
const NOTIFICATION_ICON_FILE: &str = "notification-icon.png";
const MAX_NOTIFICATION_CHARS: usize = 256;

/// The notification plugin's icon field takes an absolute file path, not a
/// bundle identifier, and the bundled `icons/` directory is not shipped as a
/// runtime resource. The app icon is therefore embedded at compile time and
/// extracted once into the app data directory so a stable path always exists.
fn notification_icon_path(app: &AppHandle) -> Option<String> {
    let dir = app.path().app_data_dir().ok()?;
    let path = dir.join(NOTIFICATION_ICON_FILE);

    if !path.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        if let Err(e) = std::fs::write(&path, NOTIFICATION_ICON_PNG) {
            log::warn!("failed to extract notification icon: {e}");
            return None;
        }
    }
    Some(path.to_string_lossy().into_owned())
}

/// Fires a native toast for a finished timer session.
///
/// Runs in Rust rather than through the JS plugin so the notification can
/// carry an explicit icon path — Windows tends to drop banners that reference
/// no icon at all.
#[tauri::command]
pub async fn notify_timer_complete(
    app: AppHandle,
    title: String,
    body: String,
) -> Result<(), String> {
    if title.len() > MAX_NOTIFICATION_CHARS || body.len() > MAX_NOTIFICATION_CHARS {
        return Err("Notification text is too long".into());
    }

    let mut builder = app.notification().builder().title(title).body(body);
    if let Some(icon) = notification_icon_path(&app) {
        builder = builder.icon(icon);
    }

    builder.show().map_err(|e| {
        log::error!("Timer notification failed: {e}");
        format!("failed to show notification: {e}")
    })
}

const MAX_SETTING_KEY: usize = 128;
const MAX_SETTING_VALUE: usize = 8192;
/// The ceiling on the backup that actually gets parsed, encrypted or not.
const MAX_IMPORT_BYTES: usize = 33_554_432;
/// The ceiling on the file as it arrives.
///
/// An encrypted backup is larger than its contents: base64 adds a third, and
/// the envelope adds a header. The limit that protects the importer is the one
/// on the decrypted payload above; this one exists only so a hostile file
/// cannot be read into memory in the first place.
const MAX_ENVELOPE_BYTES: usize = 50_331_648;
// Enforced where the two are defined, because getting it wrong is silent: an
// envelope ceiling below the inflated size of a maximal payload would refuse
// backups the importer can handle perfectly well.
const _: () = assert!(MAX_ENVELOPE_BYTES > MAX_IMPORT_BYTES * 4 / 3);
const BACKUP_VERSION: i32 = 1;

/// Connection-level core behind [`get_settings`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_settings_from_conn(
    conn: &rusqlite::Connection,
) -> Result<HashMap<String, String>, String> {
    let mut stmt = conn
        .prepare("SELECT key, value FROM app_settings")
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("failed to query settings: {e}"))?;

    let mut settings = HashMap::new();
    for row in rows {
        let (key, value) = row.map_err(|e| format!("failed to read setting row: {e}"))?;
        settings.insert(key, value);
    }
    Ok(settings)
}

#[tauri::command]
pub async fn get_settings(db: State<'_, Db>) -> Result<HashMap<String, String>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_settings_from_conn(&guard)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level persistence core behind [`update_setting`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn update_setting_in_conn(
    conn: &rusqlite::Connection,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Setting key cannot be empty".into());
    }
    if key.len() > MAX_SETTING_KEY {
        return Err(format!(
            "Setting key is too long (max {MAX_SETTING_KEY} characters)"
        ));
    }
    if value.len() > MAX_SETTING_VALUE {
        return Err(format!(
            "Setting value is too long (max {MAX_SETTING_VALUE} characters)"
        ));
    }

    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| format!("failed to update setting: {e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn update_setting(
    app: AppHandle,
    db: State<'_, Db>,
    key: String,
    value: String,
) -> Result<(), String> {
    let key_for_effects = key.trim().to_string();
    let value_for_effects = value.clone();
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        update_setting_in_conn(&guard, &key, &value)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    // Side effects for keys that control native behaviour.
    if key_for_effects == "launch_on_startup" {
        apply_autostart(&app, value_for_effects == "true")?;
    }
    Ok(())
}

fn apply_autostart(app: &AppHandle, enable: bool) -> Result<(), String> {
    let autostart = app.autolaunch();
    let result = if enable {
        autostart.enable()
    } else {
        match autostart.disable() {
            Ok(()) => Ok(()),
            Err(e) => {
                // Disabling while never registered surfaces as OS Error 2
                // ("The system cannot find the file specified") on Windows.
                // The desired end state is already true, so treat it as success.
                let msg = e.to_string();
                let lower = msg.to_lowercase();
                if lower.contains("os error 2") || lower.contains("cannot find the file") {
                    log::info!("Autostart disable skipped (not currently registered): {msg}");
                    Ok(())
                } else {
                    Err(e)
                }
            }
        }
    };
    result.map_err(|e| {
        log::error!("Autostart toggle failed (enable={enable}): {e}");
        format!(
            "failed to {} autostart: {e}",
            if enable { "enable" } else { "disable" }
        )
    })
}

#[tauri::command]
pub async fn toggle_autostart(app: AppHandle, enable: bool) -> Result<(), String> {
    apply_autostart(&app, enable)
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

/// Exports every user table from `conn` as JSON, encrypted when `password` is
/// supplied. Core implementation behind [`export_all_data`] and pinned by
/// `tests/backup_contract.rs`; keep re-exported from `commands`.
pub fn export_all_data_from_conn(
    conn: &rusqlite::Connection,
    password: Option<&str>,
) -> Result<String, String> {
    let exported_at: String = conn
        .query_row("SELECT datetime('now')", [], |row| row.get(0))
        .map_err(|e| format!("failed to read timestamp: {e}"))?;

    let workspaces = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM workspaces ORDER BY sort_order ASC, name COLLATE NOCASE ASC"
            ))
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], row_to_workspace)
            .map_err(|e| format!("failed to query workspaces: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read workspace row: {e}"))?
    };

    let resources = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {RESOURCE_COLUMNS} FROM resources ORDER BY sort_order ASC, created_at ASC, rowid ASC"
            ))
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], row_to_resource)
            .map_err(|e| format!("failed to query resources: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read resource row: {e}"))?
    };

    let scripts = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {SCRIPT_COLUMNS} FROM automation_scripts ORDER BY sort_order ASC, created_at ASC, rowid ASC"
            ))
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], row_to_script)
            .map_err(|e| format!("failed to query scripts: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read script row: {e}"))?
    };

    let timer_logs = {
        let mut stmt = conn
            .prepare(
                "SELECT id, workspace_id, duration_seconds, session_type, started_at, ended_at
                 FROM timer_logs ORDER BY started_at ASC",
            )
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(TimerLog {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    duration_seconds: row.get(2)?,
                    session_type: row.get(3)?,
                    started_at: row.get(4)?,
                    ended_at: row.get(5)?,
                })
            })
            .map_err(|e| format!("failed to query timer logs: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read timer log row: {e}"))?
    };

    let tasks = {
        let mut stmt = conn
            .prepare(
                "SELECT id, workspace_id, title, is_completed, created_at
                 FROM tasks ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], row_to_task)
            .map_err(|e| format!("failed to query tasks: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read task row: {e}"))?
    };

    let env_vars = {
        let mut stmt = conn
            .prepare(
                "SELECT id, workspace_id, env_key, env_value
                 FROM workspace_env_vars ORDER BY workspace_id ASC, env_key COLLATE NOCASE ASC",
            )
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(EnvVar {
                    id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    env_key: row.get(2)?,
                    env_value: row.get(3)?,
                })
            })
            .map_err(|e| format!("failed to query env vars: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read env var row: {e}"))?
    };

    let payload = BackupPayload {
        version: BACKUP_VERSION + 1,
        exported_at,
        workspaces,
        resources,
        automation_scripts: scripts,
        timer_logs,
        tasks,
        workspace_env_vars: env_vars,
    };

    let json = serde_json::to_string(&payload)
        .map_err(|e| format!("failed to serialize backup: {e}"))?;

    match password {
        Some(pw) => crypto::encrypt_backup(json.as_str(), pw),
        None => Ok(json),
    }
}

/// Exports every user table from `conn` (encrypted when `password` is
/// supplied) and writes the resulting JSON directly to `dest`.
///
/// The JSON is built and encrypted before touching `dest`, so an invalid
/// password or serialization error never creates or overwrites the target file.
pub fn write_backup_to_path(
    conn: &rusqlite::Connection,
    dest: &Path,
    password: Option<&str>,
) -> Result<String, String> {
    let json = export_all_data_from_conn(conn, password)?;
    std::fs::write(dest, json.as_bytes())
        .map_err(|e| format!("failed to write backup file: {e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Opens the native save dialog on the Rust side and writes the exported
/// backup directly to the user-chosen file.
///
/// Returning `None` means the user cancelled the dialog; no database read or
/// Argon2id key derivation happens in that case. Keeping both the save dialog
/// and the file write inside Rust avoids granting the webview wildcard
/// filesystem write permissions (`E9`).
#[tauri::command]
pub async fn export_backup_to_file(
    app: AppHandle,
    db: State<'_, Db>,
    password: Option<String>,
) -> Result<Option<String>, String> {
    let chosen = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut builder = app
            .dialog()
            .file()
            .set_file_name("orion_backup.json")
            .add_filter("JSON backup", &["json"]);
        if let Some(main_window) = app.get_webview_window("main") {
            builder = builder.set_parent(&main_window);
        }
        builder.save_file(move |file_path| {
            let _ = tx.send(file_path);
        });
        rx.await
            .map_err(|_| "save dialog closed unexpectedly".to_string())?
    };

    let Some(file_path) = chosen else {
        return Ok(None);
    };
    let dest = file_path
        .into_path()
        .map_err(|e| format!("invalid backup save path: {e}"))?;

    let conn = db.0.clone();
    let saved_path = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        write_backup_to_path(&guard, &dest, password.as_deref())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    Ok(Some(saved_path))
}

/// Exports everything as JSON, encrypted when a password is given.
///
/// With no password the output is exactly what earlier versions wrote, so a
/// deliberately readable export stays readable and nothing downstream has to
/// know this feature exists.
#[tauri::command]
pub async fn export_all_data(
    db: State<'_, Db>,
    password: Option<String>,
) -> Result<String, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        // Encrypting happens on this thread rather than after the await:
        // deriving the key is half a second of deliberate CPU work, which
        // would otherwise block the async runtime and freeze the window.
        export_all_data_from_conn(&guard, password.as_deref())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Synchronous core behind [`inspect_backup`]; pinned by
/// `tests/backup_contract.rs`. Keep re-exported from `commands`.
pub fn inspect_backup_text(text: &str) -> BackupInfo {
    BackupInfo {
        encrypted: crypto::is_encrypted(text),
    }
}

/// Says whether a chosen file needs a password, so the import dialog can ask
/// for one up front instead of failing and then asking.
///
/// The question is answered here rather than in TypeScript so the envelope
/// format has one definition. The alternative -- attempting the import and
/// matching on the error text -- breaks the moment a message is reworded.
#[tauri::command]
pub async fn inspect_backup(text: String) -> Result<BackupInfo, String> {
    // Recognising the envelope means parsing the JSON, and a plain backup can
    // be tens of megabytes, so it does not happen on the UI's thread.
    spawn_blocking(move || inspect_backup_text(&text))
        .await
        .map_err(|e| format!("background task failed: {e}"))
}

fn insert_workspace(tx: &rusqlite::Transaction, w: &Workspace) -> Result<(), String> {
    tx.execute(
        "INSERT INTO workspaces (id, name, color, icon, sort_order, created_at, timer_reset_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            w.id,
            w.name,
            w.color,
            w.icon,
            w.sort_order,
            w.created_at,
            w.timer_reset_at
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import workspace '{}': {e}", w.name))
}

fn insert_resource(tx: &rusqlite::Transaction, r: &Resource) -> Result<(), String> {
    tx.execute(
        "INSERT INTO resources (
            id, workspace_id, type, title, target_path,
            preferred_app, profile_name, sort_order, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            r.id,
            r.workspace_id,
            r.resource_type,
            r.title,
            r.target_path,
            r.preferred_app,
            r.profile_name,
            r.sort_order,
            r.created_at
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import resource '{}': {e}", r.title))
}

fn insert_script(tx: &rusqlite::Transaction, s: &AutomationScript) -> Result<(), String> {
    tx.execute(
        "INSERT INTO automation_scripts (
            id, workspace_id, title, script_type, script_content, sort_order, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            s.id,
            s.workspace_id,
            s.title,
            s.script_type,
            s.script_content,
            s.sort_order,
            s.created_at
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import script '{}': {e}", s.title))
}

fn insert_timer_log(tx: &rusqlite::Transaction, t: &TimerLog) -> Result<(), String> {
    tx.execute(
        "INSERT INTO timer_logs (
            id, workspace_id, duration_seconds, session_type, started_at, ended_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            t.id,
            t.workspace_id,
            t.duration_seconds,
            t.session_type,
            t.started_at,
            t.ended_at
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import timer entry: {e}"))
}

fn insert_task(tx: &rusqlite::Transaction, task: &Task) -> Result<(), String> {
    tx.execute(
        "INSERT INTO tasks (id, workspace_id, title, is_completed, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            task.id,
            task.workspace_id,
            task.title,
            task.is_completed as i64,
            task.created_at
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import task '{}': {e}", task.title))
}

/// Retains only the entries `keep` accepts, logging how many were discarded.
fn drop_orphans<T>(items: &mut Vec<T>, label: &str, keep: impl Fn(&T) -> bool) {
    let before = items.len();
    items.retain(keep);
    let dropped = before - items.len();
    if dropped > 0 {
        log::warn!("Import skipped {dropped} orphaned {label} (workspace no longer in the backup)");
    }
}

/// Discards rows whose `workspace_id` has no matching workspace in the same
/// backup. Legacy exports can carry ghost records left behind by a deleted
/// workspace, and inserting one trips a foreign key constraint that would roll
/// back the entire import — dropping them lets the rest of the data through.
fn drop_orphaned_rows(payload: &mut BackupPayload) {
    let valid_ws_ids: HashSet<String> = payload.workspaces.iter().map(|w| w.id.clone()).collect();

    drop_orphans(&mut payload.resources, "resources", |r| {
        valid_ws_ids.contains(&r.workspace_id)
    });
    drop_orphans(&mut payload.timer_logs, "timer entries", |t| {
        valid_ws_ids.contains(&t.workspace_id)
    });
    drop_orphans(&mut payload.tasks, "tasks", |t| {
        valid_ws_ids.contains(&t.workspace_id)
    });
    drop_orphans(&mut payload.workspace_env_vars, "variables", |v| {
        valid_ws_ids.contains(&v.workspace_id)
    });
    // A script with no workspace_id is a global script and always valid.
    drop_orphans(&mut payload.automation_scripts, "scripts", |s| {
        s.workspace_id
            .as_deref()
            .is_none_or(|id| valid_ws_ids.contains(id))
    });
}

fn insert_env_var(tx: &rusqlite::Transaction, var: &EnvVar) -> Result<(), String> {
    tx.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES (?1, ?2, ?3, ?4)",
        params![var.id, var.workspace_id, var.env_key, var.env_value],
    )
    .map(|_| ())
    .map_err(|e| format!("failed to import variable '{}': {e}", var.env_key))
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

/// How many script titles to name before falling back to a bare count. Enough
/// that a typical crossing lists them all, few enough that a large backup
/// cannot produce an unreadable message.
const MAX_LISTED_UNRUNNABLE: usize = 5;

/// Describes what was just imported, including which scripts came across intact
/// but cannot run on this platform.
///
/// Computed from the payload after the commit rather than during it: the import
/// is deliberately permissive — every script is stored whatever its type — and
/// this keeps the reporting from being mistaken for validation that could
/// refuse a row.
fn summarise_import(payload: &BackupPayload) -> ImportSummary {
    let mut summary = ImportSummary {
        workspaces: payload.workspaces.len(),
        resources: payload.resources.len(),
        scripts: payload.automation_scripts.len(),
        timer_logs: payload.timer_logs.len(),
        tasks: payload.tasks.len(),
        env_vars: payload.workspace_env_vars.len(),
        ..Default::default()
    };

    let mut types: Vec<String> = Vec::new();
    for script in &payload.automation_scripts {
        if platform::can_run_script(&script.script_type) {
            continue;
        }
        summary.unrunnable_count += 1;
        if summary.unrunnable_scripts.len() < MAX_LISTED_UNRUNNABLE {
            summary.unrunnable_scripts.push(script.title.clone());
        }
        let label = platform::script_label(&script.script_type).to_string();
        if !types.contains(&label) {
            types.push(label);
        }
    }
    summary.unrunnable_types = types;

    summary
}

/// Turns the bytes of a chosen file into the JSON the importer expects.
///
/// Separate from the command, and free of both Tauri and the database, so the
/// three ways this can go wrong -- an encrypted file with no password, a wrong
/// password, a payload too large to load -- are testable without standing a
/// database up. Nothing here touches stored data, which is the point: a file
/// that fails to open must leave the existing setup exactly as it was.
fn unseal_backup(json_payload: String, password: Option<&str>) -> Result<String, String> {
    let plain = if crypto::is_encrypted(&json_payload) {
        let password = password.ok_or_else(|| {
            "This backup is encrypted. Enter the password it was exported with.".to_string()
        })?;
        crypto::decrypt_backup(&json_payload, password)?
    } else {
        json_payload
    };

    // Measured after decrypting, because this is the limit that matters: what
    // gets parsed and loaded, not what happened to arrive on disk.
    if plain.len() > MAX_IMPORT_BYTES {
        return Err("Backup file is too large (max 32 MB)".into());
    }

    Ok(plain)
}

fn unseal_and_parse_backup(
    json_payload: String,
    password: Option<&str>,
) -> Result<BackupPayload, String> {
    if json_payload.len() > MAX_ENVELOPE_BYTES {
        return Err("Backup file is too large (max 48 MB)".into());
    }

    let json_payload = unseal_backup(json_payload, password)?;

    let mut payload: BackupPayload =
        serde_json::from_str(&json_payload).map_err(|e| format!("Invalid backup file: {e}"))?;

    if payload.version != BACKUP_VERSION && payload.version != BACKUP_VERSION + 1 {
        return Err(format!(
            "Unsupported backup version {} (expected {BACKUP_VERSION} or {})",
            payload.version,
            BACKUP_VERSION + 1
        ));
    }

    drop_orphaned_rows(&mut payload);
    Ok(payload)
}

fn replace_database_with_backup(
    conn: &mut rusqlite::Connection,
    payload: &BackupPayload,
) -> Result<ImportSummary, String> {
    let tx = conn
        .transaction()
        .map_err(|e| format!("failed to begin transaction: {e}"))?;

    // Full replacement. Explicit deletes cover rows the cascade cannot
    // reach (global scripts have no parent workspace, and the vector index
    // is a virtual table so nothing cascades into it at all). Imported rows
    // are left unindexed here; they pick up vectors as they are edited, or
    // through a re-index pass.
    clear_vector_index(&tx)?;
    tx.execute("DELETE FROM workspace_env_vars", [])
        .map_err(|e| format!("failed to clear variables: {e}"))?;
    tx.execute("DELETE FROM tasks", [])
        .map_err(|e| format!("failed to clear tasks: {e}"))?;
    tx.execute("DELETE FROM automation_scripts", [])
        .map_err(|e| format!("failed to clear scripts: {e}"))?;
    tx.execute("DELETE FROM timer_logs", [])
        .map_err(|e| format!("failed to clear timers: {e}"))?;
    tx.execute("DELETE FROM resources", [])
        .map_err(|e| format!("failed to clear resources: {e}"))?;
    tx.execute("DELETE FROM workspaces", [])
        .map_err(|e| format!("failed to clear workspaces: {e}"))?;

    for workspace in &payload.workspaces {
        insert_workspace(&tx, workspace)?;
    }
    for resource in &payload.resources {
        insert_resource(&tx, resource)?;
    }
    for script in &payload.automation_scripts {
        insert_script(&tx, script)?;
    }
    for timer in &payload.timer_logs {
        insert_timer_log(&tx, timer)?;
    }
    for task in &payload.tasks {
        insert_task(&tx, task)?;
    }
    for env_var in &payload.workspace_env_vars {
        insert_env_var(&tx, env_var)?;
    }

    // If any insert above failed, dropping `tx` rolls everything back.
    tx.commit()
        .map_err(|e| format!("failed to commit import: {e}"))?;

    Ok(summarise_import(payload))
}

/// Unseals, validates, and atomically imports a plaintext or encrypted backup
/// into `conn`. Core implementation behind [`import_data`] and pinned by
/// `tests/backup_contract.rs`; keep re-exported from `commands`.
pub fn import_data_into_conn(
    conn: &mut rusqlite::Connection,
    json_payload: String,
    password: Option<&str>,
) -> Result<ImportSummary, String> {
    let payload = unseal_and_parse_backup(json_payload, password)?;
    replace_database_with_backup(conn, &payload)
}

#[tauri::command]
pub async fn import_data(
    db: State<'_, Db>,
    json_payload: String,
    password: Option<String>,
) -> Result<ImportSummary, String> {
    if json_payload.len() > MAX_ENVELOPE_BYTES {
        return Err("Backup file is too large (max 48 MB)".into());
    }

    let conn = db.0.clone();

    spawn_blocking(move || {
        // Decrypting is slow by design, and parsing a large file is slow by
        // accident; both happen here on the blocking pool so neither can
        // stall the async runtime or the UI.
        let payload = unseal_and_parse_backup(json_payload, password.as_deref())?;

        let mut guard = lock_db(&conn)?;
        replace_database_with_backup(&mut guard, &payload)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::workspaces::apply_manual_order;
    use super::*;

    fn order_of(conn: &rusqlite::Connection, table: &str, scope: &str) -> Vec<String> {
        let sql =
            format!("SELECT id FROM {table} WHERE {scope} ORDER BY sort_order ASC, rowid ASC");
        let mut stmt = conn.prepare(&sql).unwrap();
        stmt.query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<String>, _>>()
            .unwrap()
    }

    /// A manual reorder has to survive a backup round trip, or exporting before
    /// a reinstall silently throws the arrangement away. Every insert_* helper
    /// must carry sort_order; dropping it from one of those column lists is an
    /// easy and invisible regression.
    #[test]
    fn a_manual_order_survives_export_and_import() {
        let mut conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, sort_order) VALUES ('a', 'A', 0);
             INSERT INTO workspaces (id, name, sort_order) VALUES ('b', 'B', 1);
             INSERT INTO workspaces (id, name, sort_order) VALUES ('c', 'C', 2);
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('r1', 'a', 'folder', 'R1', 'C:/1', 0);
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('r2', 'a', 'folder', 'R2', 'C:/2', 1);
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('s1', 'a', 'S1', 'cmd', 'echo 1', 0);
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('s2', 'a', 'S2', 'cmd', 'echo 2', 1);",
        )
        .unwrap();

        // Reorder all three lists away from their insertion order.
        apply_manual_order(
            &mut conn,
            "workspaces",
            "1 = 1",
            None,
            &["c".to_string(), "a".to_string(), "b".to_string()],
        )
        .unwrap();
        apply_manual_order(
            &mut conn,
            "resources",
            "workspace_id = ?1",
            Some("a"),
            &["r2".to_string(), "r1".to_string()],
        )
        .unwrap();
        apply_manual_order(
            &mut conn,
            "automation_scripts",
            "workspace_id = ?1",
            Some("a"),
            &["s2".to_string(), "s1".to_string()],
        )
        .unwrap();

        // Export exactly as export_all_data does, through the same column lists.
        let workspaces: Vec<Workspace> = {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM workspaces ORDER BY sort_order ASC, name COLLATE NOCASE ASC"
                ))
                .unwrap();
            stmt.query_map([], row_to_workspace)
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let resources: Vec<Resource> = {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {RESOURCE_COLUMNS} FROM resources ORDER BY sort_order ASC, rowid ASC"
                ))
                .unwrap();
            stmt.query_map([], row_to_resource)
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let scripts: Vec<AutomationScript> = {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {SCRIPT_COLUMNS} FROM automation_scripts ORDER BY sort_order ASC, rowid ASC"
                ))
                .unwrap();
            stmt.query_map([], row_to_script)
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };

        // The order has to be carried by the data, not by the query, so assert
        // the exported sort_order values rather than only the row sequence.
        assert_eq!(
            workspaces.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
            ["c", "a", "b"]
        );
        assert_eq!(
            workspaces.iter().map(|w| w.sort_order).collect::<Vec<_>>(),
            [0, 1, 2]
        );

        // Wipe and re-import through the same helpers import_data uses.
        conn.execute_batch(
            "DELETE FROM automation_scripts; DELETE FROM resources; DELETE FROM workspaces;",
        )
        .unwrap();

        let tx = conn.transaction().unwrap();
        for w in &workspaces {
            insert_workspace(&tx, w).unwrap();
        }
        for r in &resources {
            insert_resource(&tx, r).unwrap();
        }
        for s in &scripts {
            insert_script(&tx, s).unwrap();
        }
        tx.commit().unwrap();

        assert_eq!(
            order_of(&conn, "workspaces", "1 = 1"),
            ["c", "a", "b"],
            "the workspace order must come back as it was exported"
        );
        assert_eq!(
            order_of(&conn, "resources", "workspace_id = 'a'"),
            ["r2", "r1"]
        );
        assert_eq!(
            order_of(&conn, "automation_scripts", "workspace_id = 'a'"),
            ["s2", "s1"]
        );
    }

    fn import_summary(types: &[(&str, &str)]) -> ImportSummary {
        let payload = BackupPayload {
            version: BACKUP_VERSION,
            exported_at: "2026-01-01 00:00:00".to_string(),
            workspaces: vec![],
            resources: vec![],
            automation_scripts: types
                .iter()
                .enumerate()
                .map(|(i, (title, script_type))| AutomationScript {
                    id: format!("s{i}"),
                    workspace_id: None,
                    title: (*title).to_string(),
                    script_type: (*script_type).to_string(),
                    script_content: "echo hi".to_string(),
                    sort_order: i as i64,
                    created_at: "2026-01-01 00:00:00".to_string(),
                })
                .collect(),
            timer_logs: vec![],
            tasks: vec![],
            workspace_env_vars: vec![],
        };
        summarise_import(&payload)
    }

    #[test]
    fn an_import_of_only_portable_scripts_reports_nothing_to_warn_about() {
        let summary = import_summary(&[("Tidy", "python"), ("Build", "node")]);
        assert_eq!(summary.scripts, 2);
        assert_eq!(summary.unrunnable_count, 0);
        assert!(summary.unrunnable_scripts.is_empty());
        assert!(summary.unrunnable_types.is_empty());
    }

    #[test]
    fn scripts_from_the_other_platform_are_counted_not_dropped() {
        // The crossing this exists for. Whichever platform the test runs on,
        // Python and Node come across runnable and the other platform's own
        // types do not — and the count still covers every script imported.
        let foreign = if cfg!(target_os = "windows") {
            [("Mac tidy", "zsh"), ("Mac build", "bash")]
        } else {
            [("Deploy", "powershell"), ("Clean", "cmd")]
        };
        let summary = import_summary(&[
            ("Tidy", "python"),
            (foreign[0].0, foreign[0].1),
            (foreign[1].0, foreign[1].1),
        ]);

        assert_eq!(summary.scripts, 3, "every script is imported regardless");
        assert_eq!(summary.unrunnable_count, 2);
        assert_eq!(
            summary.unrunnable_scripts,
            vec![foreign[0].0.to_string(), foreign[1].0.to_string()]
        );
        assert_eq!(summary.unrunnable_types.len(), 2);
    }

    #[test]
    fn the_listed_titles_are_capped_but_the_count_is_not() {
        let unrunnable = if cfg!(target_os = "windows") {
            "zsh"
        } else {
            "powershell"
        };
        let owned: Vec<(String, &str)> = (0..9)
            .map(|i| (format!("Script {i}"), unrunnable))
            .collect();
        let refs: Vec<(&str, &str)> =
            owned.iter().map(|(t, k)| (t.as_str(), *k)).collect();

        let summary = import_summary(&refs);
        assert_eq!(summary.unrunnable_count, 9);
        assert_eq!(summary.unrunnable_scripts.len(), MAX_LISTED_UNRUNNABLE);
        // One type, named once — not nine times.
        assert_eq!(summary.unrunnable_types.len(), 1);
    }

    #[test]
    fn an_unknown_type_from_a_newer_build_is_reported_rather_than_rejected() {
        // A backup written by a future version naming a type this build has
        // never heard of still imports; it is simply flagged as unrunnable.
        let summary = import_summary(&[("Future", "fish")]);
        assert_eq!(summary.scripts, 1);
        assert_eq!(summary.unrunnable_count, 1);
        assert_eq!(summary.unrunnable_types, vec!["fish".to_string()]);
    }

    fn test_db_with_sessions() -> rusqlite::Connection {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute("INSERT INTO workspaces (id, name) VALUES ('w1', 'Work')", [])
            .unwrap();
        conn.execute("INSERT INTO workspaces (id, name) VALUES ('w2', 'Other')", [])
            .unwrap();

        // Two sessions on w1 (two hours ago and ten minutes ago) plus one on w2.
        conn.execute_batch(
            "INSERT INTO timer_logs (id, workspace_id, duration_seconds, started_at)
                 VALUES ('t1', 'w1', 600, datetime('now', '-2 hours'));
             INSERT INTO timer_logs (id, workspace_id, duration_seconds, started_at)
                 VALUES ('t2', 'w1', 300, datetime('now', '-10 minutes'));
             INSERT INTO timer_logs (id, workspace_id, duration_seconds, started_at)
                 VALUES ('t3', 'w2', 999, datetime('now', '-5 minutes'));",
        )
        .unwrap();
        conn
    }

    fn workspace_time(conn: &rusqlite::Connection, workspace_id: &str) -> i64 {
        conn.query_row(WORKSPACE_TIME_SQL, params![workspace_id], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn totals_only_this_workspaces_sessions() {
        let conn = test_db_with_sessions();
        assert_eq!(workspace_time(&conn, "w1"), 900);
        assert_eq!(workspace_time(&conn, "w2"), 999);
        assert_eq!(workspace_time(&conn, "missing"), 0);
    }

    fn all_workspace_times(conn: &rusqlite::Connection) -> HashMap<String, i64> {
        let mut stmt = conn.prepare(ALL_WORKSPACE_TIMES_SQL).unwrap();
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    #[test]
    fn batched_totals_match_the_per_workspace_query() {
        let conn = test_db_with_sessions();
        let all = all_workspace_times(&conn);

        // The whole point of the batch query is that it cannot drift from the
        // single-workspace one, so assert them against each other rather than
        // against numbers copied from the fixture.
        for id in ["w1", "w2"] {
            assert_eq!(all[id], workspace_time(&conn, id), "mismatch for {id}");
        }
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn batched_totals_include_never_timed_workspaces_as_zero() {
        let conn = test_db_with_sessions();
        conn.execute(
            "INSERT INTO workspaces (id, name) VALUES ('w3', 'Brand new')",
            [],
        )
        .unwrap();

        let all = all_workspace_times(&conn);
        // Absent would be indistinguishable from a deleted workspace, and the
        // sidebar would have no total to draw a mark from.
        assert_eq!(all.get("w3"), Some(&0));
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn batched_totals_respect_each_workspaces_own_reset_marker() {
        let conn = test_db_with_sessions();
        conn.execute(
            "UPDATE workspaces
             SET timer_reset_at = CAST(strftime('%s', 'now', '-1 hour') AS INTEGER)
             WHERE id = 'w1'",
            [],
        )
        .unwrap();

        let all = all_workspace_times(&conn);
        // w1 drops its two-hour-old session; w2, which was not reset, is whole.
        assert_eq!(all["w1"], 300);
        assert_eq!(all["w2"], 999);
    }

    #[test]
    fn reset_marker_excludes_earlier_sessions() {
        let conn = test_db_with_sessions();

        // Marker one hour back: the two-hour-old session drops out.
        conn.execute(
            "UPDATE workspaces
             SET timer_reset_at = CAST(strftime('%s', 'now', '-1 hour') AS INTEGER)
             WHERE id = 'w1'",
            [],
        )
        .unwrap();
        assert_eq!(workspace_time(&conn, "w1"), 300);

        // Resetting now zeroes the workspace without touching the log rows.
        conn.execute(
            "UPDATE workspaces
             SET timer_reset_at = CAST(strftime('%s', 'now') AS INTEGER)
             WHERE id = 'w1'",
            [],
        )
        .unwrap();
        assert_eq!(workspace_time(&conn, "w1"), 0);
        let kept: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM timer_logs WHERE workspace_id = 'w1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 2);
    }

    /// A legacy-shaped backup: one real workspace plus ghost rows of every
    /// kind pointing at a workspace that was deleted before the export.
    const BACKUP_WITH_ORPHANS: &str = r#"{
        "version": 2,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [
            {"id":"w1","name":"Work","color":null,"icon":null,
             "sortOrder":0,"createdAt":"2026-01-01 00:00:00"}
        ],
        "resources": [
            {"id":"r1","workspaceId":"w1","type":"link","title":"Keep",
             "targetPath":"https://example.com","preferredApp":"default",
             "profileName":null,"sortOrder":0,"createdAt":"2026-01-01 00:00:00"},
            {"id":"r2","workspaceId":"gone","type":"link","title":"Ghost",
             "targetPath":"https://example.com","preferredApp":"default",
             "profileName":null,"sortOrder":0,"createdAt":"2026-01-01 00:00:00"}
        ],
        "automationScripts": [
            {"id":"s1","workspaceId":null,"title":"Global","scriptType":"cmd",
             "scriptContent":"echo hi","sortOrder":0,"createdAt":"2026-01-01 00:00:00"},
            {"id":"s2","workspaceId":"w1","title":"Scoped","scriptType":"cmd",
             "scriptContent":"echo hi","sortOrder":0,"createdAt":"2026-01-01 00:00:00"},
            {"id":"s3","workspaceId":"gone","title":"Ghost","scriptType":"cmd",
             "scriptContent":"echo hi","sortOrder":0,"createdAt":"2026-01-01 00:00:00"}
        ],
        "timerLogs": [
            {"id":"t1","workspaceId":"w1","durationSeconds":60,"sessionType":"stopwatch",
             "startedAt":"2026-01-01 00:00:00","endedAt":"2026-01-01 00:01:00"},
            {"id":"t2","workspaceId":"gone","durationSeconds":60,"sessionType":"stopwatch",
             "startedAt":"2026-01-01 00:00:00","endedAt":"2026-01-01 00:01:00"}
        ],
        "tasks": [
            {"id":"k1","workspaceId":"w1","title":"Keep","isCompleted":false,
             "createdAt":"2026-01-01 00:00:00"},
            {"id":"k2","workspaceId":"gone","title":"Ghost","isCompleted":false,
             "createdAt":"2026-01-01 00:00:00"}
        ],
        "workspaceEnvVars": [
            {"id":"e1","workspaceId":"w1","envKey":"KEEP","envValue":"1"},
            {"id":"e2","workspaceId":"gone","envKey":"GHOST","envValue":"1"}
        ]
    }"#;

    #[test]
    fn import_drops_rows_referencing_missing_workspaces() {
        let mut payload: BackupPayload = serde_json::from_str(BACKUP_WITH_ORPHANS).unwrap();
        drop_orphaned_rows(&mut payload);

        assert_eq!(payload.workspaces.len(), 1);
        let ids = |v: Vec<String>| v;
        assert_eq!(
            ids(payload.resources.iter().map(|r| r.id.clone()).collect()),
            ["r1"]
        );
        assert_eq!(
            ids(payload.timer_logs.iter().map(|t| t.id.clone()).collect()),
            ["t1"]
        );
        assert_eq!(
            ids(payload.tasks.iter().map(|t| t.id.clone()).collect()),
            ["k1"]
        );
        assert_eq!(
            ids(payload
                .workspace_env_vars
                .iter()
                .map(|v| v.id.clone())
                .collect()),
            ["e1"]
        );
        // Global scripts survive alongside the workspace-scoped one.
        assert_eq!(
            ids(payload
                .automation_scripts
                .iter()
                .map(|s| s.id.clone())
                .collect()),
            ["s1", "s2"]
        );
    }

    /// A backup with the one field encryption exists to protect.
    fn backup_with_a_secret() -> String {
        serde_json::json!({
            "version": 1,
            "exported_at": "2026-01-01 00:00:00",
            "workspaces": [],
            "resources": [],
            "automation_scripts": [],
            "timer_logs": [],
            "tasks": [],
            "workspace_env_vars": [{
                "id": "e1",
                "workspace_id": "w1",
                "env_key": "API_TOKEN",
                "env_value": "example-value-not-a-credential",
            }],
        })
        .to_string()
    }

    #[test]
    fn a_plain_backup_still_opens_without_a_password() {
        // The regression that matters most: every backup written before this
        // feature existed is unencrypted, and must keep importing untouched.
        let plain = backup_with_a_secret();
        assert_eq!(unseal_backup(plain.clone(), None).unwrap(), plain);
        // A password supplied for a file that does not need one is ignored
        // rather than treated as a mismatch.
        assert_eq!(unseal_backup(plain.clone(), Some("unneeded")).unwrap(), plain);
    }

    #[test]
    fn an_encrypted_backup_opens_with_its_password() {
        let plain = backup_with_a_secret();
        let sealed = crypto::encrypt_backup(&plain, "correct horse").unwrap();

        // The file on disk must not contain the secret it carries.
        assert!(!sealed.contains("API_TOKEN"));
        assert_eq!(unseal_backup(sealed, Some("correct horse")).unwrap(), plain);
    }

    #[test]
    fn an_encrypted_backup_without_a_password_says_so() {
        let sealed = crypto::encrypt_backup(&backup_with_a_secret(), "pw").unwrap();

        // Distinct from a wrong password: the UI needs to know whether to ask
        // for a password or to report that the one given did not work.
        let err = unseal_backup(sealed, None).unwrap_err();
        assert!(err.contains("encrypted"), "{err}");
    }

    #[test]
    fn a_wrong_password_fails_before_anything_is_written() {
        let sealed = crypto::encrypt_backup(&backup_with_a_secret(), "pw").unwrap();

        // unseal_backup has no access to the database by construction, so a
        // failure here cannot have touched stored data -- which is the
        // guarantee this test is really asserting.
        assert!(unseal_backup(sealed, Some("not the password")).is_err());
    }

    #[test]
    fn filtered_backup_imports_without_violating_foreign_keys() {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();

        let mut payload: BackupPayload = serde_json::from_str(BACKUP_WITH_ORPHANS).unwrap();
        drop_orphaned_rows(&mut payload);

        let mut conn = conn;
        let tx = conn.transaction().unwrap();
        for w in &payload.workspaces {
            insert_workspace(&tx, w).unwrap();
        }
        for r in &payload.resources {
            insert_resource(&tx, r).unwrap();
        }
        for s in &payload.automation_scripts {
            insert_script(&tx, s).unwrap();
        }
        for t in &payload.timer_logs {
            insert_timer_log(&tx, t).unwrap();
        }
        for t in &payload.tasks {
            insert_task(&tx, t).unwrap();
        }
        for v in &payload.workspace_env_vars {
            insert_env_var(&tx, v).unwrap();
        }
        tx.commit().unwrap();

        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM resources"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM automation_scripts"), 2);
        assert_eq!(count("SELECT COUNT(*) FROM timer_logs"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM tasks"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM workspace_env_vars"), 1);
    }
}
