//! Contract tests for `.orionpack` workspace pack encoding, privacy guarantees,
//! v0.6 Restore safety, filename suggestion, and safe Rust-side file writes.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use orion_lib::commands::{import_data_into_conn, scan_pack_export_from_conn};
use orion_lib::crypto;
use orion_lib::db;
use orion_lib::pack_codec::{
    build_pack_json, suggested_pack_filename, write_pack_to_path, PackExportOptions, PACK_MARKER,
    PACK_VERSION,
};
use orion_lib::path_portability::LocalPathExportMode;
use rusqlite::Connection;
use serde_json::Value;

fn assert_json_keys(value: &Value, expected: &[&str]) {
    let obj = value
        .as_object()
        .unwrap_or_else(|| panic!("expected JSON object, got: {value}"));
    let actual: BTreeSet<&str> = obj.keys().map(String::as_str).collect();
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    assert_eq!(actual, expected, "JSON keys drifted in payload: {value}");
}

fn seed_multi_workspace_db(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, color, icon, sort_order, created_at, timer_reset_at)
         VALUES
             ('w1', 'Learn Guitar', '#38bdf8', 'music', 0, '2026-01-01 00:00:00', 1700001234),
             ('w2', 'Secret Work', '#f43f5e', 'lock', 1, '2026-01-02 00:00:00', 1700005678);

         INSERT INTO resources (
             id, workspace_id, type, title, target_path,
             preferred_app, profile_name, sort_order, created_at
         ) VALUES
             ('r1', 'w1', 'link', 'Chords', 'https://guitar.example/chords', 'chrome', 'AlicePersonal', 0, '2026-01-01 00:00:00'),
             ('r2', 'w1', 'folder', 'Tabs Folder', 'C:\\Users\\alice\\Music\\GuitarTabs', 'default', NULL, 1, '2026-01-01 00:00:00'),
             ('r3', 'w1', 'link', 'Practice PDF', 'file:///C:/Users/alice/Music/scales%20%231.pdf', 'safari', 'MacProfile', 2, '2026-01-01 00:00:00'),
             ('r4', 'w2', 'link', 'Private Jira', 'https://corp.internal/jira', 'edge', 'CorpProfile', 0, '2026-01-02 00:00:00');

         INSERT INTO automation_scripts (
             id, workspace_id, title, script_type, script_content, sort_order, created_at
         ) VALUES
             ('s1', 'w1', 'Metronome', 'python', 'print(\"tick\")', 0, '2026-01-01 00:00:00'),
             ('s2', NULL, 'Global Backup', 'powershell', 'Write-Host global', 0, '2026-01-01 00:00:00'),
             ('s3', 'w2', 'Deploy Prod', 'bash', 'echo deploy', 0, '2026-01-02 00:00:00');

         INSERT INTO timer_logs (
             id, workspace_id, duration_seconds, session_type, started_at, ended_at
         ) VALUES
             ('t1', 'w1', 1500, 'pomodoro', '2026-01-01 09:00:00', '2026-01-01 09:25:00');

         INSERT INTO tasks (id, workspace_id, title, is_completed, created_at)
         VALUES
             ('k1', 'w1', 'Master barre chords', 1, '2026-01-01 00:00:00'),
             ('k2', 'w1', 'Learn fingerpicking', 0, '2026-01-01 00:01:00'),
             ('k3', 'w2', 'Private task', 1, '2026-01-02 00:00:00');

         INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES
             ('e1', 'w1', 'SPOTIFY_TOKEN', 'super-secret-spotify-token-value'),
             ('e2', 'w2', 'PROD_DB_PASSWORD', 'ultra-secret-prod-password');",
    )
    .unwrap();
}

#[test]
fn pack_schema_uses_camel_case_omits_version_and_enforces_all_privacy_defaults() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    let options = PackExportOptions::default();
    assert!(options.include_scripts);
    assert!(options.include_env_keys);
    assert!(!options.include_tasks);
    assert_eq!(options.local_path_mode, LocalPathExportMode::PortableStubs);

    let json_text = build_pack_json(&conn, &["w1".to_string()], &options, None)
        .expect("default plaintext pack export must succeed");
    let parsed: Value = serde_json::from_str(&json_text).unwrap();

    // Exact top-level camelCase keys — deliberately NO `version` or `timerLogs`.
    assert_json_keys(
        &parsed,
        &[
            "orionExport",
            "packVersion",
            "exportedAt",
            "appVersion",
            "sourceOs",
            "workspaces",
            "resources",
            "automationScripts",
            "tasks",
            "envVarKeys",
        ],
    );
    assert!(parsed.get("version").is_none());
    assert!(parsed.get("timerLogs").is_none());
    assert_eq!(parsed["orionExport"], PACK_MARKER);
    assert_eq!(parsed["packVersion"], PACK_VERSION);
    assert!(parsed["exportedAt"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(parsed["appVersion"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(matches!(
        parsed["sourceOs"].as_str(),
        Some("windows" | "macos")
    ));

    // Only selected workspace is included, with no timerResetAt.
    let workspaces = parsed["workspaces"].as_array().unwrap();
    assert_eq!(workspaces.len(), 1);
    assert_json_keys(&workspaces[0], &["id", "name", "color", "icon", "sortOrder"]);
    assert_eq!(workspaces[0]["name"], "Learn Guitar");

    // Resources: browser preference reset to "default", profileName omitted, local paths stubbed.
    let resources = parsed["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 3);
    for r in resources {
        assert_json_keys(
            r,
            &[
                "workspaceId",
                "type",
                "title",
                "targetPath",
                "preferredApp",
                "sortOrder",
            ],
        );
        assert_eq!(r["preferredApp"], "default");
        assert!(r.get("profileName").is_none());
    }
    assert_eq!(resources[0]["targetPath"], "https://guitar.example/chords");
    assert_eq!(resources[1]["targetPath"], "GuitarTabs");
    assert_eq!(resources[2]["targetPath"], "file:scales #1.pdf");

    // Global script and unselected workspace script are excluded.
    let scripts = parsed["automationScripts"].as_array().unwrap();
    assert_eq!(scripts.len(), 1);
    assert_json_keys(
        &scripts[0],
        &[
            "workspaceId",
            "title",
            "scriptType",
            "scriptContent",
            "sortOrder",
        ],
    );
    assert_eq!(scripts[0]["title"], "Metronome");

    // Tasks are off by default.
    assert!(parsed["tasks"].as_array().unwrap().is_empty());

    // Env vars export keys only — never values.
    let env_keys = parsed["envVarKeys"].as_array().unwrap();
    assert_eq!(env_keys.len(), 1);
    assert_json_keys(&env_keys[0], &["workspaceId", "envKey"]);
    assert_eq!(env_keys[0]["envKey"], "SPOTIFY_TOKEN");

    // Belt-and-suspenders privacy check across the entire serialized JSON.
    for forbidden in [
        "super-secret-spotify-token-value",
        "ultra-secret-prod-password",
        "AlicePersonal",
        "MacProfile",
        "CorpProfile",
        "alice",
        "Secret Work",
        "Global Backup",
        "1700001234",
    ] {
        assert!(
            !json_text.contains(forbidden),
            "pack must never leak '{forbidden}': {json_text}"
        );
    }
}

#[test]
fn pack_respects_tasks_scripts_env_keys_and_local_path_modes() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    // Include tasks (must arrive unchecked), exclude scripts & env keys, include full local paths.
    let opts_full = PackExportOptions {
        include_scripts: false,
        include_env_keys: false,
        include_tasks: true,
        local_path_mode: LocalPathExportMode::FullPaths,
    };
    let full_json: Value = serde_json::from_str(
        &build_pack_json(&conn, &["w1".to_string()], &opts_full, None).unwrap(),
    )
    .unwrap();
    assert!(full_json["automationScripts"].as_array().unwrap().is_empty());
    assert!(full_json["envVarKeys"].as_array().unwrap().is_empty());

    let tasks = full_json["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    for t in tasks {
        assert_json_keys(t, &["workspaceId", "title", "isCompleted"]);
        assert_eq!(t["isCompleted"], false, "exported tasks must always be unchecked");
    }

    let resources = full_json["resources"].as_array().unwrap();
    assert_eq!(resources[1]["targetPath"], r"C:\Users\alice\Music\GuitarTabs");
    assert_eq!(
        resources[2]["targetPath"],
        "file:///C:/Users/alice/Music/scales%20%231.pdf"
    );

    // Exclude local items: web links only.
    let opts_exclude = PackExportOptions {
        include_scripts: false,
        include_env_keys: false,
        include_tasks: false,
        local_path_mode: LocalPathExportMode::Exclude,
    };
    let web_only: Value = serde_json::from_str(
        &build_pack_json(&conn, &["w1".to_string()], &opts_exclude, None).unwrap(),
    )
    .unwrap();
    let web_resources = web_only["resources"].as_array().unwrap();
    assert_eq!(web_resources.len(), 1);
    assert_eq!(web_resources[0]["title"], "Chords");
}

#[test]
fn v06_safety_full_backup_restore_rejects_pack_without_touching_database() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);
    let pack_json =
        build_pack_json(&src, &["w1".to_string()], &PackExportOptions::default(), None).unwrap();

    // Seed an independent recipient DB and feed the pack to the legacy Restore parser.
    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('existing', 'My Setup', '#22c55e', 'star', 0)",
            [],
        )
        .unwrap();

    let err = import_data_into_conn(&mut recipient, pack_json, None)
        .expect_err("full-backup Restore must reject a .orionpack file");
    assert!(!err.is_empty());

    let remaining: Vec<String> = {
        let mut stmt = recipient.prepare("SELECT id FROM workspaces").unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(remaining, vec!["existing".to_string()]);
}

#[test]
fn suggested_pack_filename_slugifies_single_workspace_and_uses_generic_name_for_multi_select() {
    assert_eq!(
        suggested_pack_filename(1, Some("Learn Guitar!")),
        "learn-guitar.orionpack"
    );
    assert_eq!(
        suggested_pack_filename(1, Some("  My   Project_v2  ")),
        "my-project-v2.orionpack"
    );
    assert_eq!(
        suggested_pack_filename(1, Some("🎸🎹")),
        "orion-workspace.orionpack"
    );
    assert_eq!(
        suggested_pack_filename(1, None),
        "orion-workspace.orionpack"
    );
    assert_eq!(
        suggested_pack_filename(2, Some("Learn Guitar")),
        "orion-workspaces.orionpack"
    );
    assert_eq!(suggested_pack_filename(0, None), "orion-workspaces.orionpack");
}

#[test]
fn write_pack_to_path_writes_valid_pack_and_leaves_existing_file_untouched_on_error() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    let temp_dir = std::env::temp_dir().join(format!(
        "orion_pack_write_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();

    // 1. Valid export writes readable .orionpack file.
    let out_path = temp_dir.join("learn-guitar.orionpack");
    let returned = write_pack_to_path(
        &conn,
        &out_path,
        &["w1".to_string()],
        &PackExportOptions::default(),
        None,
    )
    .expect("valid pack write must succeed");
    assert_eq!(PathBuf::from(&returned), out_path);
    let written: Value = serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(written["orionExport"], PACK_MARKER);

    // 2. Failing export (empty selection, nonexistent workspace, or bad empty password) leaves existing file untouched.
    let sentinel = r#"{"sentinel":"do-not-overwrite"}"#;
    fs::write(&out_path, sentinel).unwrap();

    assert!(write_pack_to_path(&conn, &out_path, &[], &PackExportOptions::default(), None).is_err());
    assert_eq!(fs::read_to_string(&out_path).unwrap(), sentinel);

    assert!(write_pack_to_path(
        &conn,
        &out_path,
        &["nonexistent-ws".to_string()],
        &PackExportOptions::default(),
        None,
    )
    .is_err());
    assert_eq!(fs::read_to_string(&out_path).unwrap(), sentinel);

    assert!(write_pack_to_path(
        &conn,
        &out_path,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some(""),
    )
    .is_err());
    assert_eq!(fs::read_to_string(&out_path).unwrap(), sentinel);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn encrypted_pack_round_trips_with_aes_256_gcm_argon2id_and_rejects_wrong_password() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    let sealed = build_pack_json(
        &conn,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some("correct horse battery staple"),
    )
    .expect("encrypted pack export must succeed");

    assert!(crypto::is_encrypted(&sealed));
    assert!(!sealed.contains("Learn Guitar"));
    assert!(!sealed.contains("Metronome"));

    let envelope: Value = serde_json::from_str(&sealed).unwrap();
    assert_eq!(envelope["orionBackup"], "encrypted");
    assert_eq!(envelope["formatVersion"], 1);
    assert_eq!(envelope["cipher"], "aes-256-gcm");
    assert_eq!(envelope["kdf"]["algorithm"], "argon2id");

    // Wrong password must fail cleanly.
    let err = crypto::decrypt_backup(&sealed, "wrong-password")
        .expect_err("wrong password must fail decryption");
    assert!(err.contains("password is wrong"), "{err}");

    // Right password round-trips the exact .orionpack payload.
    let decrypted = crypto::decrypt_backup(&sealed, "correct horse battery staple")
        .expect("correct password must decrypt pack");
    let parsed: Value = serde_json::from_str(&decrypted).unwrap();
    assert_eq!(parsed["orionExport"], PACK_MARKER);
    assert_eq!(parsed["packVersion"], PACK_VERSION);
    assert_eq!(parsed["workspaces"][0]["name"], "Learn Guitar");
    assert!(!decrypted.contains("super-secret-spotify-token-value"));

    // Disk write with encryption succeeds and leaves destination untouched on bad password.
    let temp_dir = std::env::temp_dir().join(format!(
        "orion_pack_encrypted_write_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let out_path = temp_dir.join("secret.orionpack");

    write_pack_to_path(
        &conn,
        &out_path,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some("pack-secret-pw"),
    )
    .expect("encrypted write_pack_to_path must succeed");
    let on_disk = fs::read_to_string(&out_path).unwrap();
    assert!(crypto::is_encrypted(&on_disk));
    let opened = crypto::decrypt_backup(&on_disk, "pack-secret-pw").unwrap();
    let opened_val: Value = serde_json::from_str(&opened).unwrap();
    assert_eq!(opened_val["orionExport"], PACK_MARKER);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn scripts_are_exported_verbatim_even_when_triggering_secret_scan_warnings() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    let verbatim_body = r#"cd C:\Users\alice\Music && echo "super-secret-spotify-token-value""#;
    conn.execute(
        "UPDATE automation_scripts SET script_content = ?1 WHERE id = 's1'",
        [verbatim_body],
    )
    .unwrap();

    let warnings = scan_pack_export_from_conn(
        &conn,
        &["w1".to_string()],
        true,
        Some(r"C:\Users\alice"),
        Some("alice"),
    )
    .expect("scan_pack_export_from_conn must succeed");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].script_title, "Metronome");
    assert_eq!(warnings[0].matches.len(), 3);

    // Exporting still writes the exact original script verbatim.
    let pack_json =
        build_pack_json(&conn, &["w1".to_string()], &PackExportOptions::default(), None).unwrap();
    let parsed: Value = serde_json::from_str(&pack_json).unwrap();
    assert_eq!(parsed["automationScripts"][0]["scriptContent"], verbatim_body);
}
