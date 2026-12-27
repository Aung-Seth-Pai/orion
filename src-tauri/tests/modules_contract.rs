//! Contract tests for the backend modular workspace engine (`orion_lib::modules`),
//! database startup module-default initialization (`db::open_at_path`), and
//! Personal Backup export/restore module handling (`commands::export_all_data_from_conn`
//! / `commands::import_data_into_conn`).

use std::path::PathBuf;

use orion_lib::ai::{embedding_to_blob, EMBEDDING_DIM};
use orion_lib::commands::{
    export_all_data_from_conn, import_data_into_conn, search_keyword_for_modules_in_conn,
    search_semantic_in_conn,
};
use orion_lib::crypto;
use orion_lib::db::{self, SCHEMA_VERSION};
use orion_lib::modules::{
    enabled_modules, ensure_module_defaults, has_automation_data, is_module_enabled,
    EnabledModules, ModuleId, AUTOMATION_MODULE_KEY, TASKS_MODULE_KEY,
};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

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

fn read_setting(conn: &Connection, key: &str) -> Option<String> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
    .expect("app_settings query must succeed")
}

/// Builds an on-disk v0.7-style database (schema v3, no `module.*.enabled` keys)
/// and executes `seed` to populate legacy rows before v0.8 startup opens it.
fn create_legacy_v07_db_at(path: &std::path::Path, seed: impl FnOnce(&Connection)) {
    let conn = Connection::open(path).expect("raw legacy db must open");
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    db::init_schema(&conn).expect("schema init must succeed");
    // Ensure no module keys exist, mirroring a v0.7 database.
    conn.execute(
        "DELETE FROM app_settings WHERE key IN (?1, ?2)",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();
    seed(&conn);
}

#[test]
fn fresh_on_disk_database_defaults_tasks_on_and_automation_off() {
    let dir = TempDbDir::new("orion-modules-fresh");
    let conn = db::open_at_path(&dir.db_path()).expect("fresh db must open");

    assert_eq!(read_setting(&conn, TASKS_MODULE_KEY).as_deref(), Some("true"));
    assert_eq!(
        read_setting(&conn, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert!(is_module_enabled(&conn, ModuleId::Tasks));
    assert!(!is_module_enabled(&conn, ModuleId::Automation));
    assert_eq!(
        enabled_modules(&conn),
        EnabledModules {
            tasks: true,
            automation: false,
        }
    );
}

#[test]
fn v07_database_without_developer_data_sets_automation_off_and_tasks_on() {
    let dir = TempDbDir::new("orion-modules-v07-calm");
    let path = dir.db_path();
    create_legacy_v07_db_at(&path, |conn| {
        conn.execute(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'Everyday')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO resources (id, workspace_id, type, title, target_path)
             VALUES ('r1', 'w1', 'link', 'Docs', 'https://example.com')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tasks (id, workspace_id, title) VALUES ('k1', 'w1', 'Read docs')",
            [],
        )
        .unwrap();
        // Default IDE "code" and blank interpreter paths must NOT trigger auto-enable.
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES
                ('default_ide', 'code'),
                ('python_path', '   '),
                ('node_path', '')",
            [],
        )
        .unwrap();
    });

    let conn = db::open_at_path(&path).expect("v0.7 calm db must open");
    assert!(!has_automation_data(&conn).unwrap());
    assert_eq!(read_setting(&conn, TASKS_MODULE_KEY).as_deref(), Some("true"));
    assert_eq!(
        read_setting(&conn, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert!(!is_module_enabled(&conn, ModuleId::Automation));
}

#[test]
fn v07_upgrade_auto_enables_automation_for_every_developer_data_trigger() {
    type SeedCase = (&'static str, fn(&Connection));
    let cases: &[SeedCase] = &[
        ("workspace_script", |conn| {
            conn.execute("INSERT INTO workspaces (id, name) VALUES ('w1', 'Dev')", [])
                .unwrap();
            conn.execute(
                "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
                 VALUES ('s1', 'w1', 'Build', 'python', 'print(1)')",
                [],
            )
            .unwrap();
        }),
        ("global_script", |conn| {
            conn.execute(
                "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
                 VALUES ('s1', NULL, 'Global', 'node', 'console.log(1)')",
                [],
            )
            .unwrap();
        }),
        ("workspace_env_var", |conn| {
            conn.execute("INSERT INTO workspaces (id, name) VALUES ('w1', 'Dev')", [])
                .unwrap();
            conn.execute(
                "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
                 VALUES ('e1', 'w1', 'API_KEY', 'secret')",
                [],
            )
            .unwrap();
        }),
        ("custom_python_path", |conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('python_path', '/opt/venv/bin/python3')",
                [],
            )
            .unwrap();
        }),
        ("custom_node_path", |conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('node_path', 'C:\\tools\\node.exe')",
                [],
            )
            .unwrap();
        }),
        ("custom_default_ide", |conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('default_ide', 'cursor')",
                [],
            )
            .unwrap();
        }),
    ];

    for &(label, seed) in cases {
        let dir = TempDbDir::new(&format!("orion-modules-trigger-{label}"));
        let path = dir.db_path();
        create_legacy_v07_db_at(&path, seed);

        let conn = db::open_at_path(&path)
            .unwrap_or_else(|e| panic!("opening v0.7 db for trigger {label} failed: {e}"));

        assert_eq!(
            read_setting(&conn, AUTOMATION_MODULE_KEY).as_deref(),
            Some("true"),
            "trigger `{label}` must auto-enable module.automation.enabled"
        );
        assert!(
            is_module_enabled(&conn, ModuleId::Automation),
            "trigger `{label}` must report Automation enabled"
        );
        assert_eq!(
            read_setting(&conn, TASKS_MODULE_KEY).as_deref(),
            Some("true"),
            "trigger `{label}` must default Tasks ON"
        );
    }
}

#[test]
fn explicit_module_settings_are_never_overwritten_on_subsequent_startups() {
    let dir = TempDbDir::new("orion-modules-explicit");
    let path = dir.db_path();

    {
        let conn = db::open_at_path(&path).unwrap();
        // Add scripts AND explicitly turn Automation OFF and Tasks OFF.
        conn.execute("INSERT INTO workspaces (id, name) VALUES ('w1', 'Dev')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
             VALUES ('s1', 'w1', 'Deploy', 'python', 'print(1)')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, 'false')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![AUTOMATION_MODULE_KEY],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, 'false')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![TASKS_MODULE_KEY],
        )
        .unwrap();
    }

    // Reopening the database must respect explicit OFF even though scripts exist.
    let reopened = db::open_at_path(&path).unwrap();
    assert_eq!(
        read_setting(&reopened, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_setting(&reopened, TASKS_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert!(!is_module_enabled(&reopened, ModuleId::Automation));
    assert!(!is_module_enabled(&reopened, ModuleId::Tasks));

    // Re-running ensure_module_defaults directly is also idempotent.
    ensure_module_defaults(&reopened).unwrap();
    assert!(!is_module_enabled(&reopened, ModuleId::Automation));
    assert!(!is_module_enabled(&reopened, ModuleId::Tasks));
}

#[test]
fn unset_and_malformed_setting_values_fall_back_safely_to_module_defaults() {
    let conn = db::open_in_memory().unwrap();

    // Unset keys in an in-memory DB fall back to canonical defaults.
    assert!(is_module_enabled(&conn, ModuleId::Tasks));
    assert!(!is_module_enabled(&conn, ModuleId::Automation));

    // Malformed values fall back safely without erroring.
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, 'not-a-bool'), (?2, '1')",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();
    assert!(is_module_enabled(&conn, ModuleId::Tasks));
    assert!(!is_module_enabled(&conn, ModuleId::Automation));

    // Explicit whitespace-padded valid booleans parse cleanly.
    conn.execute(
        "UPDATE app_settings SET value = ' false ' WHERE key = ?1",
        params![TASKS_MODULE_KEY],
    )
    .unwrap();
    conn.execute(
        "UPDATE app_settings SET value = ' true ' WHERE key = ?1",
        params![AUTOMATION_MODULE_KEY],
    )
    .unwrap();
    assert!(!is_module_enabled(&conn, ModuleId::Tasks));
    assert!(is_module_enabled(&conn, ModuleId::Automation));
}

const LEGACY_V0_SCHEMA_FOR_MODULES: &str = "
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

fn create_legacy_schema_db_at(path: &std::path::Path, version: i64, with_dev_data: bool) {
    // Ensure sqlite-vec is registered before opening a raw connection that may create vec_items.
    let _ = db::open_in_memory_raw().expect("vector extension registration must succeed");
    let conn = Connection::open(path).expect("raw legacy db must open");
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();

    if version < 3 {
        conn.execute_batch(LEGACY_V0_SCHEMA_FOR_MODULES).unwrap();
        if version >= 1 {
            conn.execute_batch(
                "ALTER TABLE workspaces ADD COLUMN timer_reset_at INTEGER DEFAULT 0;",
            )
            .unwrap();
        }
        if version >= 2 {
            conn.execute_batch(&format!(
                "CREATE VIRTUAL TABLE vec_items USING vec0(
                    item_id TEXT PRIMARY KEY,
                    item_type TEXT,
                    embedding float[{EMBEDDING_DIM}]
                );"
            ))
            .unwrap();
        }
        conn.pragma_update(None, "user_version", version).unwrap();
    } else {
        db::init_schema(&conn).unwrap();
    }

    conn.execute(
        "INSERT INTO workspaces (id, name, color) VALUES ('w1', 'Main', '#38bdf8')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path)
         VALUES ('r1', 'w1', 'link', 'Docs', 'https://example.com')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks (id, workspace_id, title) VALUES ('k1', 'w1', 'Plan')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO timer_logs (id, workspace_id, duration_seconds, session_type, started_at)
         VALUES ('t1', 'w1', 600, 'stopwatch', '2026-01-01 09:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES ('theme', 'ember')",
        [],
    )
    .unwrap();

    if with_dev_data {
        conn.execute(
            "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
             VALUES ('s1', 'w1', 'Deploy', 'python', 'print(1)')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
             VALUES ('e1', 'w1', 'API_TOKEN', 'secret')",
            [],
        )
        .unwrap();
    }

    if version >= 2 {
        let vec = vec![0.2f32; EMBEDDING_DIM];
        conn.execute(
            "INSERT INTO vec_items (item_id, item_type, embedding) VALUES ('w1', 'workspace', ?1)",
            params![embedding_to_blob(&vec)],
        )
        .unwrap();
    }
}

#[test]
fn opening_v0_to_v3_on_disk_databases_migrates_and_initializes_module_defaults() {
    for version in 0..=3 {
        for with_dev_data in [false, true] {
            let dir = TempDbDir::new(&format!("orion-migrate-v{version}-dev-{with_dev_data}"));
            let path = dir.db_path();
            create_legacy_schema_db_at(&path, version, with_dev_data);

            let conn = db::open_at_path(&path).unwrap_or_else(|e| {
                panic!("opening schema v{version} (dev={with_dev_data}) failed: {e}")
            });

            let current_version: i64 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(current_version, SCHEMA_VERSION);

            // Existing user data survives migration intact.
            assert_eq!(read_setting(&conn, "theme").as_deref(), Some("ember"));
            let ws_name: String = conn
                .query_row("SELECT name FROM workspaces WHERE id = 'w1'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(ws_name, "Main");

            // Module defaults reflect presence/absence of legacy developer data.
            assert_eq!(read_setting(&conn, TASKS_MODULE_KEY).as_deref(), Some("true"));
            assert_eq!(
                read_setting(&conn, AUTOMATION_MODULE_KEY).as_deref(),
                Some(if with_dev_data { "true" } else { "false" })
            );
            assert_eq!(is_module_enabled(&conn, ModuleId::Automation), with_dev_data);
            assert!(is_module_enabled(&conn, ModuleId::Tasks));
        }
    }
}

#[test]
fn personal_backup_export_captures_all_tables_and_module_settings_when_modules_are_off() {
    let dir = TempDbDir::new("orion-backup-export-modules-off");
    let conn = db::open_at_path(&dir.db_path()).unwrap();

    conn.execute(
        "INSERT INTO workspaces (id, name, color) VALUES ('w1', 'Full Backup', '#6366f1')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path)
         VALUES ('r1', 'w1', 'link', 'Home', 'https://example.com')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES
             ('s1', 'w1', 'Build', 'python', 'print(1)'),
             ('s2', NULL, 'Global Clean', 'node', 'console.log(1)')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO timer_logs (id, workspace_id, duration_seconds, session_type, started_at)
         VALUES ('t1', 'w1', 1500, 'pomodoro', '2026-01-01 09:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks (id, workspace_id, title, is_completed)
         VALUES ('k1', 'w1', 'Hidden Task', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES ('e1', 'w1', 'DEPLOY_SECRET', 'super-secret-value')",
        [],
    )
    .unwrap();
    // Explicitly disable both optional modules while retaining developer settings.
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES
            (?1, 'false'),
            (?2, 'false'),
            ('theme', 'almanac'),
            ('default_ide', 'cursor'),
            ('python_path', '/opt/venv/bin/python3'),
            ('node_path', '/opt/node/bin/node')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();

    let plain = export_all_data_from_conn(&conn, None).expect("plaintext export must succeed");
    let parsed: Value = serde_json::from_str(&plain).unwrap();
    assert_eq!(parsed["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["resources"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["automationScripts"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["timerLogs"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["workspaceEnvVars"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["appSettings"][TASKS_MODULE_KEY], "false");
    assert_eq!(parsed["appSettings"][AUTOMATION_MODULE_KEY], "false");
    assert_eq!(parsed["appSettings"]["theme"], "almanac");
    assert_eq!(parsed["appSettings"]["default_ide"], "cursor");
    assert_eq!(parsed["appSettings"]["python_path"], "/opt/venv/bin/python3");
    assert_eq!(parsed["appSettings"]["node_path"], "/opt/node/bin/node");

    // Encrypted export also captures appSettings without leaking plaintext.
    let sealed =
        export_all_data_from_conn(&conn, Some("backup-passphrase")).expect("encrypted export must succeed");
    assert!(!sealed.contains("super-secret-value"));
    assert!(!sealed.contains("module.automation.enabled"));
    let opened = crypto::decrypt_backup(&sealed, "backup-passphrase").unwrap();
    let opened_json: Value = serde_json::from_str(&opened).unwrap();
    assert_eq!(opened_json["appSettings"][TASKS_MODULE_KEY], "false");
    assert_eq!(opened_json["appSettings"][AUTOMATION_MODULE_KEY], "false");
}

#[test]
fn restoring_v07_backup_with_developer_data_auto_enables_automation() {
    let base_ws = json!([
        {
            "id": "w1",
            "name": "Dev Hub",
            "color": "#38bdf8",
            "icon": null,
            "sortOrder": 0,
            "createdAt": "2026-01-01 00:00:00",
            "timerResetAt": 0
        }
    ]);

    let cases: Vec<(&str, Value)> = vec![
        (
            "workspace_script",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [{
                    "id": "s1",
                    "workspaceId": "w1",
                    "title": "Build",
                    "scriptType": "python",
                    "scriptContent": "print(1)",
                    "sortOrder": 0,
                    "createdAt": "2026-01-01 00:00:00"
                }],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": []
            }),
        ),
        (
            "global_script",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [{
                    "id": "s-global",
                    "workspaceId": null,
                    "title": "Global Helper",
                    "scriptType": "node",
                    "scriptContent": "console.log(1)",
                    "sortOrder": 0,
                    "createdAt": "2026-01-01 00:00:00"
                }],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": []
            }),
        ),
        (
            "env_var",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": [{
                    "id": "e1",
                    "workspaceId": "w1",
                    "envKey": "API_TOKEN",
                    "envValue": "secret"
                }]
            }),
        ),
        (
            "custom_default_ide",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": [],
                "appSettings": {
                    "default_ide": "cursor"
                }
            }),
        ),
        (
            "custom_python_path",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": [],
                "appSettings": {
                    "python_path": "/opt/venv/bin/python3"
                }
            }),
        ),
        (
            "custom_node_path",
            json!({
                "version": 2,
                "exportedAt": "2026-01-01 00:00:00",
                "workspaces": base_ws,
                "resources": [],
                "automationScripts": [],
                "timerLogs": [],
                "tasks": [],
                "workspaceEnvVars": [],
                "appSettings": {
                    "node_path": "C:\\tools\\node.exe"
                }
            }),
        ),
    ];

    for (label, backup_json) in cases {
        let dir = TempDbDir::new(&format!("orion-restore-v07-{label}"));
        let mut dst = db::open_at_path(&dir.db_path()).unwrap();
        // Fresh v0.8 DB starts with Automation OFF.
        assert_eq!(
            read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
            Some("false")
        );

        let payload_str = backup_json.to_string();
        import_data_into_conn(&mut dst, payload_str.clone(), None)
            .unwrap_or_else(|e| panic!("restoring v0.7 backup ({label}) failed: {e}"));

        assert_eq!(
            read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
            Some("true"),
            "v0.7 backup restore ({label}) must auto-enable Automation"
        );
        assert_eq!(
            read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
            Some("true"),
            "v0.7 backup restore ({label}) must default Tasks ON"
        );
        assert!(is_module_enabled(&dst, ModuleId::Automation));

        // Verify encrypted v0.7 restore produces the same auto-detection result
        // (run once to avoid 6x redundant Argon2id KDF derivations in debug tests).
        if label == "workspace_script" {
            let dir_enc = TempDbDir::new(&format!("orion-restore-v07-enc-{label}"));
            let mut dst_enc = db::open_at_path(&dir_enc.db_path()).unwrap();
            let sealed = crypto::encrypt_backup(&payload_str, "v07-pass").unwrap();
            import_data_into_conn(&mut dst_enc, sealed, Some("v07-pass")).unwrap();
            assert_eq!(
                read_setting(&dst_enc, AUTOMATION_MODULE_KEY).as_deref(),
                Some("true"),
                "encrypted v0.7 backup restore ({label}) must auto-enable Automation"
            );
        }
    }
}

#[test]
fn restoring_v07_backup_without_developer_data_sets_automation_off() {
    let dir = TempDbDir::new("orion-restore-v07-calm");
    let mut dst = db::open_at_path(&dir.db_path()).unwrap();

    // Seed target DB with Automation previously enabled and custom IDE set.
    dst.execute(
        "INSERT INTO app_settings (key, value) VALUES
            (?1, 'true'),
            (?2, 'false'),
            ('default_ide', 'cursor')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![AUTOMATION_MODULE_KEY, TASKS_MODULE_KEY],
    )
    .unwrap();

    // Case 1: Calm v0.7 backup omitting appSettings entirely.
    let calm_v07_no_settings = json!({
        "version": 2,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [{
            "id": "w1",
            "name": "Reading",
            "color": null,
            "icon": null,
            "sortOrder": 0,
            "createdAt": "2026-01-01 00:00:00",
            "timerResetAt": 0
        }],
        "resources": [{
            "id": "r1",
            "workspaceId": "w1",
            "type": "link",
            "title": "Blog",
            "targetPath": "https://example.com",
            "preferredApp": "default",
            "profileName": null,
            "sortOrder": 0,
            "createdAt": "2026-01-01 00:00:00"
        }],
        "automationScripts": [],
        "timerLogs": [],
        "tasks": [{
            "id": "k1",
            "workspaceId": "w1",
            "title": "Read chapter 1",
            "isCompleted": false,
            "createdAt": "2026-01-01 00:00:00"
        }],
        "workspaceEnvVars": []
    })
    .to_string();

    import_data_into_conn(&mut dst, calm_v07_no_settings, None).unwrap();
    assert_eq!(
        read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
        Some("true")
    );
    assert_eq!(read_setting(&dst, "default_ide"), None);

    // Case 2: Calm v0.7 backup with default IDE "code" and blank interpreter paths.
    let calm_v07_default_settings = json!({
        "version": 2,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [{
            "id": "w2",
            "name": "Notes",
            "color": null,
            "icon": null,
            "sortOrder": 0,
            "createdAt": "2026-01-01 00:00:00",
            "timerResetAt": 0
        }],
        "resources": [],
        "automationScripts": [],
        "timerLogs": [],
        "tasks": [],
        "workspaceEnvVars": [],
        "appSettings": {
            "theme": "ember",
            "default_ide": "code",
            "python_path": "  ",
            "node_path": ""
        }
    })
    .to_string();

    import_data_into_conn(&mut dst, calm_v07_default_settings, None).unwrap();
    assert_eq!(
        read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
        Some("true")
    );
    assert_eq!(read_setting(&dst, "theme").as_deref(), Some("ember"));
}

#[test]
fn restoring_v08_backup_preserves_explicit_module_toggles_verbatim() {
    // Source DB 1: Automation and Tasks explicitly OFF even though scripts, env vars, and custom IDE exist.
    let src_dir = TempDbDir::new("orion-v08-roundtrip-off");
    let src = db::open_at_path(&src_dir.db_path()).unwrap();
    src.execute(
        "INSERT INTO workspaces (id, name) VALUES ('w1', 'Quiet Dev')",
        [],
    )
    .unwrap();
    src.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES ('s1', 'w1', 'Build', 'python', 'print(1)')",
        [],
    )
    .unwrap();
    src.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES ('e1', 'w1', 'TOKEN', 'val')",
        [],
    )
    .unwrap();
    src.execute(
        "INSERT INTO tasks (id, workspace_id, title) VALUES ('k1', 'w1', 'Task')",
        [],
    )
    .unwrap();
    src.execute(
        "INSERT INTO app_settings (key, value) VALUES
            (?1, 'false'),
            (?2, 'false'),
            ('default_ide', 'cursor'),
            ('theme', 'nebula')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();

    let v08_off_backup = export_all_data_from_conn(&src, None).unwrap();

    // Target DB starts with BOTH modules enabled.
    let dst_dir = TempDbDir::new("orion-v08-restore-off");
    let mut dst = db::open_at_path(&dst_dir.db_path()).unwrap();
    dst.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, 'true'), (?2, 'true')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();

    let summary = import_data_into_conn(&mut dst, v08_off_backup, None).unwrap();
    assert_eq!(summary.scripts, 1);
    assert_eq!(summary.env_vars, 1);
    assert_eq!(summary.tasks, 1);

    // Explicit OFF toggles from the v0.8 backup must be preserved verbatim.
    assert_eq!(
        read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(read_setting(&dst, "default_ide").as_deref(), Some("cursor"));
    assert_eq!(read_setting(&dst, "theme").as_deref(), Some("nebula"));
    assert_eq!(
        enabled_modules(&dst),
        EnabledModules {
            tasks: false,
            automation: false,
        }
    );

    // Source DB 2: Automation explicitly ON even with zero developer data.
    let src2_dir = TempDbDir::new("orion-v08-roundtrip-on");
    let src2 = db::open_at_path(&src2_dir.db_path()).unwrap();
    src2.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, 'true'), (?2, 'true')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();
    let v08_on_backup = export_all_data_from_conn(&src2, Some("pw")).unwrap();

    import_data_into_conn(&mut dst, v08_on_backup, Some("pw")).unwrap();
    assert_eq!(
        read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
        Some("true")
    );
    assert_eq!(
        read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
        Some("true")
    );
}

#[test]
fn failed_backup_restore_leaves_existing_module_settings_untouched() {
    let dir = TempDbDir::new("orion-restore-fail-preserves-modules");
    let mut dst = db::open_at_path(&dir.db_path()).unwrap();
    dst.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, 'false'), (?2, 'true')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![TASKS_MODULE_KEY, AUTOMATION_MODULE_KEY],
    )
    .unwrap();

    let sealed = crypto::encrypt_backup(
        r#"{"version":2,"exportedAt":"2026-01-01","workspaces":[],"resources":[],"automationScripts":[],"timerLogs":[]}"#,
        "real-password",
    )
    .unwrap();

    assert!(import_data_into_conn(&mut dst, sealed, Some("wrong-password")).is_err());
    assert!(import_data_into_conn(&mut dst, "{not-json".to_string(), None).is_err());

    assert_eq!(
        read_setting(&dst, TASKS_MODULE_KEY).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_setting(&dst, AUTOMATION_MODULE_KEY).as_deref(),
        Some("true")
    );
}

fn seed_searchable_workspace_and_scripts(conn: &Connection) {
    conn.execute(
        "INSERT INTO workspaces (id, name) VALUES ('w1', 'Deploy Hub')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path)
         VALUES ('r1', 'w1', 'link', 'Deploy Docs', 'https://example.com/deploy')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
         VALUES
             ('s1', 'w1', 'Deploy Release', 'python', 'print(1)'),
             ('s2', NULL, 'Deploy Global', 'node', 'console.log(1)')",
        [],
    )
    .unwrap();
}

fn set_module_setting(conn: &Connection, key: &str, value: &str) {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .unwrap();
}

#[test]
fn search_keyword_omits_scripts_when_automation_is_off_and_restores_when_on() {
    let conn = db::open_in_memory().unwrap();
    seed_searchable_workspace_and_scripts(&conn);
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "false");

    let off_hits = search_keyword_for_modules_in_conn(&conn, "Deploy").unwrap();
    assert_eq!(
        off_hits
            .iter()
            .map(|r| (r.item_type.as_str(), r.title.as_str()))
            .collect::<Vec<_>>(),
        vec![("link", "Deploy Docs"), ("workspace", "Deploy Hub")]
    );
    assert!(
        off_hits.iter().all(|r| r.item_type != "script"),
        "scripts must never appear in unscoped keyword search when Automation is OFF"
    );

    // Turning Automation ON immediately restores both workspace and global scripts.
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "true");
    let on_hits = search_keyword_for_modules_in_conn(&conn, "Deploy").unwrap();
    assert_eq!(
        on_hits
            .iter()
            .map(|r| (r.item_type.as_str(), r.title.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("link", "Deploy Docs"),
            ("script", "Deploy Global"),
            ("workspace", "Deploy Hub"),
            ("script", "Deploy Release"),
        ]
    );
}

#[test]
fn search_script_scope_returns_inert_notice_when_automation_is_off_and_results_when_on() {
    let conn = db::open_in_memory().unwrap();
    seed_searchable_workspace_and_scripts(&conn);
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "false");

    // Both bare `/script` and `/script <query>` (any casing) return a single inert notice.
    for query in ["/script", "/script deploy", "/SCRIPT release"] {
        let hits = search_keyword_for_modules_in_conn(&conn, query).unwrap();
        assert_eq!(
            hits.len(),
            1,
            "query `{query}` should return exactly one inert notice"
        );
        let notice = &hits[0];
        assert_eq!(notice.item_type, "notice");
        assert_eq!(notice.action, "none");
        assert!(
            notice.title.contains("Automation & Developer Tools"),
            "notice title should name Automation & Developer Tools: {}",
            notice.title
        );
        assert!(
            notice.title.contains("Settings → Modules")
                || notice.subtitle.contains("Settings → Modules"),
            "notice should direct user to Settings → Modules: title={}, subtitle={}",
            notice.title,
            notice.subtitle
        );
        assert_eq!(notice.subtitle, "Settings → Modules");
    }

    // Turning Automation ON restores normal `/script` results.
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "true");
    let all_scripts = search_keyword_for_modules_in_conn(&conn, "/script").unwrap();
    assert_eq!(all_scripts.len(), 2);
    assert!(all_scripts.iter().all(|r| r.item_type == "script"));

    let filtered = search_keyword_for_modules_in_conn(&conn, "/script release").unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, "s1");
    assert_eq!(filtered[0].action, "execute_script");
}

#[test]
fn search_semantic_omits_scripts_without_deleting_vectors_and_restores_immediately_when_on() {
    let conn = db::open_in_memory().unwrap();
    seed_searchable_workspace_and_scripts(&conn);

    // Seed 14 scripts with vectors closer to the query than the workspace/link so
    // we also prove disabled script vectors never crowd out non-script semantic hits.
    let unit = |a: f32, b: f32| {
        let mut v = vec![0f32; EMBEDDING_DIM];
        v[0] = a;
        v[1] = b;
        embedding_to_blob(&v)
    };
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES
            ('s1', 'script', ?1),
            ('s2', 'script', ?1),
            ('w1', 'workspace', ?2),
            ('r1', 'link', ?2)",
        params![unit(1.0, 0.0), unit(0.6, 0.8)],
    )
    .unwrap();
    for i in 0..12 {
        let id = format!("s-extra-{i}");
        conn.execute(
            "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
             VALUES (?1, 'w1', ?2, 'python', 'print(1)')",
            params![id, format!("Extra Script {i}")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, 'script', ?2)",
            params![id, unit(1.0, 0.0)],
        )
        .unwrap();
    }

    let initial_vec_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM vec_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(initial_vec_count, 16);

    // Automation OFF: semantic search omits all scripts, still surfaces workspace/link,
    // and leaves vec_items completely untouched.
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "false");
    let query_blob = unit(1.0, 0.0);
    let off_hits = search_semantic_in_conn(&conn, &query_blob).unwrap();
    assert!(
        off_hits.iter().all(|r| r.item_type != "script"),
        "semantic search must omit scripts when Automation is OFF: {off_hits:?}"
    );
    let off_ids: Vec<&str> = off_hits.iter().map(|r| r.id.as_str()).collect();
    assert!(off_ids.contains(&"w1"));
    assert!(off_ids.contains(&"r1"));

    let vec_count_after_off: i64 = conn
        .query_row("SELECT COUNT(*) FROM vec_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        vec_count_after_off, initial_vec_count,
        "toggling/searching with Automation OFF must never delete vec_items rows"
    );

    // Automation ON: previously indexed scripts immediately return without reindexing.
    set_module_setting(&conn, AUTOMATION_MODULE_KEY, "true");
    let on_hits = search_semantic_in_conn(&conn, &query_blob).unwrap();
    assert!(
        on_hits.iter().any(|r| r.item_type == "script"),
        "re-enabling Automation must immediately return previously indexed scripts"
    );
    assert_eq!(on_hits.len(), 12, "semantic results stay capped at SEMANTIC_LIMIT");
}
