//! Workspaces backend domain: workspaces CRUD, tasks CRUD, environment
//! variables CRUD, and the shared manual drag-reordering engine.

use std::collections::HashSet;

use rusqlite::{params, params_from_iter};
use tauri::{AppHandle, State};
use tokio::task::spawn_blocking;

use crate::db::Db;
use crate::models::{EnvVar, NewTask, NewWorkspace, Task, Workspace, WorkspacePatch};

use super::{delete_vectors, lock_db, spawn_index_item, SqlValue, INDEX_WORKSPACE};

pub(super) const COLUMNS: &str = "id, name, color, icon, sort_order, created_at, timer_reset_at";

const MAX_ENV_KEY: usize = 128;
const MAX_ENV_VALUE: usize = 4096;

pub(super) fn row_to_workspace(row: &rusqlite::Row) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: row.get(0)?,
        name: row.get(1)?,
        color: row.get(2)?,
        icon: row.get(3)?,
        sort_order: row.get(4)?,
        created_at: row.get(5)?,
        timer_reset_at: row.get(6)?,
    })
}

/// Every id a workspace deletion will remove: the workspace itself plus the
/// resources and scripts SQLite cascades away with it.
pub(super) fn workspace_cascade_ids(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<Vec<String>, String> {
    let mut ids = vec![workspace_id.to_string()];

    for sql in [
        "SELECT id FROM resources WHERE workspace_id = ?1",
        "SELECT id FROM automation_scripts WHERE workspace_id = ?1",
    ] {
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| format!("failed to prepare cascade query: {e}"))?;
        let rows = stmt
            .query_map(params![workspace_id], |row| row.get::<_, String>(0))
            .map_err(|e| format!("failed to list cascaded rows: {e}"))?;
        for row in rows {
            ids.push(row.map_err(|e| format!("failed to read cascaded id: {e}"))?);
        }
    }
    Ok(ids)
}

/// Connection-level core behind [`get_workspaces`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_workspaces_from_conn(conn: &rusqlite::Connection) -> Result<Vec<Workspace>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM workspaces ORDER BY sort_order ASC, name COLLATE NOCASE ASC"
        ))
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map([], row_to_workspace)
        .map_err(|e| format!("failed to query workspaces: {e}"))?;

    let mut workspaces = Vec::new();
    for row in rows {
        workspaces.push(row.map_err(|e| format!("failed to read workspace row: {e}"))?);
    }
    Ok(workspaces)
}

#[tauri::command]
pub async fn get_workspaces(db: State<'_, Db>) -> Result<Vec<Workspace>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_workspaces_from_conn(&guard)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`create_workspace`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn create_workspace_in_conn(
    conn: &rusqlite::Connection,
    input: NewWorkspace,
) -> Result<Workspace, String> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Workspace name cannot be empty".into());
    }
    if name.len() > 100 {
        return Err("Workspace name is too long (max 100 characters)".into());
    }

    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO workspaces (id, name, color, icon, sort_order)
         VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT MAX(sort_order) FROM workspaces), 0) + 1)",
        params![id, name, input.color, input.icon],
    )
    .map_err(|e| format!("failed to insert workspace: {e}"))?;

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM workspaces WHERE id = ?1"
        ))
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_workspace)
        .map_err(|e| format!("failed to read back workspace: {e}"))
}

#[tauri::command]
pub async fn create_workspace(
    app: AppHandle,
    db: State<'_, Db>,
    input: NewWorkspace,
) -> Result<Workspace, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        create_workspace_in_conn(&guard, input)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|workspace| {
        spawn_index_item(
            &db,
            &app,
            workspace.id.clone(),
            INDEX_WORKSPACE,
            workspace.name.clone(),
        );
    })
}

/// Connection-level core behind [`update_workspace`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn update_workspace_in_conn(
    conn: &rusqlite::Connection,
    id: &str,
    patch: WorkspacePatch,
) -> Result<Workspace, String> {
    if let Some(name) = &patch.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Workspace name cannot be empty".into());
        }
        if trimmed.len() > 100 {
            return Err("Workspace name is too long (max 100 characters)".into());
        }
    }

    let mut assignments: Vec<&str> = Vec::new();
    let mut values: Vec<SqlValue> = Vec::new();

    if let Some(name) = &patch.name {
        assignments.push("name = ?");
        values.push(SqlValue::Text(name.trim().to_string()));
    }
    if let Some(color) = &patch.color {
        assignments.push("color = ?");
        values.push(SqlValue::Text(color.clone()));
    }
    if let Some(icon) = &patch.icon {
        assignments.push("icon = ?");
        values.push(SqlValue::Text(icon.clone()));
    }
    if let Some(sort_order) = patch.sort_order {
        assignments.push("sort_order = ?");
        values.push(SqlValue::Int(sort_order));
    }

    if !assignments.is_empty() {
        let sql = format!(
            "UPDATE workspaces SET {} WHERE id = ?",
            assignments.join(", ")
        );
        values.push(SqlValue::Text(id.to_string()));

        let rows = conn
            .execute(sql.as_str(), params_from_iter(values))
            .map_err(|e| format!("failed to update workspace: {e}"))?;

        if rows == 0 {
            return Err(format!("Workspace '{id}' not found"));
        }
    }

    let mut stmt = conn
        .prepare(&format!("SELECT {COLUMNS} FROM workspaces WHERE id = ?1"))
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_workspace)
        .map_err(|e| format!("workspace not found: {e}"))
}

#[tauri::command]
pub async fn update_workspace(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    patch: WorkspacePatch,
) -> Result<Workspace, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        update_workspace_in_conn(&guard, &id, patch)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|workspace| {
        spawn_index_item(
            &db,
            &app,
            workspace.id.clone(),
            INDEX_WORKSPACE,
            workspace.name.clone(),
        );
    })
}

/// Connection-level core behind [`delete_workspace`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn delete_workspace_in_conn(conn: &rusqlite::Connection, id: &str) -> Result<bool, String> {
    // Gathered before the delete: once the workspace is gone the cascade
    // has already taken its resources and scripts with it.
    let orphaned = workspace_cascade_ids(conn, id)?;

    let rows = conn
        .execute("DELETE FROM workspaces WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete workspace: {e}"))?;

    if rows > 0 {
        delete_vectors(conn, &orphaned)?;
    }
    Ok(rows > 0)
}

#[tauri::command]
pub async fn delete_workspace(db: State<'_, Db>, id: String) -> Result<bool, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        delete_workspace_in_conn(&guard, &id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

// --- Manual ordering -------------------------------------------------------

/// Rewrites `sort_order` for one scope from a caller-supplied order.
///
/// `scope_sql` is a fixed predicate chosen by the caller, never user input —
/// the table and WHERE clause are compile-time strings and only the ids and
/// scope value are bound as parameters.
///
/// The supplied ids must be exactly the ids in that scope. A drag-and-drop UI
/// reorders a list it has already loaded, so anything else means the two have
/// diverged, and silently ordering a subset would leave the unlisted rows
/// sharing sort_order values with the listed ones — a list that reshuffles on
/// its own the next time it loads. Failing loudly lets the caller refetch.
pub(super) fn apply_manual_order(
    conn: &mut rusqlite::Connection,
    table: &'static str,
    scope_sql: &'static str,
    scope_value: Option<&str>,
    ids: &[String],
) -> Result<(), String> {
    let mut unique = HashSet::new();
    for id in ids {
        if !unique.insert(id.as_str()) {
            return Err(format!("'{id}' appears more than once in the new order"));
        }
    }

    let tx = conn
        .transaction()
        .map_err(|e| format!("failed to begin reorder: {e}"))?;

    let existing: HashSet<String> = {
        let sql = format!("SELECT id FROM {table} WHERE {scope_sql}");
        let mut stmt = tx
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare scope query: {e}"))?;
        // One param list rather than a match over two query_map calls: the
        // closures would otherwise be distinct types and the arms incompatible.
        let scope_params: Vec<String> = scope_value.map(str::to_string).into_iter().collect();
        let rows = stmt
            .query_map(params_from_iter(scope_params.iter()), |row| {
                row.get::<_, String>(0)
            })
            .map_err(|e| format!("failed to list the current order: {e}"))?;

        let mut set = HashSet::new();
        for row in rows {
            set.insert(row.map_err(|e| format!("failed to read id: {e}"))?);
        }
        set
    };

    if existing.len() != unique.len() || !existing.iter().all(|id| unique.contains(id.as_str())) {
        return Err(format!(
            "the new order does not match what is stored ({} given, {} stored) — reload and try again",
            unique.len(),
            existing.len()
        ));
    }

    {
        let sql = format!("UPDATE {table} SET sort_order = ?1 WHERE id = ?2");
        let mut stmt = tx
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare reorder: {e}"))?;
        for (position, id) in ids.iter().enumerate() {
            stmt.execute(params![position as i64, id])
                .map_err(|e| format!("failed to reorder '{id}': {e}"))?;
        }
    }

    tx.commit()
        .map_err(|e| format!("failed to commit reorder: {e}"))?;
    Ok(())
}

/// Connection-level core behind [`reorder_workspaces`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn reorder_workspaces_in_conn(
    conn: &mut rusqlite::Connection,
    ids: &[String],
) -> Result<(), String> {
    apply_manual_order(conn, "workspaces", "1 = 1", None, ids)
}

/// Persists a drag-and-drop reorder of the workspace sidebar.
#[tauri::command]
pub async fn reorder_workspaces(db: State<'_, Db>, ids: Vec<String>) -> Result<(), String> {
    let conn = db.0.clone();
    spawn_blocking(move || {
        let mut guard = lock_db(&conn)?;
        reorder_workspaces_in_conn(&mut guard, &ids)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`reorder_resources`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn reorder_resources_in_conn(
    conn: &mut rusqlite::Connection,
    workspace_id: &str,
    ids: &[String],
) -> Result<(), String> {
    apply_manual_order(
        conn,
        "resources",
        "workspace_id = ?1",
        Some(workspace_id),
        ids,
    )
}

/// Persists a drag-and-drop reorder of one workspace's resources.
#[tauri::command]
pub async fn reorder_resources(
    db: State<'_, Db>,
    workspace_id: String,
    ids: Vec<String>,
) -> Result<(), String> {
    let conn = db.0.clone();
    spawn_blocking(move || {
        let mut guard = lock_db(&conn)?;
        reorder_resources_in_conn(&mut guard, &workspace_id, &ids)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`reorder_scripts`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn reorder_scripts_in_conn(
    conn: &mut rusqlite::Connection,
    workspace_id: Option<&str>,
    ids: &[String],
) -> Result<(), String> {
    match workspace_id {
        Some(ws) => apply_manual_order(
            conn,
            "automation_scripts",
            "workspace_id = ?1",
            Some(ws),
            ids,
        ),
        None => apply_manual_order(
            conn,
            "automation_scripts",
            "workspace_id IS NULL",
            None,
            ids,
        ),
    }
}

/// Persists a drag-and-drop reorder of a script list. `workspace_id` is None for
/// the global list, matching the scoping get_scripts already uses.
#[tauri::command]
pub async fn reorder_scripts(
    db: State<'_, Db>,
    workspace_id: Option<String>,
    ids: Vec<String>,
) -> Result<(), String> {
    let conn = db.0.clone();
    spawn_blocking(move || {
        let mut guard = lock_db(&conn)?;
        reorder_scripts_in_conn(&mut guard, workspace_id.as_deref(), &ids)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

// --- Tasks -----------------------------------------------------------------

pub(super) fn row_to_task(row: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        title: row.get(2)?,
        is_completed: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
    })
}

/// Connection-level core behind [`get_tasks`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_tasks_from_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<Vec<Task>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, title, is_completed, created_at
             FROM tasks WHERE workspace_id = ?1
             ORDER BY is_completed ASC, created_at ASC, rowid ASC",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map(params![workspace_id], row_to_task)
        .map_err(|e| format!("failed to query tasks: {e}"))?;

    let mut tasks = Vec::new();
    for row in rows {
        tasks.push(row.map_err(|e| format!("failed to read task row: {e}"))?);
    }
    Ok(tasks)
}

#[tauri::command]
pub async fn get_tasks(db: State<'_, Db>, workspace_id: String) -> Result<Vec<Task>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_tasks_from_conn(&guard, &workspace_id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`create_task`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn create_task_in_conn(
    conn: &rusqlite::Connection,
    input: NewTask,
) -> Result<Task, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Task title cannot be empty".into());
    }
    if title.len() > 120 {
        return Err("Task title is too long (max 120 characters)".into());
    }

    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO tasks (id, workspace_id, title) VALUES (?1, ?2, ?3)",
        params![id, input.workspace_id, title],
    )
    .map_err(|e| {
        if e.to_string().contains("FOREIGN KEY constraint failed") {
            "Workspace does not exist".to_string()
        } else {
            format!("failed to insert task: {e}")
        }
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, title, is_completed, created_at FROM tasks WHERE id = ?1",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_task)
        .map_err(|e| format!("failed to read back task: {e}"))
}

#[tauri::command]
pub async fn create_task(db: State<'_, Db>, input: NewTask) -> Result<Task, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        create_task_in_conn(&guard, input)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`update_task_status`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn update_task_status_in_conn(
    conn: &rusqlite::Connection,
    id: &str,
    is_completed: bool,
) -> Result<Task, String> {
    let rows = conn
        .execute(
            "UPDATE tasks SET is_completed = ?2 WHERE id = ?1",
            params![id, is_completed],
        )
        .map_err(|e| format!("failed to update task: {e}"))?;
    if rows == 0 {
        return Err(format!("Task '{id}' not found"));
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, title, is_completed, created_at FROM tasks WHERE id = ?1",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_task)
        .map_err(|e| format!("failed to read back task: {e}"))
}

#[tauri::command]
pub async fn update_task_status(
    db: State<'_, Db>,
    id: String,
    is_completed: bool,
) -> Result<Task, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        update_task_status_in_conn(&guard, &id, is_completed)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`delete_task`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn delete_task_in_conn(conn: &rusqlite::Connection, id: &str) -> Result<bool, String> {
    let rows = conn
        .execute("DELETE FROM tasks WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete task: {e}"))?;
    Ok(rows > 0)
}

#[tauri::command]
pub async fn delete_task(db: State<'_, Db>, id: String) -> Result<bool, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        delete_task_in_conn(&guard, &id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

// --- Environment variables -------------------------------------------------

fn validate_env_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("Variable name cannot be empty".into());
    }
    if key.len() > MAX_ENV_KEY {
        return Err(format!(
            "Variable name is too long (max {MAX_ENV_KEY} characters)"
        ));
    }
    if key.contains('=') || key.contains('\0') || key.chars().any(char::is_whitespace) {
        return Err("Variable name cannot contain '=', whitespace or control characters".into());
    }
    Ok(())
}

/// Connection-level core behind [`get_env_vars`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_env_vars_from_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<Vec<EnvVar>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, env_key, env_value
             FROM workspace_env_vars WHERE workspace_id = ?1
             ORDER BY env_key COLLATE NOCASE ASC",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map(params![workspace_id], |row| {
            Ok(EnvVar {
                id: row.get(0)?,
                workspace_id: row.get(1)?,
                env_key: row.get(2)?,
                env_value: row.get(3)?,
            })
        })
        .map_err(|e| format!("failed to query environment variables: {e}"))?;

    let mut vars = Vec::new();
    for row in rows {
        vars.push(row.map_err(|e| format!("failed to read env var row: {e}"))?);
    }
    Ok(vars)
}

#[tauri::command]
pub async fn get_env_vars(db: State<'_, Db>, workspace_id: String) -> Result<Vec<EnvVar>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_env_vars_from_conn(&guard, &workspace_id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`set_env_var`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn set_env_var_in_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
    env_key: &str,
    env_value: &str,
) -> Result<EnvVar, String> {
    let key = env_key.trim();
    validate_env_key(key)?;
    if env_value.contains('\0') {
        return Err("Variable value cannot contain control characters".into());
    }
    if env_value.len() > MAX_ENV_VALUE {
        return Err(format!(
            "Variable value is too long (max {MAX_ENV_VALUE} characters)"
        ));
    }

    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(workspace_id, env_key)
         DO UPDATE SET env_value = excluded.env_value",
        params![id, workspace_id, key, env_value],
    )
    .map_err(|e| {
        if e.to_string().contains("FOREIGN KEY constraint failed") {
            "Workspace does not exist".to_string()
        } else {
            format!("failed to save variable: {e}")
        }
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, workspace_id, env_key, env_value
             FROM workspace_env_vars WHERE workspace_id = ?1 AND env_key = ?2",
        )
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![workspace_id, key], |row| {
        Ok(EnvVar {
            id: row.get(0)?,
            workspace_id: row.get(1)?,
            env_key: row.get(2)?,
            env_value: row.get(3)?,
        })
    })
    .map_err(|e| format!("failed to read back variable: {e}"))
}

#[tauri::command]
pub async fn set_env_var(
    db: State<'_, Db>,
    workspace_id: String,
    env_key: String,
    env_value: String,
) -> Result<EnvVar, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        set_env_var_in_conn(&guard, &workspace_id, &env_key, &env_value)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`delete_env_var`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn delete_env_var_in_conn(conn: &rusqlite::Connection, id: &str) -> Result<bool, String> {
    let rows = conn
        .execute("DELETE FROM workspace_env_vars WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete variable: {e}"))?;
    Ok(rows > 0)
}

#[tauri::command]
pub async fn delete_env_var(db: State<'_, Db>, id: String) -> Result<bool, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        delete_env_var_in_conn(&guard, &id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

#[cfg(test)]
mod tests {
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

    fn db_with_three_workspaces() -> rusqlite::Connection {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name, sort_order) VALUES ('a', 'A', 0);
             INSERT INTO workspaces (id, name, sort_order) VALUES ('b', 'B', 1);
             INSERT INTO workspaces (id, name, sort_order) VALUES ('c', 'C', 2);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn reordering_writes_the_requested_sequence() {
        let mut conn = db_with_three_workspaces();
        assert_eq!(order_of(&conn, "workspaces", "1 = 1"), ["a", "b", "c"]);

        let moved = vec!["c".to_string(), "a".to_string(), "b".to_string()];
        apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &moved).unwrap();

        assert_eq!(order_of(&conn, "workspaces", "1 = 1"), ["c", "a", "b"]);
    }

    #[test]
    fn reordering_is_idempotent() {
        let mut conn = db_with_three_workspaces();
        let same = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &same).unwrap();
        apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &same).unwrap();
        assert_eq!(order_of(&conn, "workspaces", "1 = 1"), ["a", "b", "c"]);
    }

    /// A partial list is the dangerous case: ordering only a subset would leave
    /// the unlisted rows sharing sort_order values with the listed ones, giving
    /// a list that reshuffles itself on the next load.
    #[test]
    fn a_partial_order_is_refused_and_changes_nothing() {
        let mut conn = db_with_three_workspaces();
        let partial = vec!["c".to_string(), "a".to_string()];

        let err = apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &partial).unwrap_err();
        assert!(err.contains("does not match"), "unhelpful message: {err}");
        assert_eq!(
            order_of(&conn, "workspaces", "1 = 1"),
            ["a", "b", "c"],
            "a refused reorder must not have written anything"
        );
    }

    #[test]
    fn an_unknown_or_duplicated_id_is_refused() {
        let mut conn = db_with_three_workspaces();

        let unknown = vec!["a".to_string(), "b".to_string(), "ghost".to_string()];
        assert!(apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &unknown).is_err());

        let duplicated = vec!["a".to_string(), "a".to_string(), "b".to_string()];
        let err =
            apply_manual_order(&mut conn, "workspaces", "1 = 1", None, &duplicated).unwrap_err();
        assert!(err.contains("more than once"), "unhelpful message: {err}");

        assert_eq!(order_of(&conn, "workspaces", "1 = 1"), ["a", "b", "c"]);
    }

    /// Reordering one workspace's resources must not touch another's, and the
    /// scope check has to be evaluated per workspace rather than table-wide.
    #[test]
    fn reordering_is_confined_to_its_scope() {
        let mut conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'One');
             INSERT INTO workspaces (id, name) VALUES ('w2', 'Two');
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('r1', 'w1', 'folder', 'R1', 'C:/1', 0);
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('r2', 'w1', 'folder', 'R2', 'C:/2', 1);
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('s1', 'w2', 'folder', 'S1', 'C:/3', 0);
             INSERT INTO resources (id, workspace_id, type, title, target_path, sort_order)
                 VALUES ('s2', 'w2', 'folder', 'S2', 'C:/4', 1);",
        )
        .unwrap();

        let flipped = vec!["r2".to_string(), "r1".to_string()];
        apply_manual_order(
            &mut conn,
            "resources",
            "workspace_id = ?1",
            Some("w1"),
            &flipped,
        )
        .unwrap();

        assert_eq!(
            order_of(&conn, "resources", "workspace_id = 'w1'"),
            ["r2", "r1"]
        );
        assert_eq!(
            order_of(&conn, "resources", "workspace_id = 'w2'"),
            ["s1", "s2"],
            "the other workspace must be untouched"
        );

        // And w1's list is not accepted as w2's, since those ids are out of scope.
        assert!(apply_manual_order(
            &mut conn,
            "resources",
            "workspace_id = ?1",
            Some("w2"),
            &flipped
        )
        .is_err());
    }

    /// Global scripts live under `workspace_id IS NULL`, a separate list from any
    /// workspace's, and reordering one must not disturb the other.
    #[test]
    fn global_and_scoped_script_lists_order_independently() {
        let mut conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'One');
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('g1', NULL, 'G1', 'cmd', 'echo 1', 0);
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('g2', NULL, 'G2', 'cmd', 'echo 2', 1);
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('w1a', 'w1', 'A', 'cmd', 'echo 3', 0);
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content, sort_order)
                 VALUES ('w1b', 'w1', 'B', 'cmd', 'echo 4', 1);",
        )
        .unwrap();

        apply_manual_order(
            &mut conn,
            "automation_scripts",
            "workspace_id IS NULL",
            None,
            &["g2".to_string(), "g1".to_string()],
        )
        .unwrap();

        assert_eq!(
            order_of(&conn, "automation_scripts", "workspace_id IS NULL"),
            ["g2", "g1"]
        );
        assert_eq!(
            order_of(&conn, "automation_scripts", "workspace_id = 'w1'"),
            ["w1a", "w1b"],
            "the workspace's own scripts must be untouched"
        );
    }

    #[test]
    fn deleting_a_workspace_collects_its_cascaded_ids() {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'Payments');
             INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES ('r1', 'w1', 'folder', 'Repo', 'C:\\src\\payments');
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
                 VALUES ('s1', 'w1', 'Deploy', 'cmd', 'echo deploy');
             INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
                 VALUES ('s2', NULL, 'Global cleanup', 'cmd', 'echo clean');",
        )
        .unwrap();

        let mut ids = workspace_cascade_ids(&conn, "w1").unwrap();
        ids.sort();
        // The workspace, its resource and its scoped script — but not the
        // global script, which survives the cascade.
        assert_eq!(ids, vec!["r1", "s1", "w1"]);
    }
}
