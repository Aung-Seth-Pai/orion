//! Contract tests for `.orionpack` workspace pack encoding, privacy guarantees,
//! v0.6 Restore safety, filename suggestion, and safe Rust-side file writes.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use orion_lib::commands::{
    export_all_data_from_conn, import_data_into_conn, import_workspace_pack_into_conn,
    preview_workspace_pack_from_conn, scan_pack_export_from_conn,
};
use orion_lib::crypto;
use orion_lib::db;
use orion_lib::import_planner::{ConflictAction, PackFileKind, WorkspaceImportChoice};
use orion_lib::models::BackupPayload;
use orion_lib::pack_codec::{
    build_pack_json, classify_file, suggested_pack_filename, write_pack_to_path, ClassifiedFile,
    PackExportOptions, MAX_PACK_BYTES, MAX_PACK_ENVELOPE_BYTES, PACK_MARKER, PACK_VERSION,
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

#[test]
fn classify_file_distinguishes_packs_backups_encrypted_unsupported_malformed_and_oversize() {
    let conn = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&conn);

    // 1. Plaintext .orionpack
    let pack_json =
        build_pack_json(&conn, &["w1".to_string()], &PackExportOptions::default(), None).unwrap();
    match classify_file(&pack_json, None).expect("plaintext pack must classify") {
        ClassifiedFile::WorkspacePack(pack) => {
            assert_eq!(pack.orion_export, PACK_MARKER);
            assert_eq!(pack.pack_version, PACK_VERSION);
            assert_eq!(pack.workspaces.len(), 1);
            assert_eq!(pack.workspaces[0].name, "Learn Guitar");
        }
        other => panic!("expected WorkspacePack, got {other:?}"),
    }

    // 2. Plaintext v2 full backup
    let v2_backup = export_all_data_from_conn(&conn, None).unwrap();
    match classify_file(&v2_backup, None).expect("v2 backup must classify") {
        ClassifiedFile::FullBackup(payload) => {
            assert_eq!(payload.version, 2);
            assert_eq!(payload.workspaces.len(), 2);
        }
        other => panic!("expected FullBackup(v2), got {other:?}"),
    }

    // 3. Plaintext v1 full backup
    let v1_backup = serde_json::json!({
        "version": 1,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [],
        "resources": [],
        "automationScripts": [],
        "timerLogs": []
    })
    .to_string();
    match classify_file(&v1_backup, None).expect("v1 backup must classify") {
        ClassifiedFile::FullBackup(payload) => assert_eq!(payload.version, 1),
        other => panic!("expected FullBackup(v1), got {other:?}"),
    }

    // 4. Encrypted pack: needs password when omitted, decrypts when supplied, rejects wrong password.
    let encrypted_pack = build_pack_json(
        &conn,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some("pack-pw"),
    )
    .unwrap();
    assert!(matches!(
        classify_file(&encrypted_pack, None).expect("encrypted envelope should ask for password"),
        ClassifiedFile::EncryptedNeedsPassword
    ));
    assert!(classify_file(&encrypted_pack, Some("wrong-pw")).is_err());
    match classify_file(&encrypted_pack, Some("pack-pw")).expect("right password must classify pack") {
        ClassifiedFile::WorkspacePack(pack) => assert_eq!(pack.workspaces[0].name, "Learn Guitar"),
        other => panic!("expected WorkspacePack after decrypt, got {other:?}"),
    }

    // 5. Unsupported packVersion rejected with a clear message.
    let mut future_pack: Value = serde_json::from_str(&pack_json).unwrap();
    future_pack["packVersion"] = serde_json::json!(99);
    let future_err = classify_file(&future_pack.to_string(), None)
        .expect_err("unsupported packVersion must be rejected");
    assert!(
        future_err.contains("99") && future_err.to_lowercase().contains("version"),
        "expected clear unsupported packVersion error, got: {future_err}"
    );

    // 6. Malformed JSON rejected.
    let bad_json_err = classify_file("{not valid json", None).expect_err("malformed JSON must fail");
    assert!(!bad_json_err.is_empty());

    // 7. Unknown JSON object rejected.
    let unknown_err = classify_file(r#"{"hello":"world"}"#, None)
        .expect_err("unknown JSON format must be rejected");
    assert!(!unknown_err.is_empty());

    // 8. Oversize plaintext (> 32 MB) and oversize envelope (> 48 MB) rejected before parsing.
    let oversize_plain = " ".repeat(MAX_PACK_BYTES + 1);
    let plain_size_err =
        classify_file(&oversize_plain, None).expect_err("oversize plaintext must be rejected");
    assert!(plain_size_err.contains("32 MB"), "{plain_size_err}");

    let oversize_env = " ".repeat(MAX_PACK_ENVELOPE_BYTES + 1);
    let env_size_err =
        classify_file(&oversize_env, None).expect_err("oversize envelope must be rejected");
    assert!(env_size_err.contains("48 MB"), "{env_size_err}");
}

#[test]
fn full_backup_restore_refuses_plaintext_and_encrypted_packs_with_guidance_without_touching_db() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);

    let plain_pack =
        build_pack_json(&src, &["w1".to_string()], &PackExportOptions::default(), None).unwrap();
    let encrypted_pack = build_pack_json(
        &src,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some("secret-pack-pw"),
    )
    .unwrap();

    // Legacy v0.6 BackupPayload parser itself rejects `.orionpack` because `version` is omitted.
    assert!(
        serde_json::from_str::<BackupPayload>(&plain_pack).is_err(),
        "v0.6 BackupPayload parser must fail to deserialize a .orionpack"
    );

    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('keep-me', 'Keep Me', '#22c55e', 'star', 0)",
            [],
        )
        .unwrap();

    let plain_err = import_data_into_conn(&mut recipient, plain_pack, None)
        .expect_err("Restore must refuse plaintext .orionpack");
    assert!(
        plain_err.contains("Import shared pack"),
        "Restore error must guide user to Import shared pack, got: {plain_err}"
    );

    let enc_err = import_data_into_conn(&mut recipient, encrypted_pack, Some("secret-pack-pw"))
        .expect_err("Restore must refuse encrypted .orionpack even with valid password");
    assert!(
        enc_err.contains("Import shared pack"),
        "Restore error on encrypted pack must guide user to Import shared pack, got: {enc_err}"
    );

    let remaining: Vec<String> = {
        let mut stmt = recipient.prepare("SELECT id FROM workspaces").unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(remaining, vec!["keep-me".to_string()]);
}

#[test]
fn preview_detects_case_insensitive_trimmed_conflicts_item_counts_and_scripts_list() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);

    let pack_json = build_pack_json(
        &src,
        &["w1".to_string(), "w2".to_string()],
        &PackExportOptions {
            include_scripts: true,
            include_env_keys: true,
            include_tasks: true,
            local_path_mode: LocalPathExportMode::PortableStubs,
        },
        None,
    )
    .unwrap();

    // Recipient already has "  learn guitar  " (different case & whitespace).
    let recipient = db::open_in_memory().unwrap();
    recipient
        .execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('local-ws', '  learn guitar  ', '#10b981', 'star', 4)",
            [],
        )
        .unwrap();

    let preview = preview_workspace_pack_from_conn(&recipient, &pack_json, None)
        .expect("preview must succeed for plaintext pack");
    assert_eq!(preview.status, "ready");
    assert_eq!(preview.file_kind, Some(PackFileKind::WorkspacePack));
    assert_eq!(preview.workspaces.len(), 2);

    let guitar = &preview.workspaces[0];
    assert_eq!(guitar.name, "Learn Guitar");
    assert!(guitar.conflict, "trimmed case-insensitive match must flag conflict");
    assert_eq!(guitar.existing_workspace_id.as_deref(), Some("local-ws"));
    assert_eq!(guitar.resource_count, 3);
    assert_eq!(guitar.script_count, 1);
    assert_eq!(guitar.task_count, 2);
    assert_eq!(guitar.env_var_count, 1);

    let work = &preview.workspaces[1];
    assert_eq!(work.name, "Secret Work");
    assert!(!work.conflict);
    assert!(work.existing_workspace_id.is_none());
    assert_eq!(work.resource_count, 1);
    assert_eq!(work.script_count, 1);
    assert_eq!(work.task_count, 1);
    assert_eq!(work.env_var_count, 1);

    // Scripts list surfaces titles, types, and workspace names for review.
    assert_eq!(preview.scripts.len(), 2);
    assert_eq!(preview.scripts[0].title, "Metronome");
    assert_eq!(preview.scripts[0].script_type, "python");
    assert_eq!(preview.scripts[0].workspace_name, "Learn Guitar");
    assert_eq!(preview.scripts[1].title, "Deploy Prod");
    assert_eq!(preview.scripts[1].script_type, "bash");
}

#[test]
fn additive_import_validates_rows_skips_invalid_items_preserves_unknown_scripts_mints_fresh_ids_and_appends_sort_order() {
    let pack = serde_json::json!({
        "orionExport": PACK_MARKER,
        "packVersion": PACK_VERSION,
        "exportedAt": "2026-12-10 12:00:00",
        "appVersion": "0.7.0",
        "sourceOs": "macos",
        "workspaces": [
            { "id": "fixed-ws-1", "name": "Imported Hub", "color": "#38bdf8", "icon": "rocket", "sortOrder": 0 },
            { "id": "fixed-ws-conflict", "name": "  existing hub ", "color": "#f43f5e", "icon": null, "sortOrder": 1 }
        ],
        "resources": [
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "Valid Web", "targetPath": "https://example.com", "preferredApp": "default", "sortOrder": 0 },
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "Valid Stub", "targetPath": "file:guide.pdf", "preferredApp": "default", "sortOrder": 1 },
            { "workspaceId": "fixed-ws-1", "type": "folder", "title": "Folder Stub", "targetPath": "my-repo", "preferredApp": "default", "sortOrder": 2 },
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "XSS Link", "targetPath": "javascript:alert(1)", "preferredApp": "default", "sortOrder": 3 },
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "   ", "targetPath": "https://empty-title.example", "preferredApp": "default", "sortOrder": 4 },
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "Huge Path", "targetPath": format!("https://example.com/{}", "a".repeat(2100)), "preferredApp": "default", "sortOrder": 5 },
            { "workspaceId": "fixed-ws-1", "type": "link", "title": "Empty Stub", "targetPath": "file:", "preferredApp": "default", "sortOrder": 6 }
        ],
        "automationScripts": [
            { "workspaceId": "fixed-ws-1", "title": "Portable Py", "scriptType": "python", "scriptContent": "print('hi')", "sortOrder": 0 },
            { "workspaceId": "fixed-ws-1", "title": "Future Shell", "scriptType": "fish", "scriptContent": "echo fish", "sortOrder": 1 },
            { "workspaceId": "fixed-ws-1", "title": "Empty Body", "scriptType": "python", "scriptContent": "   ", "sortOrder": 2 }
        ],
        "tasks": [
            { "workspaceId": "fixed-ws-1", "title": "Review scripts", "isCompleted": false },
            { "workspaceId": "fixed-ws-1", "title": "", "isCompleted": false }
        ],
        "envVarKeys": [
            { "workspaceId": "fixed-ws-1", "envKey": "API_TOKEN" },
            { "workspaceId": "fixed-ws-1", "envKey": "BAD KEY=1" }
        ]
    })
    .to_string();

    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('existing-1', 'Existing Hub', '#22c55e', 'home', 5)",
            [],
        )
        .unwrap();

    let choices = vec![
        WorkspaceImportChoice {
            pack_workspace_id: "fixed-ws-1".to_string(),
            include: true,
            conflict_action: ConflictAction::Skip,
        },
        WorkspaceImportChoice {
            pack_workspace_id: "fixed-ws-conflict".to_string(),
            include: true,
            conflict_action: ConflictAction::Skip,
        },
    ];

    let summary = import_workspace_pack_into_conn(&mut recipient, &pack, None, &choices)
        .expect("additive import must succeed while skipping invalid rows");

    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.workspaces_merged, 0);
    assert_eq!(summary.workspaces_skipped, 1);
    assert_eq!(summary.resources_added, 3);
    assert_eq!(summary.resources_skipped, 4);
    assert_eq!(summary.scripts_added, 2);
    assert_eq!(summary.scripts_skipped, 1);
    assert_eq!(summary.tasks_added, 1);
    assert_eq!(summary.tasks_skipped, 1);
    assert_eq!(summary.env_vars_added, 1);
    assert_eq!(summary.env_vars_skipped, 1);
    assert_eq!(summary.env_vars_needing_values, 1);
    assert_eq!(summary.unrunnable_count, 1);
    assert_eq!(summary.unrunnable_scripts, vec!["Future Shell".to_string()]);
    assert_eq!(summary.unrunnable_types, vec!["fish".to_string()]);
    assert!(
        summary.skipped_items.len() >= 8,
        "expected detailed skip reasons, got: {:?}",
        summary.skipped_items
    );

    let first_id = summary
        .first_workspace_id
        .as_deref()
        .expect("first imported workspace ID must be returned");
    assert_ne!(
        first_id, "fixed-ws-1",
        "fresh UUID must be minted instead of reusing pack workspace ID"
    );

    // Existing workspace preserved and new workspace appended strictly after max sort_order (5 -> 6).
    let ws_rows: Vec<(String, String, i64)> = {
        let mut stmt = recipient
            .prepare("SELECT id, name, sort_order FROM workspaces ORDER BY sort_order ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(ws_rows.len(), 2);
    assert_eq!(ws_rows[0], ("existing-1".to_string(), "Existing Hub".to_string(), 5));
    assert_eq!(ws_rows[1], (first_id.to_string(), "Imported Hub".to_string(), 6));

    // Unknown script type ("fish") stored verbatim.
    let stored_fish: (String, String) = recipient
        .query_row(
            "SELECT script_type, script_content FROM automation_scripts WHERE title = 'Future Shell'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(stored_fish, ("fish".to_string(), "echo fish".to_string()));

    // Env var inserted with empty value.
    let stored_env: (String, String) = recipient
        .query_row(
            "SELECT env_key, env_value FROM workspace_env_vars WHERE workspace_id = ?1",
            [first_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(stored_env, ("API_TOKEN".to_string(), String::new()));

    // Fresh IDs on every row: re-importing a renamed pack using the exact same source pack IDs succeeds with distinct IDs.
    let renamed_pack = pack.replace("\"Imported Hub\"", "\"Imported Hub Renamed\"");
    let second_summary = import_workspace_pack_into_conn(
        &mut recipient,
        &renamed_pack,
        None,
        &[WorkspaceImportChoice {
            pack_workspace_id: "fixed-ws-1".to_string(),
            include: true,
            conflict_action: ConflictAction::Skip,
        }],
    )
    .expect("re-importing with same source pack IDs must not collide");
    assert_eq!(second_summary.workspaces_added, 1);
    assert_ne!(second_summary.first_workspace_id.as_deref(), Some(first_id));
}

#[test]
fn additive_import_rolls_back_atomically_on_forced_database_failure() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);
    let pack_json = build_pack_json(
        &src,
        &["w1".to_string()],
        &PackExportOptions {
            include_scripts: true,
            include_env_keys: true,
            include_tasks: true,
            local_path_mode: LocalPathExportMode::PortableStubs,
        },
        None,
    )
    .unwrap();

    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute_batch(
            "INSERT INTO workspaces (id, name, color, icon, sort_order)
             VALUES ('existing-ws', 'Existing', '#22c55e', 'home', 0);
             CREATE TRIGGER fail_on_env_insert
             BEFORE INSERT ON workspace_env_vars
             BEGIN
                 SELECT RAISE(ABORT, 'forced atomic rollback test');
             END;",
        )
        .unwrap();

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "w1".to_string(),
        include: true,
        conflict_action: ConflictAction::Skip,
    }];

    let err = import_workspace_pack_into_conn(&mut recipient, &pack_json, None, &choices)
        .expect_err("forced DB trigger failure must abort import");
    assert!(err.contains("forced atomic rollback test"), "{err}");

    // Nothing from the pack (workspace, resources, scripts, tasks, env vars) may remain.
    for (table, expected) in [
        ("workspaces", 1i64),
        ("resources", 0i64),
        ("automation_scripts", 0i64),
        ("tasks", 0i64),
        ("workspace_env_vars", 0i64),
    ] {
        let count: i64 = recipient
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, expected, "table {table} must be untouched after rollback");
    }
}

#[test]
fn merge_deduplicates_all_item_kinds_and_stubs_preserves_existing_data_and_appends_sort_order() {
    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute_batch(
            "INSERT INTO workspaces (id, name, color, icon, sort_order)
             VALUES ('local-ws', 'Learn Guitar', '#10b981', 'star', 3);

             INSERT INTO resources (
                 id, workspace_id, type, title, target_path, preferred_app, profile_name, sort_order
             ) VALUES
                 ('er1', 'local-ws', 'link', 'My Chords', 'https://guitar.example/chords', 'chrome', 'Personal', 0),
                 ('er2', 'local-ws', 'folder', 'Relinked Tabs', 'C:\\Users\\bob\\Music\\GuitarTabs', 'default', NULL, 2),
                 ('er3', 'local-ws', 'link', 'Relinked Scales', 'file:///C:/Users/bob/Music/scales%20%231.pdf', 'default', NULL, 5);

             INSERT INTO automation_scripts (
                 id, workspace_id, title, script_type, script_content, sort_order
             ) VALUES
                 ('es1', 'local-ws', 'Metronome', 'python', 'print(\"my custom version\")', 4);

             INSERT INTO tasks (id, workspace_id, title, is_completed)
             VALUES
                 ('et1', 'local-ws', 'Master barre chords', 1);

             INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
             VALUES
                 ('ee1', 'local-ws', 'SPOTIFY_TOKEN', 'my-existing-secret');",
        )
        .unwrap();

    // Pack contains duplicates (with different casing / stub forms / different script bodies)
    // plus brand-new items across all 4 kinds.
    let pack = serde_json::json!({
        "orionExport": PACK_MARKER,
        "packVersion": PACK_VERSION,
        "exportedAt": "2026-12-10 12:00:00",
        "appVersion": "0.7.0",
        "sourceOs": "macos",
        "workspaces": [
            { "id": "pw1", "name": "  learn guitar ", "color": "#f43f5e", "icon": "flame", "sortOrder": 0 }
        ],
        "resources": [
            // Exact normalized URL duplicate (different case) -> skipped
            { "workspaceId": "pw1", "type": "link", "title": "Chords Dup", "targetPath": "HTTPS://GUITAR.EXAMPLE/CHORDS", "preferredApp": "default", "sortOrder": 0 },
            // Folder stub matching relinked folder bare name -> skipped
            { "workspaceId": "pw1", "type": "folder", "title": "Tabs Stub", "targetPath": "guitartabs", "preferredApp": "default", "sortOrder": 1 },
            // File-link stub matching relinked file:// bare name -> skipped
            { "workspaceId": "pw1", "type": "link", "title": "Scales Stub", "targetPath": "file:scales #1.pdf", "preferredApp": "default", "sortOrder": 2 },
            // New web link -> added at sort_order 6 (after existing max 5)
            { "workspaceId": "pw1", "type": "link", "title": "New Lessons", "targetPath": "https://guitar.example/lessons", "preferredApp": "default", "sortOrder": 3 },
            // New folder stub -> added at sort_order 7
            { "workspaceId": "pw1", "type": "folder", "title": "Backing Tracks", "targetPath": "BackingTracks", "preferredApp": "default", "sortOrder": 4 }
        ],
        "automationScripts": [
            // Same title + type (different case & different content) -> skipped, existing content wins
            { "workspaceId": "pw1", "title": "  metronome ", "scriptType": "PYTHON", "scriptContent": "print('incoming overwrite')", "sortOrder": 0 },
            // Same title, different type -> added at sort_order 5 (after existing max 4)
            { "workspaceId": "pw1", "title": "Metronome", "scriptType": "bash", "scriptContent": "echo tick", "sortOrder": 1 }
        ],
        "tasks": [
            // Case-insensitive duplicate -> skipped, existing completion state preserved
            { "workspaceId": "pw1", "title": "MASTER BARRE CHORDS", "isCompleted": false },
            // New task -> added
            { "workspaceId": "pw1", "title": "Practice arpeggios", "isCompleted": false }
        ],
        "envVarKeys": [
            // Existing key -> skipped, existing secret untouched
            { "workspaceId": "pw1", "envKey": "SPOTIFY_TOKEN" },
            // New key -> added with empty value
            { "workspaceId": "pw1", "envKey": "TUNER_API_KEY" }
        ]
    })
    .to_string();

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "pw1".to_string(),
        include: true,
        conflict_action: ConflictAction::default(), // Must default to Merge!
    }];
    assert_eq!(choices[0].conflict_action, ConflictAction::Merge);

    let summary = import_workspace_pack_into_conn(&mut recipient, &pack, None, &choices)
        .expect("merge import must succeed");

    assert_eq!(summary.workspaces_added, 0);
    assert_eq!(summary.workspaces_merged, 1);
    assert_eq!(summary.workspaces_skipped, 0);
    assert_eq!(summary.resources_added, 2);
    assert_eq!(summary.resources_skipped, 3);
    assert_eq!(summary.scripts_added, 1);
    assert_eq!(summary.scripts_skipped, 1);
    assert_eq!(summary.tasks_added, 1);
    assert_eq!(summary.tasks_skipped, 1);
    assert_eq!(summary.env_vars_added, 1);
    assert_eq!(summary.env_vars_skipped, 1);
    assert_eq!(summary.env_vars_needing_values, 1);
    assert_eq!(summary.first_workspace_id.as_deref(), Some("local-ws"));

    // Workspace color & icon remain completely untouched.
    let ws_style: (String, Option<String>, Option<String>, i64) = recipient
        .query_row(
            "SELECT name, color, icon, sort_order FROM workspaces WHERE id = 'local-ws'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        ws_style,
        (
            "Learn Guitar".to_string(),
            Some("#10b981".to_string()),
            Some("star".to_string()),
            3
        )
    );

    // Merged resources appended strictly after existing max sort_order (5 -> 6, 7).
    let res_rows: Vec<(String, i64)> = {
        let mut stmt = recipient
            .prepare("SELECT title, sort_order FROM resources WHERE workspace_id = 'local-ws' ORDER BY sort_order ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        res_rows,
        vec![
            ("My Chords".to_string(), 0),
            ("Relinked Tabs".to_string(), 2),
            ("Relinked Scales".to_string(), 5),
            ("New Lessons".to_string(), 6),
            ("Backing Tracks".to_string(), 7),
        ]
    );

    // Existing script body is preserved; new script appended after max sort_order (4 -> 5).
    let script_rows: Vec<(String, String, String, i64)> = {
        let mut stmt = recipient
            .prepare("SELECT title, script_type, script_content, sort_order FROM automation_scripts WHERE workspace_id = 'local-ws' ORDER BY sort_order ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        script_rows,
        vec![
            ("Metronome".to_string(), "python".to_string(), "print(\"my custom version\")".to_string(), 4),
            ("Metronome".to_string(), "bash".to_string(), "echo tick".to_string(), 5),
        ]
    );

    // Existing env var value preserved; new key added empty.
    let env_rows: Vec<(String, String)> = {
        let mut stmt = recipient
            .prepare("SELECT env_key, env_value FROM workspace_env_vars WHERE workspace_id = 'local-ws' ORDER BY env_key ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        env_rows,
        vec![
            ("SPOTIFY_TOKEN".to_string(), "my-existing-secret".to_string()),
            ("TUNER_API_KEY".to_string(), String::new()),
        ]
    );

    // Existing completed task untouched; new task added.
    let task_rows: Vec<(String, i64)> = {
        let mut stmt = recipient
            .prepare("SELECT title, is_completed FROM tasks WHERE workspace_id = 'local-ws' ORDER BY rowid ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        task_rows,
        vec![
            ("Master barre chords".to_string(), 1),
            ("Practice arpeggios".to_string(), 0),
        ]
    );
}

#[test]
fn copy_mode_assigns_lowest_free_numeric_suffix_case_insensitively_and_appends_workspace() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);
    let pack_json =
        build_pack_json(&src, &["w1".to_string()], &PackExportOptions::default(), None).unwrap();

    // Recipient already has "Learn Guitar" and "learn guitar (3)" (gap at 2!).
    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute_batch(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES
                 ('e1', 'Learn Guitar', '#10b981', 'star', 0),
                 ('e3', 'learn guitar (3)', '#6366f1', 'music', 2);",
        )
        .unwrap();

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "w1".to_string(),
        include: true,
        conflict_action: ConflictAction::Copy,
    }];

    // First copy fills the lowest free slot: "Learn Guitar (2)" at sort_order 3.
    let s1 = import_workspace_pack_into_conn(&mut recipient, &pack_json, None, &choices)
        .expect("first copy import must succeed");
    assert_eq!(s1.workspaces_added, 1);
    assert_eq!(s1.workspaces_merged, 0);
    assert_eq!(s1.resources_added, 3);
    let copy1_id = s1.first_workspace_id.clone().unwrap();
    assert_ne!(copy1_id, "e1");

    let copy1_row: (String, i64) = recipient
        .query_row(
            "SELECT name, sort_order FROM workspaces WHERE id = ?1",
            [&copy1_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(copy1_row, ("Learn Guitar (2)".to_string(), 3));

    // Second copy skips taken (2) and (3) -> gets "Learn Guitar (4)" at sort_order 4.
    let s2 = import_workspace_pack_into_conn(&mut recipient, &pack_json, None, &choices)
        .expect("second copy import must succeed");
    let copy2_id = s2.first_workspace_id.clone().unwrap();
    assert_ne!(copy2_id, copy1_id);
    let copy2_row: (String, i64) = recipient
        .query_row(
            "SELECT name, sort_order FROM workspaces WHERE id = ?1",
            [&copy2_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(copy2_row, ("Learn Guitar (4)".to_string(), 4));
}

#[test]
fn encrypted_pack_and_encrypted_backup_prompt_for_password_reject_wrong_password_and_import_cleanly() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);

    let enc_pack = build_pack_json(
        &src,
        &["w1".to_string()],
        &PackExportOptions::default(),
        Some("pack-passphrase"),
    )
    .unwrap();
    let enc_backup = export_all_data_from_conn(&src, Some("backup-passphrase")).unwrap();

    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('keep', 'Existing', '#22c55e', 'home', 0)",
            [],
        )
        .unwrap();

    // 1. Encrypted .orionpack: no password -> needsPassword; wrong password -> error & DB untouched; right password -> preview & import succeed.
    let p_need = preview_workspace_pack_from_conn(&recipient, &enc_pack, None).unwrap();
    assert_eq!(p_need.status, "needsPassword");

    let wrong_preview = preview_workspace_pack_from_conn(&recipient, &enc_pack, Some("bad-pw"))
        .expect_err("wrong pack password must fail preview");
    assert!(wrong_preview.contains("password is wrong"), "{wrong_preview}");

    let wrong_import = import_workspace_pack_into_conn(
        &mut recipient,
        &enc_pack,
        Some("bad-pw"),
        &[WorkspaceImportChoice {
            pack_workspace_id: "w1".to_string(),
            include: true,
            conflict_action: ConflictAction::Merge,
        }],
    )
    .expect_err("wrong pack password must fail import");
    assert!(wrong_import.contains("password is wrong"), "{wrong_import}");
    let ws_count: i64 = recipient
        .query_row("SELECT COUNT(*) FROM workspaces", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ws_count, 1, "DB must stay untouched after wrong pack password");

    let p_ready =
        preview_workspace_pack_from_conn(&recipient, &enc_pack, Some("pack-passphrase")).unwrap();
    assert_eq!(p_ready.status, "ready");
    assert_eq!(p_ready.file_kind, Some(PackFileKind::WorkspacePack));
    assert_eq!(p_ready.workspaces.len(), 1);

    let pack_summary = import_workspace_pack_into_conn(
        &mut recipient,
        &enc_pack,
        Some("pack-passphrase"),
        &[WorkspaceImportChoice {
            pack_workspace_id: "w1".to_string(),
            include: true,
            conflict_action: ConflictAction::Merge,
        }],
    )
    .expect("encrypted pack import with right password must succeed");
    assert_eq!(pack_summary.workspaces_added, 1);

    // 2. Encrypted full backup: no password -> needsPassword; wrong password -> error; right password -> ready(FullBackup) & additive import with env values retained.
    let b_need = preview_workspace_pack_from_conn(&recipient, &enc_backup, None).unwrap();
    assert_eq!(b_need.status, "needsPassword");

    assert!(preview_workspace_pack_from_conn(&recipient, &enc_backup, Some("wrong")).is_err());

    let b_ready =
        preview_workspace_pack_from_conn(&recipient, &enc_backup, Some("backup-passphrase"))
            .expect("encrypted full backup preview with right password must succeed");
    assert_eq!(b_ready.status, "ready");
    assert_eq!(b_ready.file_kind, Some(PackFileKind::FullBackup));
    assert_eq!(b_ready.workspaces.len(), 2);

    // Import only w2 ("Secret Work") from encrypted full backup; its env var value must be retained!
    let backup_summary = import_workspace_pack_into_conn(
        &mut recipient,
        &enc_backup,
        Some("backup-passphrase"),
        &[
            WorkspaceImportChoice {
                pack_workspace_id: "w1".to_string(),
                include: false,
                conflict_action: ConflictAction::Merge,
            },
            WorkspaceImportChoice {
                pack_workspace_id: "w2".to_string(),
                include: true,
                conflict_action: ConflictAction::Merge,
            },
        ],
    )
    .expect("encrypted full backup additive import must succeed");
    assert_eq!(backup_summary.workspaces_added, 1);
    assert_eq!(backup_summary.env_vars_added, 1);
    assert_eq!(backup_summary.env_vars_needing_values, 0);

    let imported_ws_id = backup_summary.first_workspace_id.unwrap();
    let stored_secret: String = recipient
        .query_row(
            "SELECT env_value FROM workspace_env_vars WHERE workspace_id = ?1 AND env_key = 'PROD_DB_PASSWORD'",
            [&imported_ws_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored_secret, "ultra-secret-prod-password");
}

#[test]
fn additive_full_backup_import_retains_env_values_and_preserves_existing_values_on_merge() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);
    // Add a second env var on w1 to test merging a new key with a retained value alongside an existing key.
    src.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES ('e3', 'w1', 'NEW_BACKUP_SECRET', 'carried-over-value')",
        [],
    )
    .unwrap();
    let plain_backup = export_all_data_from_conn(&src, None).unwrap();

    let mut recipient = db::open_in_memory().unwrap();
    recipient
        .execute_batch(
            "INSERT INTO workspaces (id, name, color, icon, sort_order)
             VALUES ('local-guitar', 'Learn Guitar', '#22c55e', 'home', 0);
             INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
             VALUES ('local-e1', 'local-guitar', 'SPOTIFY_TOKEN', 'local-token-wins');",
        )
        .unwrap();

    let preview = preview_workspace_pack_from_conn(&recipient, &plain_backup, None)
        .expect("plaintext full backup preview must succeed");
    assert_eq!(preview.status, "ready");
    assert_eq!(preview.file_kind, Some(PackFileKind::FullBackup));
    assert_eq!(preview.workspaces.len(), 2);
    assert!(preview.workspaces[0].conflict);
    assert!(!preview.workspaces[1].conflict);
    // Global script ('Global Backup') from full backup must not be included in workspace pack scripts.
    assert!(
        preview.scripts.iter().all(|s| s.title != "Global Backup"),
        "global scripts must be omitted from additive workspace import"
    );

    let choices = vec![
        WorkspaceImportChoice {
            pack_workspace_id: "w1".to_string(),
            include: true,
            conflict_action: ConflictAction::Merge,
        },
        WorkspaceImportChoice {
            pack_workspace_id: "w2".to_string(),
            include: true,
            conflict_action: ConflictAction::Merge,
        },
    ];

    let summary = import_workspace_pack_into_conn(&mut recipient, &plain_backup, None, &choices)
        .expect("additive full backup import must succeed");
    assert_eq!(summary.workspaces_merged, 1);
    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.env_vars_added, 2);
    assert_eq!(summary.env_vars_skipped, 1);
    assert_eq!(summary.env_vars_needing_values, 0);
    // First selected workspace was merged, so first_workspace_id points to it.
    assert_eq!(summary.first_workspace_id.as_deref(), Some("local-guitar"));

    // Merged workspace keeps existing secret for SPOTIFY_TOKEN and retains backup value for NEW_BACKUP_SECRET.
    let merged_envs: Vec<(String, String)> = {
        let mut stmt = recipient
            .prepare("SELECT env_key, env_value FROM workspace_env_vars WHERE workspace_id = 'local-guitar' ORDER BY env_key ASC")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        merged_envs,
        vec![
            ("NEW_BACKUP_SECRET".to_string(), "carried-over-value".to_string()),
            ("SPOTIFY_TOKEN".to_string(), "local-token-wins".to_string()),
        ]
    );

    // Timer logs and global scripts are never imported additively.
    let timer_count: i64 = recipient
        .query_row("SELECT COUNT(*) FROM timer_logs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(timer_count, 0);
    let global_script_count: i64 = recipient
        .query_row(
            "SELECT COUNT(*) FROM automation_scripts WHERE workspace_id IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(global_script_count, 0);
}

#[test]
fn pack_import_collects_and_indexes_imported_workspaces_resources_and_scripts_for_semantic_search() {
    let src = db::open_in_memory().unwrap();
    seed_multi_workspace_db(&src);
    let pack_json = build_pack_json(
        &src,
        &["w1".to_string()],
        &PackExportOptions {
            include_scripts: true,
            include_env_keys: true,
            include_tasks: true,
            local_path_mode: LocalPathExportMode::PortableStubs,
        },
        None,
    )
    .unwrap();

    let mut recipient = db::open_in_memory().unwrap();
    set_module_flag(&recipient, orion_lib::modules::AUTOMATION_MODULE_KEY, true);
    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "w1".to_string(),
        include: true,
        conflict_action: ConflictAction::Merge,
    }];

    let (summary, index_items) =
        orion_lib::commands::import_workspace_pack_with_index_items_into_conn(
            &mut recipient,
            &pack_json,
            None,
            &choices,
        )
        .expect("pack import with index items must succeed");

    // 1 workspace + 3 resources (web link, folder stub, file stub) + 1 script = 5 indexable items.
    // Tasks and env vars are never indexed in vec_items.
    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.resources_added, 3);
    assert_eq!(summary.scripts_added, 1);
    assert_eq!(index_items.len(), 5);
    assert_eq!(
        index_items.iter().filter(|i| i.item_type == "workspace").count(),
        1
    );
    assert_eq!(
        index_items
            .iter()
            .filter(|i| i.item_type == "link" || i.item_type == "folder")
            .count(),
        3
    );
    assert_eq!(
        index_items.iter().filter(|i| i.item_type == "script").count(),
        1
    );

    // Running the semantic indexing pass populates vec_items for every imported workspace, resource, and script.
    let indexed = orion_lib::commands::index_items_in_conn_with_embedder(
        &recipient,
        &index_items,
        |_text| Ok(vec![0.1f32; orion_lib::ai::EMBEDDING_DIM]),
    )
    .expect("indexing imported items must succeed");
    assert_eq!(indexed, 5);

    let vec_count: i64 = recipient
        .query_row("SELECT COUNT(*) FROM vec_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(vec_count, 5);
}

fn set_module_flag(conn: &Connection, key: &str, enabled: bool) {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, if enabled { "true" } else { "false" }],
    )
    .unwrap();
}

#[test]
fn import_hard_skips_scripts_and_env_vars_when_automation_is_off() {
    let fixture = include_str!("fixtures/v07_workspace_pack.orionpack");
    // Fresh DB defaults to Tasks=ON, Automation=OFF.
    let mut recipient = db::open_in_memory().unwrap();
    orion_lib::modules::ensure_module_defaults(&recipient).unwrap();

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "v07-ws-guitar".to_string(),
        include: true,
        conflict_action: ConflictAction::Merge,
    }];

    let (summary, index_items) =
        orion_lib::commands::import_workspace_pack_with_index_items_into_conn(
            &mut recipient,
            fixture,
            None,
            &choices,
        )
        .expect("import with Automation OFF must succeed");

    // Workspaces, resources, and tasks import normally.
    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.resources_added, 3);
    assert_eq!(summary.tasks_added, 2);
    assert_eq!(summary.tasks_skipped, 0);

    // Scripts and env vars are hard-skipped: zero written to SQLite, zero unrunnable notices, zero queued for indexing.
    assert_eq!(summary.scripts_added, 0);
    assert_eq!(summary.scripts_skipped, 2);
    assert_eq!(summary.env_vars_added, 0);
    assert_eq!(summary.env_vars_skipped, 1);
    assert_eq!(summary.env_vars_needing_values, 0);
    assert_eq!(summary.unrunnable_count, 0);
    assert!(summary.unrunnable_scripts.is_empty());

    let script_rows: i64 = recipient
        .query_row("SELECT COUNT(*) FROM automation_scripts", [], |r| r.get(0))
        .unwrap();
    let env_rows: i64 = recipient
        .query_row("SELECT COUNT(*) FROM workspace_env_vars", [], |r| r.get(0))
        .unwrap();
    let task_rows: i64 = recipient
        .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(script_rows, 0, "no scripts may be written when Automation is OFF");
    assert_eq!(env_rows, 0, "no env vars may be written when Automation is OFF");
    assert_eq!(task_rows, 2, "tasks must still import when Tasks is ON");

    // Skipped items record clear disabled-module reasons.
    let skipped_scripts: Vec<_> = summary
        .skipped_items
        .iter()
        .filter(|item| item.kind == "script")
        .collect();
    let skipped_envs: Vec<_> = summary
        .skipped_items
        .iter()
        .filter(|item| item.kind == "envVar")
        .collect();
    assert_eq!(skipped_scripts.len(), 2);
    assert_eq!(skipped_envs.len(), 1);
    for item in skipped_scripts.into_iter().chain(skipped_envs) {
        assert!(
            item.reason.contains("Automation & Developer Tools"),
            "expected disabled-module reason, got: {:?}",
            item
        );
    }

    // Semantic index queue contains only workspace + resources (zero scripts).
    assert_eq!(index_items.len(), 4);
    assert!(index_items.iter().all(|item| item.item_type != "script"));
}

#[test]
fn import_hard_skips_tasks_when_tasks_module_is_off() {
    let fixture = include_str!("fixtures/v07_workspace_pack.orionpack");
    let mut recipient = db::open_in_memory().unwrap();
    set_module_flag(&recipient, orion_lib::modules::TASKS_MODULE_KEY, false);
    set_module_flag(&recipient, orion_lib::modules::AUTOMATION_MODULE_KEY, true);

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "v07-ws-guitar".to_string(),
        include: true,
        conflict_action: ConflictAction::Merge,
    }];

    let (summary, _) = orion_lib::commands::import_workspace_pack_with_index_items_into_conn(
        &mut recipient,
        fixture,
        None,
        &choices,
    )
    .expect("import with Tasks OFF must succeed");

    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.resources_added, 3);
    assert_eq!(summary.scripts_added, 2);
    assert_eq!(summary.env_vars_added, 1);
    assert_eq!(summary.tasks_added, 0);
    assert_eq!(summary.tasks_skipped, 2);

    let task_rows: i64 = recipient
        .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(task_rows, 0, "no tasks may be written when Tasks module is OFF");

    let skipped_tasks: Vec<_> = summary
        .skipped_items
        .iter()
        .filter(|item| item.kind == "task")
        .collect();
    assert_eq!(skipped_tasks.len(), 2);
    for item in skipped_tasks {
        assert!(
            item.reason.contains("Tasks"),
            "expected Tasks-off reason, got: {:?}",
            item
        );
    }
}

#[test]
fn frozen_v07_orionpack_fixture_previews_and_imports_cleanly_in_v08() {
    let fixture = include_str!("fixtures/v07_workspace_pack.orionpack");
    let mut recipient = db::open_in_memory().unwrap();
    set_module_flag(&recipient, orion_lib::modules::TASKS_MODULE_KEY, true);
    set_module_flag(&recipient, orion_lib::modules::AUTOMATION_MODULE_KEY, true);

    let preview = preview_workspace_pack_from_conn(&recipient, fixture, None)
        .expect("v0.7 fixture must preview cleanly");
    assert_eq!(preview.status, "ready");
    assert_eq!(preview.file_kind, Some(PackFileKind::WorkspacePack));
    assert_eq!(preview.source_os.as_deref(), Some("macos"));
    assert_eq!(preview.workspaces.len(), 1);
    assert_eq!(preview.workspaces[0].name, "Learn Guitar v0.7");
    assert_eq!(preview.workspaces[0].resource_count, 3);
    assert_eq!(preview.workspaces[0].script_count, 2);
    assert_eq!(preview.workspaces[0].task_count, 2);
    assert_eq!(preview.workspaces[0].env_var_count, 1);
    assert_eq!(preview.scripts.len(), 2);

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "v07-ws-guitar".to_string(),
        include: true,
        conflict_action: ConflictAction::Merge,
    }];
    let (summary, _) = orion_lib::commands::import_workspace_pack_with_index_items_into_conn(
        &mut recipient,
        fixture,
        None,
        &choices,
    )
    .expect("v0.7 fixture must import cleanly when all modules are ON");

    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.resources_added, 3);
    assert_eq!(summary.scripts_added, 2);
    assert_eq!(summary.tasks_added, 2);
    assert_eq!(summary.env_vars_added, 1);
    assert_eq!(summary.env_vars_needing_values, 1);
}

#[test]
fn forward_compat_pack_v1_with_unknown_future_module_fields_previews_and_imports_cleanly() {
    let future_pack = serde_json::json!({
        "orionExport": PACK_MARKER,
        "packVersion": PACK_VERSION,
        "exportedAt": "2027-06-15 09:30:00",
        "appVersion": "0.10.0",
        "sourceOs": "macos",
        "workspaces": [
            {
                "id": "future-ws-1",
                "name": "Knowledge Base",
                "color": "#a855f7",
                "icon": "book",
                "sortOrder": 0,
                "futureWorkspaceMeta": { "graphPinned": true }
            }
        ],
        "resources": [
            {
                "workspaceId": "future-ws-1",
                "type": "link",
                "title": "Docs",
                "targetPath": "https://example.com/kb",
                "preferredApp": "default",
                "sortOrder": 0
            }
        ],
        "automationScripts": [
            {
                "workspaceId": "future-ws-1",
                "title": "Sync Vault",
                "scriptType": "python",
                "scriptContent": "print('sync')",
                "sortOrder": 0
            }
        ],
        "tasks": [
            {
                "workspaceId": "future-ws-1",
                "title": "Review MOC",
                "isCompleted": false
            }
        ],
        "envVarKeys": [
            {
                "workspaceId": "future-ws-1",
                "envKey": "OBSIDIAN_API_KEY"
            }
        ],
        "obsidianVaults": [
            { "workspaceId": "future-ws-1", "vaultName": "SecondBrain", "mocPath": "Index.md" }
        ],
        "constellationGraph": {
            "layoutVersion": 1,
            "nodes": [{ "id": "n1", "x": 120, "y": 45 }]
        },
        "mcpControllers": [
            { "id": "mcp-1", "command": "npx", "args": ["-y", "mcp-server"] }
        ]
    })
    .to_string();

    let mut recipient = db::open_in_memory().unwrap();
    orion_lib::modules::ensure_module_defaults(&recipient).unwrap();

    let preview = preview_workspace_pack_from_conn(&recipient, &future_pack, None)
        .expect("packVersion 1 with unknown future fields must preview cleanly");
    assert_eq!(preview.status, "ready");
    assert_eq!(preview.workspaces.len(), 1);
    assert_eq!(preview.workspaces[0].name, "Knowledge Base");
    assert_eq!(preview.workspaces[0].resource_count, 1);

    let choices = vec![WorkspaceImportChoice {
        pack_workspace_id: "future-ws-1".to_string(),
        include: true,
        conflict_action: ConflictAction::Merge,
    }];
    let (summary, _) = orion_lib::commands::import_workspace_pack_with_index_items_into_conn(
        &mut recipient,
        &future_pack,
        None,
        &choices,
    )
    .expect("packVersion 1 with unknown future fields must import cleanly");

    assert_eq!(summary.workspaces_added, 1);
    assert_eq!(summary.resources_added, 1);
    assert_eq!(summary.tasks_added, 1);
    // Automation is OFF by default on fresh DB, so scripts & env keys are hard-skipped.
    assert_eq!(summary.scripts_added, 0);
    assert_eq!(summary.scripts_skipped, 1);
    assert_eq!(summary.env_vars_added, 0);
    assert_eq!(summary.env_vars_skipped, 1);
}
