//! Scripts backend domain: automation scripts CRUD, validation, temporary file
//! lifecycle, interpreter invocation, workspace env-var/WSLENV injection,
//! timeout handling, and 64 KB output capping.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use rusqlite::{params, params_from_iter};
use tauri::{AppHandle, State};
use tokio::task::spawn_blocking;

use crate::db::Db;
use crate::models::{AutomationScript, NewScript, ScriptPatch};
use crate::platform;

use super::{delete_vectors, lock_db, spawn_index_item, SqlValue, INDEX_SCRIPT};

pub(super) const SCRIPT_COLUMNS: &str =
    "id, workspace_id, title, script_type, script_content, sort_order, created_at";

const MAX_SCRIPT_BYTES: usize = 131_072;
const MAX_OUTPUT_CHARS: usize = 65_536;
const SCRIPT_TIMEOUT_SECS: u64 = 120;

pub(super) fn row_to_script(row: &rusqlite::Row) -> rusqlite::Result<AutomationScript> {
    Ok(AutomationScript {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        title: row.get(2)?,
        script_type: row.get(3)?,
        script_content: row.get(4)?,
        sort_order: row.get(5)?,
        created_at: row.get(6)?,
    })
}

fn validate_script_fields(
    script_type: &str,
    title: &str,
    script_content: &str,
) -> Result<(), String> {
    // Creating is choosing, so a new script must be one this machine can
    // actually run. (Editing is preserving — see `update_script`, which accepts
    // any storable type so an imported Windows script can still be maintained
    // from a Mac and vice versa.)
    if !platform::can_run_script(script_type) {
        return Err(format!(
            "Invalid script type '{script_type}' (expected one of: {})",
            platform::RUNNABLE_SCRIPT_TYPES.join(", ")
        ));
    }
    let title = title.trim();
    if title.is_empty() {
        return Err("Script title cannot be empty".into());
    }
    if title.len() > 120 {
        return Err("Script title is too long (max 120 characters)".into());
    }
    let content = script_content.trim();
    if content.is_empty() {
        return Err("Script content cannot be empty".into());
    }
    if content.len() > MAX_SCRIPT_BYTES {
        return Err("Script is too large (max 128 KB)".into());
    }
    Ok(())
}

/// Connection-level core behind [`get_scripts`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_scripts_from_conn(
    conn: &rusqlite::Connection,
    workspace_id: Option<&str>,
) -> Result<Vec<AutomationScript>, String> {
    let (sql, param): (String, Vec<SqlValue>) = match workspace_id {
        Some(ws_id) => (
            format!(
                "SELECT {SCRIPT_COLUMNS} FROM automation_scripts
                 WHERE workspace_id = ?1 ORDER BY sort_order ASC, created_at ASC, rowid ASC"
            ),
            vec![SqlValue::Text(ws_id.to_string())],
        ),
        None => (
            "SELECT id, workspace_id, title, script_type, script_content, sort_order, created_at
             FROM automation_scripts WHERE workspace_id IS NULL
             ORDER BY sort_order ASC, created_at ASC, rowid ASC"
                .to_string(),
            Vec::new(),
        ),
    };

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    let rows = stmt
        .query_map(params_from_iter(param), row_to_script)
        .map_err(|e| format!("failed to query scripts: {e}"))?;

    let mut scripts = Vec::new();
    for row in rows {
        scripts.push(row.map_err(|e| format!("failed to read script row: {e}"))?);
    }
    Ok(scripts)
}

#[tauri::command]
pub async fn get_scripts(
    db: State<'_, Db>,
    workspace_id: Option<String>,
) -> Result<Vec<AutomationScript>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_scripts_from_conn(&guard, workspace_id.as_deref())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`create_script`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn create_script_in_conn(
    conn: &rusqlite::Connection,
    input: NewScript,
) -> Result<AutomationScript, String> {
    let script_type = input.script_type.trim().to_lowercase();
    validate_script_fields(&script_type, &input.title, &input.script_content)?;

    let workspace_id = input
        .workspace_id
        .as_deref()
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(String::from);
    let id = uuid::Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO automation_scripts (
            id, workspace_id, title, script_type, script_content, sort_order
        )
        VALUES (
            ?1, ?2, ?3, ?4, ?5,
            COALESCE((
                SELECT MAX(sort_order) FROM automation_scripts
                WHERE workspace_id IS ?6
            ), 0) + 1
        )",
        params![
            id,
            workspace_id,
            input.title.trim(),
            script_type,
            input.script_content,
            workspace_id
        ],
    )
    .map_err(|e| {
        if e.to_string().contains("FOREIGN KEY constraint failed") {
            "Workspace does not exist".to_string()
        } else if e.to_string().contains("CHECK constraint failed") {
            "Invalid script type".to_string()
        } else {
            format!("failed to insert script: {e}")
        }
    })?;

    let mut stmt = conn
        .prepare("SELECT id, workspace_id, title, script_type, script_content, sort_order, created_at FROM automation_scripts WHERE id = ?1")
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_script)
        .map_err(|e| format!("failed to read back script: {e}"))
}

#[tauri::command]
pub async fn create_script(
    app: AppHandle,
    db: State<'_, Db>,
    input: NewScript,
) -> Result<AutomationScript, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        create_script_in_conn(&guard, input)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|script| {
        spawn_index_item(
            &db,
            &app,
            script.id.clone(),
            INDEX_SCRIPT,
            script.title.clone(),
        );
    })
}

/// Connection-level core behind [`update_script`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn update_script_in_conn(
    conn: &rusqlite::Connection,
    id: &str,
    patch: ScriptPatch,
) -> Result<AutomationScript, String> {
    if let Some(script_type) = &patch.script_type {
        let t = script_type.trim().to_lowercase();
        // Any type Orion can STORE, not only one it can run here: an imported
        // PowerShell script should stay editable from a Mac — fixing a typo in
        // it for the Windows machine is a reasonable thing to want — and the
        // run path is where it is stopped, with an explanation.
        if !platform::ALL_SCRIPT_TYPES.contains(&t.as_str()) {
            return Err(format!("Invalid script type '{t}'"));
        }
    }

    let mut assignments: Vec<&str> = Vec::new();
    let mut values: Vec<SqlValue> = Vec::new();

    if let Some(title) = &patch.title {
        assignments.push("title = ?");
        values.push(SqlValue::Text(title.trim().to_string()));
    }
    if let Some(script_type) = &patch.script_type {
        assignments.push("script_type = ?");
        values.push(SqlValue::Text(script_type.trim().to_lowercase()));
    }
    if let Some(content) = &patch.script_content {
        assignments.push("script_content = ?");
        values.push(SqlValue::Text(content.clone()));
    }

    if !assignments.is_empty() {
        if let Some(title) = &patch.title {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                return Err("Script title cannot be empty".into());
            }
            if trimmed.len() > 120 {
                return Err("Script title is too long (max 120 characters)".into());
            }
        }
        if let Some(content) = &patch.script_content {
            if content.trim().is_empty() {
                return Err("Script content cannot be empty".into());
            }
            if content.len() > MAX_SCRIPT_BYTES {
                return Err("Script is too large (max 128 KB)".into());
            }
        }

        let sql = format!(
            "UPDATE automation_scripts SET {} WHERE id = ?",
            assignments.join(", ")
        );
        values.push(SqlValue::Text(id.to_string()));

        let rows = conn
            .execute(sql.as_str(), params_from_iter(values))
            .map_err(|e| format!("failed to update script: {e}"))?;
        if rows == 0 {
            return Err(format!("Script '{id}' not found"));
        }
    }

    let mut stmt = conn
        .prepare("SELECT id, workspace_id, title, script_type, script_content, sort_order, created_at FROM automation_scripts WHERE id = ?1")
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_script)
        .map_err(|e| format!("script not found: {e}"))
}

#[tauri::command]
pub async fn update_script(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    patch: ScriptPatch,
) -> Result<AutomationScript, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        update_script_in_conn(&guard, &id, patch)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|script| {
        spawn_index_item(
            &db,
            &app,
            script.id.clone(),
            INDEX_SCRIPT,
            script.title.clone(),
        );
    })
}

/// Connection-level core behind [`delete_script`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn delete_script_in_conn(conn: &rusqlite::Connection, id: &str) -> Result<bool, String> {
    let rows = conn
        .execute("DELETE FROM automation_scripts WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete script: {e}"))?;

    if rows > 0 {
        delete_vectors(conn, &[id.to_string()])?;
    }
    Ok(rows > 0)
}

#[tauri::command]
pub async fn delete_script(db: State<'_, Db>, id: String) -> Result<bool, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        delete_script_in_conn(&guard, &id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

struct FetchedScript {
    script_type: String,
    script_content: String,
    env_vars: HashMap<String, String>,
    python_path: Option<String>,
    node_path: Option<String>,
}

async fn run_temp_script(fetched: FetchedScript, temp_path: PathBuf) -> Result<String, String> {
    let write_result = tokio::fs::write(&temp_path, fetched.script_content.as_bytes()).await;
    if let Err(e) = write_result {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(format!("failed to write temporary script file: {e}"));
    }

    // Some interpreters need a bridge before the injected variables are
    // visible to the script — WSL, for one, drops anything not named in
    // WSLENV. What that takes is the platform's business.
    let names: Vec<&str> = fetched.env_vars.keys().map(String::as_str).collect();
    let bridge = platform::extra_script_env(&fetched.script_type, &names);

    let mut command = platform::interpreter(
        &fetched.script_type,
        &temp_path,
        fetched.python_path.as_deref(),
        fetched.node_path.as_deref(),
    );
    command
        .envs(&fetched.env_vars)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    for (key, value) in bridge {
        command.env(key, value);
    }

    let child = command.spawn().map_err(|e| {
        let msg = format!(
            "failed to start interpreter for '{}': {e}",
            fetched.script_type
        );
        log::error!("{msg}");
        msg
    })?;

    let wait = child.wait_with_output();
    let output = match tokio::time::timeout(Duration::from_secs(SCRIPT_TIMEOUT_SECS), wait).await {
        Ok(result) => result.map_err(|e| format!("script execution failed: {e}"))?,
        Err(_) => {
            return Err(format!(
                "script timed out after {SCRIPT_TIMEOUT_SECS}s and was terminated"
            ));
        }
    };

    let mut combined = String::with_capacity(output.stdout.len() + output.stderr.len() + 64);
    append_capped(&mut combined, &output.stdout);
    if !output.stderr.is_empty() {
        combined.push('\n');
        append_capped(&mut combined, &output.stderr);
    }

    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        combined.push_str(&format!("\n[process exited with code {code}]"));
    } else if combined.trim().is_empty() {
        combined.push_str("[no output]");
    }

    Ok(combined)
}

fn append_capped(target: &mut String, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_end();
    if target.len() >= MAX_OUTPUT_CHARS {
        return;
    }
    if target.len() + trimmed.len() <= MAX_OUTPUT_CHARS {
        target.push_str(trimmed);
        return;
    }
    let budget = MAX_OUTPUT_CHARS - target.len();
    let mut end = 0;
    for (i, ch) in trimmed.char_indices() {
        if i + ch.len_utf8() > budget {
            break;
        }
        end = i + ch.len_utf8();
    }
    target.push_str(&trimmed[..end]);
    target.push_str("\n…[output truncated]");
}

#[tauri::command]
pub async fn execute_script(db: State<'_, Db>, id: String) -> Result<String, String> {
    let conn = db.0.clone();
    let log_id = id.clone();

    let fetched: FetchedScript = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        let (script_type, script_content, workspace_id): (String, String, Option<String>) = guard
            .query_row(
                "SELECT script_type, script_content, workspace_id
                     FROM automation_scripts WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|_| format!("Script '{id}' not found"))?;

        let env_vars: HashMap<String, String> = match &workspace_id {
            Some(ws_id) => {
                let mut stmt = guard
                    .prepare(
                        "SELECT env_key, env_value FROM workspace_env_vars WHERE workspace_id = ?1",
                    )
                    .map_err(|e| format!("failed to prepare query: {e}"))?;
                let rows = stmt
                    .query_map(params![ws_id], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|e| format!("failed to query environment variables: {e}"))?;
                let mut map = HashMap::new();
                for row in rows {
                    let (key, value) =
                        row.map_err(|e| format!("failed to read env var row: {e}"))?;
                    map.insert(key, value);
                }
                map
            }
            None => HashMap::new(),
        };

        // Custom interpreter overrides from app_settings (empty = system default).
        let read_setting = |key: &str| -> Option<String> {
            guard
                .query_row(
                    "SELECT value FROM app_settings WHERE key = ?1",
                    params![key],
                    |row| row.get::<_, String>(0),
                )
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let python_path = read_setting("python_path");
        let node_path = read_setting("node_path");

        Ok::<FetchedScript, String>(FetchedScript {
            script_type,
            script_content,
            env_vars,
            python_path,
            node_path,
        })
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    // Not "is this a type we recognise" but "is this a type we can run *here*".
    // A PowerShell script imported onto a Mac is kept and shown; it just stops
    // at this line, with a message that says where it does work.
    if let Some(reason) = platform::unrunnable_reason(&fetched.script_type) {
        log::info!(
            "Script execution declined on {}: type '{}'",
            platform::OS,
            fetched.script_type
        );
        return Err(reason);
    }

    let started = std::time::Instant::now();
    let extension = platform::script_extension(&fetched.script_type);

    let temp_path =
        std::env::temp_dir().join(format!("orion-cmd-{}.{}", uuid::Uuid::new_v4(), extension));

    log::info!(
        "Executing {} script '{log_id}' ({} env vars injected)",
        fetched.script_type,
        fetched.env_vars.len()
    );

    // Always remove the temporary file, whether execution succeeded or failed.
    let result = run_temp_script(fetched, temp_path.clone()).await;
    let _ = tokio::fs::remove_file(&temp_path).await;

    match &result {
        Ok(output) => log::info!(
            "Script '{log_id}' finished in {:.1}s ({} chars of output)",
            started.elapsed().as_secs_f32(),
            output.len()
        ),
        Err(e) => log::error!(
            "Script '{log_id}' failed after {:.1}s: {e}",
            started.elapsed().as_secs_f32()
        ),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_runnable_script_types_and_field_bounds() {
        let runnable = platform::RUNNABLE_SCRIPT_TYPES[0];
        assert!(validate_script_fields(runnable, "Deploy", "echo ok").is_ok());

        // Exact boundary lengths are accepted.
        let max_title = "t".repeat(120);
        let max_body = "x".repeat(MAX_SCRIPT_BYTES);
        assert!(validate_script_fields(runnable, &max_title, &max_body).is_ok());
    }

    #[test]
    fn rejects_unrunnable_and_unknown_script_types() {
        let unknown_err = validate_script_fields("fish", "Test", "echo hi").unwrap_err();
        assert!(unknown_err.contains("Invalid script type 'fish'"));

        let foreign = platform::ALL_SCRIPT_TYPES
            .iter()
            .copied()
            .find(|t| !platform::can_run_script(t))
            .expect("at least one cross-platform script type should be unrunnable");
        let foreign_err = validate_script_fields(foreign, "Test", "echo hi").unwrap_err();
        assert!(foreign_err.contains(&format!("Invalid script type '{foreign}'")));
    }

    #[test]
    fn rejects_empty_or_oversized_script_title_and_content() {
        let runnable = platform::RUNNABLE_SCRIPT_TYPES[0];

        assert_eq!(
            validate_script_fields(runnable, "   ", "echo ok").unwrap_err(),
            "Script title cannot be empty"
        );
        assert_eq!(
            validate_script_fields(runnable, &"t".repeat(121), "echo ok").unwrap_err(),
            "Script title is too long (max 120 characters)"
        );
        assert_eq!(
            validate_script_fields(runnable, "Deploy", "   \n\t ").unwrap_err(),
            "Script content cannot be empty"
        );
        assert_eq!(
            validate_script_fields(runnable, "Deploy", &"x".repeat(MAX_SCRIPT_BYTES + 1))
                .unwrap_err(),
            "Script is too large (max 128 KB)"
        );
    }

    #[test]
    fn append_capped_preserves_short_output_and_trims_trailing_whitespace() {
        let mut out = String::new();
        append_capped(&mut out, b"line 1\nline 2\r\n  ");
        assert_eq!(out, "line 1\nline 2");
    }

    #[test]
    fn append_capped_truncates_at_64kb_without_splitting_multibyte_utf8() {
        let mut payload = "a".repeat(MAX_OUTPUT_CHARS - 1);
        // A 2-byte UTF-8 character straddling the exact 64 KB byte boundary.
        payload.push('é');
        payload.push_str("tail");

        let mut out = String::new();
        append_capped(&mut out, payload.as_bytes());

        assert!(out.starts_with(&"a".repeat(MAX_OUTPUT_CHARS - 1)));
        assert!(out.ends_with("\n…[output truncated]"));
        assert!(!out.contains('é'));
        assert!(!out.contains("tail"));
    }

    #[test]
    fn append_capped_ignores_additional_output_once_cap_is_reached() {
        let mut out = "a".repeat(MAX_OUTPUT_CHARS);
        let before = out.clone();

        append_capped(&mut out, b"stderr that should not be appended");
        assert_eq!(out, before);
    }
}
