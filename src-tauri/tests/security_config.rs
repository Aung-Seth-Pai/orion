//! Security configuration contract pinning expectation E9 (fix-bug):
//! - `src-tauri/tauri.conf.json` configures a non-null, strict Content Security
//!   Policy disallowing remote scripts and `unsafe-eval` while allowing Orion's
//!   local bundled assets, styles, Tauri IPC, and Web Audio.
//! - `src-tauri/capabilities/*.json` never grants wildcard (`**`) filesystem
//!   write permissions such as `fs:allow-write-text-file`.
//! - Backup file saving runs on the Rust side rather than via frontend
//!   `plugin-fs` writes.
//!
//! COMPROMISE(005): Real-desktop visual rendering across all 3 windows and 4
//! themes plus live Web Audio Pomodoro beep playback under this CSP cannot be
//! exercised in headless Rust/jsdom tests and are verified during desktop QA
//! (tracked in `issues/compromises.md`, resolved by issue 014).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use orion_lib::commands::{
    export_backup_to_file, import_data_into_conn, inspect_backup_text, write_backup_to_path,
};
use orion_lib::db;
use serde_json::Value;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn parse_csp(csp: &str) -> HashMap<String, Vec<String>> {
    let mut directives = HashMap::new();
    for raw_part in csp.split(';') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        let mut tokens = part.split_whitespace();
        if let Some(name) = tokens.next() {
            let sources = tokens.map(str::to_string).collect();
            directives.insert(name.to_ascii_lowercase(), sources);
        }
    }
    directives
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("failed to parse JSON in {}: {e}", path.display()))
}

#[test]
fn tauri_conf_enforces_non_null_strict_csp_without_remote_scripts_or_unsafe_eval() {
    let conf = read_json(&manifest_dir().join("tauri.conf.json"));
    let csp_value = &conf["app"]["security"]["csp"];

    let csp = csp_value
        .as_str()
        .expect("app.security.csp must be a non-null CSP string");
    assert!(
        !csp.trim().is_empty(),
        "app.security.csp must not be empty"
    );

    let directives = parse_csp(csp);

    // Global strictness: never allow unsafe-eval or wildcard `*` in any directive.
    for (directive, sources) in &directives {
        assert!(
            !sources.iter().any(|s| s.eq_ignore_ascii_case("'unsafe-eval'")),
            "CSP directive '{directive}' must not allow 'unsafe-eval': {csp}"
        );
        assert!(
            !sources.iter().any(|s| s == "*"),
            "CSP directive '{directive}' must not allow wildcard '*': {csp}"
        );
    }

    // default-src must restrict to 'self'.
    let default_src = directives
        .get("default-src")
        .expect("CSP must define default-src");
    assert!(
        default_src.iter().any(|s| s == "'self'"),
        "default-src must include 'self'"
    );
    assert!(
        !default_src
            .iter()
            .any(|s| s.starts_with("http://") || s.starts_with("https://") || s == "http:" || s == "https:"),
        "default-src must not allow arbitrary remote origins"
    );

    // script-src must allow only local bundled scripts ('self') — no unsafe-inline or remote scripts.
    let script_src = directives
        .get("script-src")
        .expect("CSP must explicitly define script-src");
    assert_eq!(
        script_src,
        &vec!["'self'".to_string()],
        "script-src must strictly be 'self' with no remote scripts, unsafe-inline, or unsafe-eval"
    );

    // style-src must allow local Tailwind bundles and inline styles for themes/components,
    // without permitting remote stylesheets.
    let style_src = directives
        .get("style-src")
        .expect("CSP must define style-src");
    assert!(
        style_src.iter().any(|s| s == "'self'"),
        "style-src must include 'self'"
    );
    assert!(
        style_src.iter().any(|s| s == "'unsafe-inline'"),
        "style-src must allow 'unsafe-inline' for index.html and React inline style props"
    );
    assert!(
        !style_src
            .iter()
            .any(|s| s.starts_with("http://") || s.starts_with("https://") || s == "http:" || s == "https:"),
        "style-src must not allow remote stylesheets"
    );

    // connect-src must permit Tauri v2 IPC on both macOS (ipc:) and Windows (http://ipc.localhost),
    // and never permit arbitrary remote hosts.
    let connect_src = directives
        .get("connect-src")
        .expect("CSP must define connect-src for Tauri IPC");
    assert!(
        connect_src.iter().any(|s| s == "'self'"),
        "connect-src must include 'self'"
    );
    assert!(
        connect_src.iter().any(|s| s == "ipc:"),
        "connect-src must allow 'ipc:' for Tauri IPC"
    );
    assert!(
        connect_src.iter().any(|s| s == "http://ipc.localhost"),
        "connect-src must allow 'http://ipc.localhost' for Windows WebView2 Tauri IPC"
    );
    for source in connect_src {
        assert!(
            matches!(source.as_str(), "'self'" | "ipc:" | "http://ipc.localhost"),
            "unexpected connect-src entry '{source}' in CSP"
        );
    }

    // img-src and font-src must allow local assets (and data: URIs) without remote origins.
    for dir_name in ["img-src", "font-src"] {
        let sources = directives
            .get(dir_name)
            .unwrap_or_else(|| panic!("CSP must define {dir_name}"));
        assert!(
            sources.iter().any(|s| s == "'self'"),
            "{dir_name} must include 'self'"
        );
        assert!(
            !sources
                .iter()
                .any(|s| s.starts_with("http://") || s.starts_with("https://")),
            "{dir_name} must not allow remote origins"
        );
    }

    // media-src must allow local audio/media (Web Audio API works under 'self').
    let media_src = directives
        .get("media-src")
        .expect("CSP must define media-src");
    assert_eq!(media_src, &vec!["'self'".to_string()]);

    // Lock down plugins and base-uri.
    assert_eq!(
        directives.get("object-src"),
        Some(&vec!["'none'".to_string()]),
        "object-src must be 'none'"
    );
    assert_eq!(
        directives.get("base-uri"),
        Some(&vec!["'self'".to_string()]),
        "base-uri must be 'self'"
    );
}

#[test]
fn capabilities_contain_no_wildcard_filesystem_write_grants() {
    let cap_dir = manifest_dir().join("capabilities");
    let entries = fs::read_dir(&cap_dir)
        .unwrap_or_else(|e| panic!("failed to read capabilities dir {}: {e}", cap_dir.display()));

    let mut checked_default = false;

    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if path.file_name().and_then(|s| s.to_str()) == Some("default.json") {
            checked_default = true;
        }

        let capability = read_json(&path);
        let permissions = capability["permissions"]
            .as_array()
            .unwrap_or_else(|| panic!("{} missing permissions array", path.display()));

        for perm in permissions {
            if let Some(id) = perm.as_str() {
                assert!(
                    !id.starts_with("fs:allow-write") && id != "fs:write-all",
                    "{} must not grant filesystem write permission '{id}'",
                    path.display()
                );
            } else if let Some(obj) = perm.as_object() {
                let id = obj
                    .get("identifier")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                assert!(
                    !id.starts_with("fs:allow-write") && id != "fs:write-all",
                    "{} must not grant filesystem write permission '{id}'",
                    path.display()
                );
                if id.starts_with("fs:") {
                    if let Some(allow) = obj.get("allow").and_then(Value::as_array) {
                        for rule in allow {
                            let scope_path = rule
                                .get("path")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            assert!(
                                scope_path != "**" && scope_path != "*",
                                "{} must not grant wildcard fs scope '{scope_path}' on '{id}'",
                                path.display()
                            );
                        }
                    }
                }
            }
        }
    }

    assert!(
        checked_default,
        "expected src-tauri/capabilities/default.json to exist"
    );
}

#[test]
fn rust_backup_save_writes_plain_and_encrypted_files_and_leaves_disk_untouched_on_error() {
    // Compile-time pin that the Rust-owned save command is publicly exported.
    let cmd_ptr = export_backup_to_file as *const () as usize;
    assert_ne!(cmd_ptr, 0);

    let src = db::open_in_memory().expect("in-memory db");
    src.execute(
        "INSERT INTO workspaces (id, name, color, icon, sort_order) VALUES ('ws-1', 'Alpha', '#6366f1', 'rocket', 0)",
        [],
    )
    .expect("seed workspace");

    let temp_dir = std::env::temp_dir().join(format!(
        "orion_e9_backup_test_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("create temp dir");

    // 1. Plaintext backup written directly from Rust.
    let plain_path = temp_dir.join("plain_backup.json");
    let returned_plain = write_backup_to_path(&src, &plain_path, None)
        .expect("plaintext write_backup_to_path must succeed");
    assert_eq!(PathBuf::from(&returned_plain), plain_path);
    let plain_text = fs::read_to_string(&plain_path).expect("read plain backup");
    assert!(!inspect_backup_text(&plain_text).encrypted);

    let mut dst_plain = db::open_in_memory().expect("dest db");
    let plain_summary = import_data_into_conn(&mut dst_plain, plain_text, None)
        .expect("import written plain backup");
    assert_eq!(plain_summary.workspaces, 1);

    // 2. Encrypted backup written directly from Rust and round-tripped.
    let enc_path = temp_dir.join("encrypted_backup.json");
    let returned_enc = write_backup_to_path(&src, &enc_path, Some("correct-horse-battery"))
        .expect("encrypted write_backup_to_path must succeed");
    assert_eq!(PathBuf::from(&returned_enc), enc_path);
    let enc_text = fs::read_to_string(&enc_path).expect("read encrypted backup");
    assert!(inspect_backup_text(&enc_text).encrypted);

    let mut dst_enc = db::open_in_memory().expect("dest db");
    let enc_summary =
        import_data_into_conn(&mut dst_enc, enc_text, Some("correct-horse-battery"))
            .expect("import written encrypted backup");
    assert_eq!(enc_summary.workspaces, 1);

    // 3. Invalid empty password fails before creating the target file.
    let failed_path = temp_dir.join("should_not_exist.json");
    let err = write_backup_to_path(&src, &failed_path, Some(""))
        .expect_err("empty password must be rejected");
    assert!(!err.is_empty());
    assert!(
        !failed_path.exists(),
        "failed export must not create or leave a partial file on disk"
    );

    let _ = fs::remove_dir_all(&temp_dir);
}

