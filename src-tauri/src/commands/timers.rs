//! Timers backend domain: timer session logging, per-workspace and batched time
//! aggregation, workspace reset markers, and native completion notifications.

use std::collections::HashMap;

use rusqlite::params;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tokio::task::spawn_blocking;

use crate::db::Db;
use crate::models::{NewTimerLog, TimerLog};

use super::lock_db;

const VALID_SESSION_TYPES: &[&str] = &["stopwatch", "pomodoro"];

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
