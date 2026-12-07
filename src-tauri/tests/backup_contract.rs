//! Characterization contract pinning expectation E1 (preserve):
//! Encrypted `.json` backups (AES-256-GCM + Argon2id, `orionBackup: "encrypted"`,
//! `formatVersion: 1`) and plaintext v1/v2 backups stay readable across Windows
//! and macOS; a wrong password or damaged file fails before touching stored data.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use orion_lib::ai::{embedding_to_blob, EMBEDDING_DIM};
use orion_lib::commands::{export_all_data_from_conn, import_data_into_conn, inspect_backup_text};
use orion_lib::crypto;
use orion_lib::db;
use rusqlite::{params, Connection};

const COMMITTED_FIXTURE: &str = include_str!("fixtures/encrypted_backup.json");

fn seed_rich_database(conn: &Connection) {
    conn.execute(
        "INSERT INTO workspaces (id, name, color, icon, sort_order, created_at, timer_reset_at)
         VALUES ('w1', 'Atlas', '#38bdf8', 'code', 2, '2026-01-01 00:00:00', 1700001234)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (
             id, workspace_id, type, title, target_path,
             preferred_app, profile_name, sort_order, created_at
         ) VALUES
             ('r1', 'w1', 'link', 'Dashboard', 'https://example.com/dash', 'safari', 'Work', 0, '2026-01-01 00:00:00'),
             ('r2', 'w1', 'folder', 'Repo', '/tmp/orion-repo', 'default', NULL, 1, '2026-01-01 00:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO automation_scripts (
             id, workspace_id, title, script_type, script_content, sort_order, created_at
         ) VALUES
             ('s1', 'w1', 'Win Script', 'powershell', 'Write-Host ok', 0, '2026-01-01 00:00:00'),
             ('s2', NULL, 'Mac Global', 'zsh', 'echo ok', 1, '2026-01-01 00:00:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO timer_logs (
             id, workspace_id, duration_seconds, session_type, started_at, ended_at
         ) VALUES
             ('t1', 'w1', 1500, 'pomodoro', '2026-01-01 09:00:00', '2026-01-01 09:25:00'),
             ('t2', 'w1', 420, 'stopwatch', '2026-01-01 10:00:00', '2026-01-01 10:07:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks (id, workspace_id, title, is_completed, created_at)
         VALUES
             ('k1', 'w1', 'Verify backups', 1, '2026-01-01 00:00:00'),
             ('k2', 'w1', 'Ship v0.5', 0, '2026-01-01 00:01:00')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
         VALUES ('e1', 'w1', 'API_TOKEN', 'sk-super-secret-backup-token')",
        [],
    )
    .unwrap();

    let vec = vec![0.25f32; EMBEDDING_DIM];
    conn.execute(
        "INSERT INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params!["w1", "workspace", embedding_to_blob(&vec)],
    )
    .unwrap();
}

fn count_rows(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn assert_seeded_database_untouched(conn: &Connection) {
    assert_eq!(count_rows(conn, "workspaces"), 1);
    assert_eq!(count_rows(conn, "resources"), 2);
    assert_eq!(count_rows(conn, "automation_scripts"), 2);
    assert_eq!(count_rows(conn, "timer_logs"), 2);
    assert_eq!(count_rows(conn, "tasks"), 2);
    assert_eq!(count_rows(conn, "workspace_env_vars"), 1);
    assert_eq!(count_rows(conn, "vec_items"), 1);

    let secret: String = conn
        .query_row(
            "SELECT env_value FROM workspace_env_vars WHERE id = 'e1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(secret, "sk-super-secret-backup-token");
}

#[test]
fn decrypts_committed_v1_encrypted_backup_fixture() {
    assert!(crypto::is_encrypted(COMMITTED_FIXTURE));
    assert!(inspect_backup_text(COMMITTED_FIXTURE).encrypted);

    let envelope: serde_json::Value = serde_json::from_str(COMMITTED_FIXTURE).unwrap();
    assert_eq!(envelope["orionBackup"], "encrypted");
    assert_eq!(envelope["formatVersion"], 1);
    assert_eq!(envelope["kdf"]["algorithm"], "argon2id");
    assert_eq!(envelope["cipher"], "aes-256-gcm");

    let opened = crypto::decrypt_backup(COMMITTED_FIXTURE, "orion-test-password")
        .expect("committed encrypted_backup.json fixture must remain decryptable");
    let payload: serde_json::Value = serde_json::from_str(&opened).unwrap();
    assert_eq!(payload["version"], 1);
    assert_eq!(payload["workspace_env_vars"][0]["env_key"], "API_TOKEN");
    assert_eq!(
        payload["workspace_env_vars"][0]["env_value"],
        "example-value-not-a-credential"
    );

    assert!(
        crypto::decrypt_backup(COMMITTED_FIXTURE, "wrong-password").is_err(),
        "wrong password must fail against the committed fixture"
    );
}

#[test]
fn encrypted_backup_round_trips_full_database_with_aes_256_gcm_and_argon2id() {
    let src = db::open_in_memory().unwrap();
    seed_rich_database(&src);

    let password = "correct horse battery staple 🔐";
    let sealed = export_all_data_from_conn(&src, Some(password))
        .expect("encrypted export must succeed");

    assert!(inspect_backup_text(&sealed).encrypted);
    assert!(
        !sealed.contains("sk-super-secret-backup-token"),
        "secret env var value must not appear in plaintext envelope"
    );
    assert!(
        !sealed.contains("API_TOKEN"),
        "secret env var key must not appear in plaintext envelope"
    );

    let envelope: serde_json::Value = serde_json::from_str(&sealed).unwrap();
    assert_eq!(envelope["orionBackup"], "encrypted");
    assert_eq!(envelope["formatVersion"], 1);
    assert_eq!(envelope["kdf"]["algorithm"], "argon2id");
    assert_eq!(envelope["kdf"]["memoryKiB"], 65_536);
    assert_eq!(envelope["kdf"]["iterations"], 3);
    assert_eq!(envelope["kdf"]["parallelism"], 1);
    assert_eq!(envelope["cipher"], "aes-256-gcm");

    // Reformatting the envelope JSON must not break header AAD verification.
    let compact_envelope = serde_json::to_string(&envelope).unwrap();

    let mut dst = db::open_in_memory().unwrap();
    let summary = import_data_into_conn(&mut dst, compact_envelope, Some(password))
        .expect("encrypted backup must import cleanly into a fresh database");

    assert_eq!(summary.workspaces, 1);
    assert_eq!(summary.resources, 2);
    assert_eq!(summary.scripts, 2);
    assert_eq!(summary.timer_logs, 2);
    assert_eq!(summary.tasks, 2);
    assert_eq!(summary.env_vars, 1);

    let (ws_name, reset_at, sort_order): (String, i64, i64) = dst
        .query_row(
            "SELECT name, timer_reset_at, sort_order FROM workspaces WHERE id = 'w1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(ws_name, "Atlas");
    assert_eq!(reset_at, 1_700_001_234);
    assert_eq!(sort_order, 2);

    let env_value: String = dst
        .query_row(
            "SELECT env_value FROM workspace_env_vars WHERE id = 'e1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(env_value, "sk-super-secret-backup-token");

    // Full replacement import clears stale vector embeddings.
    assert_eq!(count_rows(&dst, "vec_items"), 0);
}

#[test]
fn wrong_password_and_damaged_backups_fail_before_touching_stored_data() {
    let mut conn = db::open_in_memory().unwrap();
    seed_rich_database(&conn);

    // 1. Missing password for an encrypted backup.
    let missing_pw = import_data_into_conn(&mut conn, COMMITTED_FIXTURE.to_string(), None);
    assert!(missing_pw.is_err());
    assert_seeded_database_untouched(&conn);

    // 2. Wrong password for an encrypted backup.
    let wrong_pw = import_data_into_conn(
        &mut conn,
        COMMITTED_FIXTURE.to_string(),
        Some("definitely-wrong-password"),
    );
    assert!(wrong_pw.is_err());
    assert_seeded_database_untouched(&conn);

    // 3. Tampered authenticated header (KDF parameter altered).
    let mut tampered_header: serde_json::Value = serde_json::from_str(COMMITTED_FIXTURE).unwrap();
    tampered_header["kdf"]["iterations"] = serde_json::json!(4);
    let header_err = import_data_into_conn(
        &mut conn,
        serde_json::to_string(&tampered_header).unwrap(),
        Some("orion-test-password"),
    );
    assert!(header_err.is_err());
    assert_seeded_database_untouched(&conn);

    // 4. Tampered ciphertext bit flip.
    let mut tampered_ct: serde_json::Value = serde_json::from_str(COMMITTED_FIXTURE).unwrap();
    let mut ct_bytes = B64
        .decode(tampered_ct["ciphertext"].as_str().unwrap())
        .unwrap();
    ct_bytes[0] ^= 0x01;
    tampered_ct["ciphertext"] = serde_json::json!(B64.encode(ct_bytes));
    let ct_err = import_data_into_conn(
        &mut conn,
        serde_json::to_string(&tampered_ct).unwrap(),
        Some("orion-test-password"),
    );
    assert!(ct_err.is_err());
    assert_seeded_database_untouched(&conn);

    // 5. Absurd KDF memory parameter refused immediately without OOM or DB mutation.
    let mut absurd_kdf: serde_json::Value = serde_json::from_str(COMMITTED_FIXTURE).unwrap();
    absurd_kdf["kdf"]["memoryKiB"] = serde_json::json!(2_000_000);
    let absurd_err = import_data_into_conn(
        &mut conn,
        serde_json::to_string(&absurd_kdf).unwrap(),
        Some("orion-test-password"),
    );
    assert!(absurd_err.is_err());
    assert_seeded_database_untouched(&conn);

    // 6. Malformed JSON and unsupported backup version fail before touching DB.
    assert!(import_data_into_conn(&mut conn, "{not valid json".to_string(), None).is_err());
    assert_seeded_database_untouched(&conn);

    let bad_version = serde_json::json!({
        "version": 99,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [],
        "resources": [],
        "automationScripts": [],
        "timerLogs": []
    })
    .to_string();
    assert!(import_data_into_conn(&mut conn, bad_version, None).is_err());
    assert_seeded_database_untouched(&conn);
}

#[test]
fn accepts_plaintext_v1_backup_with_omitted_optional_fields_and_prunes_orphans() {
    // Plaintext v1 backup: omits `tasks`, `workspaceEnvVars`, and `timerResetAt`,
    // and includes a ghost resource pointing at a deleted workspace.
    let plaintext_v1 = serde_json::json!({
        "version": 1,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [
            {
                "id": "w-v1",
                "name": "Legacy Workspace",
                "color": "#f59e0b",
                "icon": "folder",
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00"
            }
        ],
        "resources": [
            {
                "id": "r-valid",
                "workspaceId": "w-v1",
                "type": "link",
                "title": "Docs",
                "targetPath": "https://example.com/v1",
                "preferredApp": "default",
                "profileName": null,
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00"
            },
            {
                "id": "r-orphan",
                "workspaceId": "deleted-workspace",
                "type": "link",
                "title": "Ghost",
                "targetPath": "https://example.com/ghost",
                "preferredApp": "default",
                "profileName": null,
                "sortOrder": 1,
                "createdAt": "2026-01-01 00:00:00"
            }
        ],
        "automationScripts": [
            {
                "id": "s-global",
                "workspaceId": null,
                "title": "Global Helper",
                "scriptType": "python",
                "scriptContent": "print('ok')",
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00"
            }
        ],
        "timerLogs": [
            {
                "id": "t-v1",
                "workspaceId": "w-v1",
                "durationSeconds": 600,
                "sessionType": "stopwatch",
                "startedAt": "2026-01-01 08:00:00",
                "endedAt": "2026-01-01 08:10:00"
            }
        ]
    })
    .to_string();

    assert!(!inspect_backup_text(&plaintext_v1).encrypted);

    let mut conn = db::open_in_memory().unwrap();
    let summary = import_data_into_conn(&mut conn, plaintext_v1.clone(), None)
        .expect("plaintext v1 backup must import cleanly");

    assert_eq!(summary.workspaces, 1);
    assert_eq!(summary.resources, 1, "orphaned resource must be pruned");
    assert_eq!(summary.scripts, 1, "global script must be retained");
    assert_eq!(summary.timer_logs, 1);
    assert_eq!(summary.tasks, 0);
    assert_eq!(summary.env_vars, 0);

    let reset_at: i64 = conn
        .query_row(
            "SELECT timer_reset_at FROM workspaces WHERE id = 'w-v1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(reset_at, 0, "v1 workspaces without timerResetAt default to 0");

    // Passing an unnecessary password for a plaintext backup still opens it.
    let summary_with_pw =
        import_data_into_conn(&mut conn, plaintext_v1, Some("ignored-for-plaintext"))
            .expect("plaintext backup must also open when an extra password is passed");
    assert_eq!(summary_with_pw.workspaces, 1);
}

#[test]
fn accepts_plaintext_v2_backup_and_round_trips_all_tables() {
    let src = db::open_in_memory().unwrap();
    seed_rich_database(&src);

    let plain_v2 = export_all_data_from_conn(&src, None).expect("plaintext export must succeed");
    assert!(!inspect_backup_text(&plain_v2).encrypted);

    let parsed: serde_json::Value = serde_json::from_str(&plain_v2).unwrap();
    assert_eq!(parsed["version"], 2);
    assert!(parsed.get("exportedAt").is_some());
    assert!(parsed.get("automationScripts").is_some());
    assert!(parsed.get("timerLogs").is_some());
    assert!(parsed.get("workspaceEnvVars").is_some());

    let mut dst = db::open_in_memory().unwrap();
    let summary = import_data_into_conn(&mut dst, plain_v2, None)
        .expect("plaintext v2 backup must import cleanly");

    assert_eq!(summary.workspaces, 1);
    assert_eq!(summary.resources, 2);
    assert_eq!(summary.scripts, 2);
    assert_eq!(summary.timer_logs, 2);
    assert_eq!(summary.tasks, 2);
    assert_eq!(summary.env_vars, 1);
    assert_eq!(count_rows(&dst, "workspace_env_vars"), 1);
}
