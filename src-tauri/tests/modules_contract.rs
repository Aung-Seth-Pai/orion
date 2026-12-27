//! Contract tests for the backend modular workspace engine (`orion_lib::modules`)
//! and database startup module-default initialization (`db::open_at_path`).

use std::path::PathBuf;

use orion_lib::db;
use orion_lib::modules::{
    enabled_modules, ensure_module_defaults, has_automation_data, is_module_enabled,
    EnabledModules, ModuleId, AUTOMATION_MODULE_KEY, TASKS_MODULE_KEY,
};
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
