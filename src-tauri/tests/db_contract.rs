//! Characterization contract pinning expectation E2 (preserve):
//! Existing `data.db` SQLite databases (schema v0–v3) open and migrate cleanly
//! with `sqlite-vec` registered before `Connection::open`, without losing
//! workspaces, resources, scripts, timers, tasks, env vars, or settings.

use std::path::PathBuf;

use orion_lib::ai::{embedding_to_blob, EMBEDDING_DIM};
use orion_lib::db::{self, SCHEMA_VERSION};
use rusqlite::{params, Connection};

struct TempDbDir(PathBuf);

impl TempDbDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir must be creatable");
        Self(dir)
    }

    fn db_path(&self) -> PathBuf {
        self.0.join("data.db")
    }
}

impl Drop for TempDbDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn schema_version(conn: &Connection) -> i64 {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("PRAGMA user_version must succeed")
}

fn unit_vector_blob(a: f32, b: f32) -> Vec<u8> {
    let mut v = vec![0f32; EMBEDDING_DIM];
    v[0] = a;
    v[1] = b;
    embedding_to_blob(&v)
}

fn seed_all_seven_tables_v0_to_v2(conn: &Connection) {
    conn.execute(
        "INSERT INTO workspaces (id, name, color, icon, sort_order, created_at)
         VALUES ('w1', 'Core', '#38bdf8', 'code', 1, '2026-01-01 00:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (
             id, workspace_id, type, title, target_path,
             preferred_app, profile_name, sort_order, created_at
         ) VALUES (
             'r1', 'w1', 'link', 'Docs', 'https://example.com',
             'chrome', 'Work', 0, '2026-01-01 00:00:00'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO automation_scripts (
             id, workspace_id, title, script_type, script_content, sort_order, created_at
         ) VALUES
             ('s1', 'w1', 'Build', 'powershell', 'Write-Host build', 0, '2026-01-01 00:00:00'),
             ('s2', NULL, 'Global Python', 'python', 'print(1)', 1, '2026-01-01 00:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO timer_logs (
             id, workspace_id, duration_seconds, session_type, started_at, ended_at
         ) VALUES (
             't1', 'w1', 1500, 'pomodoro', '2026-01-01 09:00:00', '2026-01-01 09:25:00'
         )",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks (id, workspace_id, title, is_completed, created_at)
         VALUES ('k1', 'w1', 'Ship release', 1, '2026-01-01 00:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES ('e1', 'w1', 'API_TOKEN', 'secret-value')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES ('theme', 'nebula')",
        [],
    )
    .unwrap();
}

fn assert_all_seven_tables_intact(conn: &Connection, expected_timer_reset_at: i64) {
    let (ws_name, reset_at): (String, i64) = conn
        .query_row(
            "SELECT name, timer_reset_at FROM workspaces WHERE id = 'w1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(ws_name, "Core");
    assert_eq!(reset_at, expected_timer_reset_at);

    let (res_title, res_profile): (String, Option<String>) = conn
        .query_row(
            "SELECT title, profile_name FROM resources WHERE id = 'r1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(res_title, "Docs");
    assert_eq!(res_profile.as_deref(), Some("Work"));

    let scripts: Vec<(String, Option<String>, String)> = conn
        .prepare("SELECT id, workspace_id, script_type FROM automation_scripts ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        scripts,
        vec![
            ("s1".to_string(), Some("w1".to_string()), "powershell".to_string()),
            ("s2".to_string(), None, "python".to_string()),
        ]
    );

    let (duration, session_type): (i64, String) = conn
        .query_row(
            "SELECT duration_seconds, session_type FROM timer_logs WHERE id = 't1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(duration, 1500);
    assert_eq!(session_type, "pomodoro");

    let (task_title, completed): (String, i64) = conn
        .query_row(
            "SELECT title, is_completed FROM tasks WHERE id = 'k1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(task_title, "Ship release");
    assert_eq!(completed, 1);

    let (env_key, env_val): (String, String) = conn
        .query_row(
            "SELECT env_key, env_value FROM workspace_env_vars WHERE id = 'e1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(env_key, "API_TOKEN");
    assert_eq!(env_val, "secret-value");

    let theme: String = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'theme'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(theme, "nebula");
}

const LEGACY_V0_BASE_SCHEMA: &str = "
    CREATE TABLE workspaces (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        color TEXT,
        icon TEXT,
        sort_order INTEGER DEFAULT 0,
        created_at DATETIME DEFAULT CURRENT_TIMESTAMP
    );
    CREATE TABLE resources (
        id TEXT PRIMARY KEY,
        workspace_id TEXT NOT NULL,
        type TEXT NOT NULL CHECK(type IN ('link', 'folder')),
        title TEXT NOT NULL,
        target_path TEXT NOT NULL,
        preferred_app TEXT DEFAULT 'default',
        profile_name TEXT,
        sort_order INTEGER DEFAULT 0,
        created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
        FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
    );
    CREATE INDEX idx_resources_workspace ON resources(workspace_id);
    CREATE TABLE automation_scripts (
        id TEXT PRIMARY KEY,
        workspace_id TEXT,
        title TEXT NOT NULL,
        script_type TEXT NOT NULL CHECK(script_type IN
            ('powershell', 'cmd', 'python', 'node', 'wsl_bash')),
        script_content TEXT NOT NULL,
        sort_order INTEGER DEFAULT 0,
        created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
        FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
    );
    CREATE TABLE timer_logs (
        id TEXT PRIMARY KEY,
        workspace_id TEXT NOT NULL,
        duration_seconds INTEGER NOT NULL,
        session_type TEXT DEFAULT 'stopwatch' CHECK(session_type IN ('stopwatch', 'pomodoro')),
        started_at DATETIME NOT NULL,
        ended_at DATETIME DEFAULT CURRENT_TIMESTAMP,
        FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
    );
    CREATE TABLE app_settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE tasks (
        id TEXT PRIMARY KEY,
        workspace_id TEXT NOT NULL,
        title TEXT NOT NULL,
        is_completed INTEGER DEFAULT 0,
        created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
        FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
    );
    CREATE TABLE workspace_env_vars (
        id TEXT PRIMARY KEY,
        workspace_id TEXT NOT NULL,
        env_key TEXT NOT NULL,
        env_value TEXT NOT NULL,
        FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
    );
    CREATE UNIQUE INDEX idx_env_vars_workspace_key
        ON workspace_env_vars(workspace_id, env_key);
";

#[test]
fn fresh_database_reaches_schema_version_3_with_sqlite_vec_active() {
    let conn = db::open_in_memory().expect("fresh in-memory db must open");

    assert_eq!(SCHEMA_VERSION, 3);
    assert_eq!(schema_version(&conn), SCHEMA_VERSION);

    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);

    let vec_ver: String = conn
        .query_row("SELECT vec_version()", [], |r| r.get(0))
        .expect("sqlite-vec extension must be registered before open");
    assert!(vec_ver.starts_with('v'), "unexpected vec_version: {vec_ver}");

    // Verify vec_items accepts 384-dim embeddings and ranks KNN nearest first.
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["near", "link", unit_vector_blob(1.0, 0.0)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["far", "script", unit_vector_blob(0.0, 1.0)],
    )
    .unwrap();

    let top: String = conn
        .query_row(
            "SELECT item_id FROM vec_items WHERE embedding MATCH ?1 AND k = 1 ORDER BY distance",
            params![unit_vector_blob(1.0, 0.0)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(top, "near");

    // Wrong vector width must still be rejected.
    let bad = embedding_to_blob(&[0.5f32; 8]);
    assert!(conn
        .execute(
            "INSERT INTO vec_items (item_id, item_type, embedding) VALUES ('bad', 'link', ?1)",
            params![bad],
        )
        .is_err());
}

#[test]
fn on_disk_database_sets_wal_fk_busy_timeout_and_survives_reopen() {
    let temp = TempDbDir::new("orion-db-contract");
    let path = temp.db_path();

    {
        let conn = db::open_at_path(&path).expect("on-disk db must initialize");
        assert_eq!(schema_version(&conn), SCHEMA_VERSION);

        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(journal_mode.to_lowercase(), "wal");

        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        let busy_timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(busy_timeout, 5000);

        seed_all_seven_tables_v0_to_v2(&conn);
    }

    let reopened = db::open_at_path(&path).expect("existing on-disk db must reopen cleanly");
    assert_eq!(schema_version(&reopened), SCHEMA_VERSION);
    assert_all_seven_tables_intact(&reopened, 0);
}

#[test]
fn migrates_schema_v0_database_to_v3_without_losing_any_table_data() {
    let conn = db::open_in_memory_raw().unwrap();
    conn.execute_batch(LEGACY_V0_BASE_SCHEMA).unwrap();
    seed_all_seven_tables_v0_to_v2(&conn);
    assert_eq!(schema_version(&conn), 0);

    db::init_schema(&conn).expect("v0 -> v3 migration must succeed");

    assert_eq!(schema_version(&conn), SCHEMA_VERSION);
    assert_all_seven_tables_intact(&conn, 0);

    // vec_items must exist after migrating from v0.
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["w1", "workspace", unit_vector_blob(1.0, 0.0)],
    )
    .expect("vec_items must be usable after v0 -> v3 migration");

    // Cross-platform script types must be storable after v3 removes the CHECK constraint.
    conn.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES ('s3', 'w1', 'Mac Script', 'zsh', 'echo hi')",
        [],
    )
    .expect("v3 migration must drop legacy script_type CHECK constraint");

    // Re-running init_schema on an upgraded v3 database must be a clean no-op.
    db::init_schema(&conn).expect("re-running init_schema at v3 must be idempotent");
    assert_eq!(schema_version(&conn), SCHEMA_VERSION);
}

#[test]
fn migrates_schema_v1_database_to_v3_preserving_timer_reset_and_all_tables() {
    let conn = db::open_in_memory_raw().unwrap();
    conn.execute_batch(LEGACY_V0_BASE_SCHEMA).unwrap();
    conn.execute_batch(
        "ALTER TABLE workspaces ADD COLUMN timer_reset_at INTEGER DEFAULT 0;
         PRAGMA user_version = 1;",
    )
    .unwrap();
    seed_all_seven_tables_v0_to_v2(&conn);
    conn.execute(
        "UPDATE workspaces SET timer_reset_at = 1700000000 WHERE id = 'w1'",
        [],
    )
    .unwrap();
    assert_eq!(schema_version(&conn), 1);

    db::init_schema(&conn).expect("v1 -> v3 migration must succeed");

    assert_eq!(schema_version(&conn), SCHEMA_VERSION);
    assert_all_seven_tables_intact(&conn, 1_700_000_000);
    assert!(conn.prepare("SELECT item_id FROM vec_items").is_ok());

    conn.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES ('s3', NULL, 'Mac Global', 'bash', 'echo ok')",
        [],
    )
    .expect("v3 migration must allow non-Windows script types");
}

#[test]
fn migrates_schema_v2_database_to_v3_preserving_vectors_data_and_cascade_fk() {
    let conn = db::open_in_memory_raw().unwrap();
    conn.execute_batch(LEGACY_V0_BASE_SCHEMA).unwrap();
    conn.execute_batch(&format!(
        "ALTER TABLE workspaces ADD COLUMN timer_reset_at INTEGER DEFAULT 0;
         CREATE VIRTUAL TABLE vec_items USING vec0(
             item_id TEXT PRIMARY KEY,
             item_type TEXT,
             embedding float[{EMBEDDING_DIM}]
         );
         PRAGMA user_version = 2;"
    ))
    .unwrap();
    seed_all_seven_tables_v0_to_v2(&conn);
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["r1", "link", unit_vector_blob(0.8, 0.6)],
    )
    .unwrap();
    assert_eq!(schema_version(&conn), 2);

    db::init_schema(&conn).expect("v2 -> v3 migration must succeed");

    assert_eq!(schema_version(&conn), SCHEMA_VERSION);
    assert_all_seven_tables_intact(&conn, 0);

    // Pre-existing vector index entries must survive the v2 -> v3 migration.
    let vec_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM vec_items WHERE item_id = 'r1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(vec_count, 1);

    // Rebuilt automation_scripts table must preserve ON DELETE CASCADE while keeping global scripts.
    conn.execute("DELETE FROM workspaces WHERE id = 'w1'", [])
        .unwrap();
    let scoped_left: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM automation_scripts WHERE workspace_id = 'w1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let global_left: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM automation_scripts WHERE id = 's2' AND workspace_id IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(scoped_left, 0, "workspace deletion must still cascade to scoped scripts");
    assert_eq!(global_left, 1, "global scripts must remain after workspace deletion");
}

#[test]
fn reopening_schema_v3_database_is_noop_and_keeps_all_data() {
    let conn = db::open_in_memory().unwrap();
    seed_all_seven_tables_v0_to_v2(&conn);
    conn.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES ('s3', 'w1', 'Zsh helper', 'zsh', 'echo hi')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["w1", "workspace", unit_vector_blob(1.0, 0.0)],
    )
    .unwrap();

    db::init_schema(&conn).expect("v3 init_schema must succeed as a no-op");

    assert_eq!(schema_version(&conn), SCHEMA_VERSION);
    let script_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM automation_scripts", [], |r| r.get(0))
        .unwrap();
    let vec_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM vec_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(script_count, 3);
    assert_eq!(vec_count, 1);
}
