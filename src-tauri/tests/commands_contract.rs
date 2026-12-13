//! Characterization contract pinning expectation E3 (preserve):
//! All 44 backend Tauri IPC commands in `orion_lib::commands` preserve their
//! command names, input shapes, observable behavior, and `camelCase` JSON
//! response contracts against deterministic in-memory SQLite databases.

use std::collections::BTreeSet;

use orion_lib::ai::{embedding_to_blob, EMBEDDING_DIM};
use orion_lib::commands;
use orion_lib::db;
use orion_lib::models::{
    NewResource, NewScript, NewTask, NewTimerLog, NewWorkspace, ResourcePatch, ScriptPatch,
    WorkspacePatch,
};
use orion_lib::platform;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

fn assert_json_keys(value: &Value, expected: &[&str]) {
    let obj = value
        .as_object()
        .unwrap_or_else(|| panic!("expected JSON object, got: {value}"));
    let actual: BTreeSet<&str> = obj.keys().map(String::as_str).collect();
    let expected: BTreeSet<&str> = expected.iter().copied().collect();
    assert_eq!(actual, expected, "JSON keys drifted in payload: {value}");
}

fn count_rows(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn insert_dummy_vector(conn: &Connection, item_id: &str, item_type: &str) {
    let vec = vec![0.1f32; EMBEDDING_DIM];
    conn.execute(
        "INSERT OR REPLACE INTO vec_items (item_id, item_type, embedding) VALUES (?1, ?2, ?3)",
        params![item_id, item_type, embedding_to_blob(&vec)],
    )
    .unwrap();
}

#[cfg(target_os = "windows")]
const SAMPLE_LOCAL_FILE_PATH: &str = r"C:\OrionContractTest\Specs #1.pdf";
#[cfg(target_os = "windows")]
const EXPECTED_LOCAL_FILE_URL: &str = "file:///C:/OrionContractTest/Specs%20%231.pdf";
#[cfg(target_os = "windows")]
const SAMPLE_FOLDER_PATH: &str = r"C:\work\orion";

#[cfg(target_os = "macos")]
const SAMPLE_LOCAL_FILE_PATH: &str = "/OrionContractTest/Specs #1.pdf";
#[cfg(target_os = "macos")]
const EXPECTED_LOCAL_FILE_URL: &str = "file:///OrionContractTest/Specs%20%231.pdf";
#[cfg(target_os = "macos")]
const SAMPLE_FOLDER_PATH: &str = "/work/orion";

#[cfg(target_os = "windows")]
const CROSS_PLATFORM_SCRIPT_TYPE: &str = "zsh";
#[cfg(target_os = "macos")]
const CROSS_PLATFORM_SCRIPT_TYPE: &str = "powershell";

/// Compile-time pin of all 44 `#[tauri::command]` exports on `orion_lib::commands`.
/// Splitting `commands.rs` into submodules must keep every single command name
/// publicly re-exported from `orion_lib::commands` with an unchanged boundary.
#[test]
fn all_44_backend_ipc_commands_remain_exported_on_commands_module() {
    let command_symbols: &[usize] = &[
        commands::get_workspaces as *const () as usize,
        commands::create_workspace as *const () as usize,
        commands::update_workspace as *const () as usize,
        commands::delete_workspace as *const () as usize,
        commands::get_resources as *const () as usize,
        commands::create_resource as *const () as usize,
        commands::update_resource as *const () as usize,
        commands::delete_resource as *const () as usize,
        commands::launch_resource as *const () as usize,
        commands::get_scripts as *const () as usize,
        commands::create_script as *const () as usize,
        commands::update_script as *const () as usize,
        commands::delete_script as *const () as usize,
        commands::execute_script as *const () as usize,
        commands::log_timer_session as *const () as usize,
        commands::get_all_workspace_times as *const () as usize,
        commands::get_workspace_time as *const () as usize,
        commands::reset_workspace_time as *const () as usize,
        commands::notify_timer_complete as *const () as usize,
        commands::search_all as *const () as usize,
        commands::get_settings as *const () as usize,
        commands::update_setting as *const () as usize,
        commands::export_all_data as *const () as usize,
        commands::import_data as *const () as usize,
        commands::inspect_backup as *const () as usize,
        commands::get_platform_info as *const () as usize,
        commands::get_tasks as *const () as usize,
        commands::create_task as *const () as usize,
        commands::update_task_status as *const () as usize,
        commands::delete_task as *const () as usize,
        commands::get_env_vars as *const () as usize,
        commands::set_env_var as *const () as usize,
        commands::delete_env_var as *const () as usize,
        commands::toggle_autostart as *const () as usize,
        commands::open_log_folder as *const () as usize,
        commands::get_ai_status as *const () as usize,
        commands::reindex_all as *const () as usize,
        commands::reorder_workspaces as *const () as usize,
        commands::reorder_resources as *const () as usize,
        commands::reorder_scripts as *const () as usize,
        commands::set_spotlight_shortcut as *const () as usize,
        commands::suggest_resources as *const () as usize,
        commands::find_resource_by_target as *const () as usize,
        commands::remove_ai_model as *const () as usize,
    ];
    assert_eq!(command_symbols.len(), 44);
    assert!(command_symbols.iter().all(|ptr| *ptr != 0));
}

#[test]
fn workspaces_crud_reorder_cascade_and_camel_case_contract() {
    let mut conn = db::open_in_memory().unwrap();

    // Validation on create.
    let empty_input: NewWorkspace = serde_json::from_value(json!({
        "name": "   ",
        "color": null,
        "icon": null
    }))
    .unwrap();
    assert_eq!(
        commands::create_workspace_in_conn(&conn, empty_input).unwrap_err(),
        "Workspace name cannot be empty"
    );

    let too_long: NewWorkspace = serde_json::from_value(json!({
        "name": "a".repeat(101)
    }))
    .unwrap();
    assert_eq!(
        commands::create_workspace_in_conn(&conn, too_long).unwrap_err(),
        "Workspace name is too long (max 100 characters)"
    );

    // Create two workspaces from camelCase frontend JSON shapes.
    let alpha_in: NewWorkspace = serde_json::from_value(json!({
        "name": "  Alpha  ",
        "color": "#38bdf8",
        "icon": "code"
    }))
    .unwrap();
    let alpha = commands::create_workspace_in_conn(&conn, alpha_in).unwrap();
    assert_eq!(alpha.name, "Alpha");
    assert_eq!(alpha.color.as_deref(), Some("#38bdf8"));
    assert_eq!(alpha.icon.as_deref(), Some("code"));
    assert_eq!(alpha.sort_order, 1);
    assert_eq!(alpha.timer_reset_at, 0);

    // Explicit camelCase JSON shape assertion matching src/types.ts Workspace.
    let alpha_json = serde_json::to_value(&alpha).unwrap();
    assert_json_keys(
        &alpha_json,
        &[
            "id",
            "name",
            "color",
            "icon",
            "sortOrder",
            "createdAt",
            "timerResetAt",
        ],
    );
    assert_eq!(alpha_json["name"], "Alpha");
    assert_eq!(alpha_json["sortOrder"], 1);
    assert_eq!(alpha_json["timerResetAt"], 0);
    assert!(alpha_json["createdAt"].is_string());

    let beta_in: NewWorkspace = serde_json::from_value(json!({
        "name": "Beta"
    }))
    .unwrap();
    let beta = commands::create_workspace_in_conn(&conn, beta_in).unwrap();
    assert_eq!(beta.sort_order, 2);
    assert_eq!(beta.color, None);
    assert_eq!(beta.icon, None);

    // Update with camelCase WorkspacePatch.
    let patch: WorkspacePatch = serde_json::from_value(json!({
        "name": "Alpha Prime",
        "color": "#a855f7",
        "icon": "rocket",
        "sortOrder": 5
    }))
    .unwrap();
    let updated = commands::update_workspace_in_conn(&conn, &alpha.id, patch).unwrap();
    assert_eq!(updated.name, "Alpha Prime");
    assert_eq!(updated.color.as_deref(), Some("#a855f7"));
    assert_eq!(updated.icon.as_deref(), Some("rocket"));
    assert_eq!(updated.sort_order, 5);

    // Empty patch is a read-back no-op; missing id fails.
    let noop: WorkspacePatch = serde_json::from_value(json!({})).unwrap();
    let still_updated = commands::update_workspace_in_conn(&conn, &alpha.id, noop).unwrap();
    assert_eq!(still_updated.name, "Alpha Prime");

    let missing_patch: WorkspacePatch = serde_json::from_value(json!({ "name": "Ghost" })).unwrap();
    assert!(commands::update_workspace_in_conn(&conn, "nonexistent", missing_patch).is_err());

    // Listing respects sort_order ASC.
    let listed = commands::get_workspaces_from_conn(&conn).unwrap();
    assert_eq!(
        listed.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(),
        vec![beta.id.as_str(), alpha.id.as_str()]
    );

    // Reorder atomicity: partial list or duplicate id is rejected without changing DB.
    assert!(
        commands::reorder_workspaces_in_conn(&mut conn, std::slice::from_ref(&alpha.id)).is_err()
    );
    assert!(commands::reorder_workspaces_in_conn(
        &mut conn,
        &[alpha.id.clone(), alpha.id.clone()]
    )
    .is_err());

    commands::reorder_workspaces_in_conn(&mut conn, &[alpha.id.clone(), beta.id.clone()]).unwrap();
    let reordered = commands::get_workspaces_from_conn(&conn).unwrap();
    assert_eq!(
        reordered
            .iter()
            .map(|w| (w.id.as_str(), w.sort_order))
            .collect::<Vec<_>>(),
        vec![(alpha.id.as_str(), 0), (beta.id.as_str(), 1)]
    );

    // Attach child resource, script, and vectors, then verify delete cascades + cleans vec_items.
    let res = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": alpha.id,
            "type": "link",
            "title": "Docs",
            "targetPath": "https://example.com"
        }))
        .unwrap(),
    )
    .unwrap();
    let scr = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": alpha.id,
            "title": "Build",
            "scriptType": "python",
            "scriptContent": "print('hi')"
        }))
        .unwrap(),
    )
    .unwrap();
    insert_dummy_vector(&conn, &alpha.id, "workspace");
    insert_dummy_vector(&conn, &res.id, "link");
    insert_dummy_vector(&conn, &scr.id, "script");
    insert_dummy_vector(&conn, &beta.id, "workspace");

    assert!(commands::delete_workspace_in_conn(&conn, &alpha.id).unwrap());
    assert!(!commands::delete_workspace_in_conn(&conn, &alpha.id).unwrap());
    assert_eq!(count_rows(&conn, "resources"), 0);
    assert_eq!(count_rows(&conn, "automation_scripts"), 0);
    // Only beta's vector remains.
    assert_eq!(count_rows(&conn, "vec_items"), 1);
}

#[test]
fn resources_crud_validation_normalization_suggestions_reorder_and_camel_case_contract() {
    let mut conn = db::open_in_memory().unwrap();
    let ws1 = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Payments" })).unwrap(),
    )
    .unwrap();
    let ws2 = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Infra" })).unwrap(),
    )
    .unwrap();

    // Create link with omitted preferredApp (must default to "default") and blank profileName (must become null).
    let link_in: NewResource = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "type": "link",
        "title": "  Stripe API Docs  ",
        "targetPath": "https://stripe.com/docs?v=2",
        "profileName": "   "
    }))
    .unwrap();
    let link = commands::create_resource_in_conn(&conn, link_in).unwrap();
    assert_eq!(link.title, "Stripe API Docs");
    assert_eq!(link.preferred_app, "default");
    assert_eq!(link.profile_name, None);
    assert_eq!(link.sort_order, 1);

    let link_json = serde_json::to_value(&link).unwrap();
    assert_json_keys(
        &link_json,
        &[
            "id",
            "workspaceId",
            "type",
            "title",
            "targetPath",
            "preferredApp",
            "profileName",
            "sortOrder",
            "createdAt",
        ],
    );
    assert_eq!(link_json["type"], "link");
    assert_eq!(link_json["preferredApp"], "default");
    assert!(link_json["profileName"].is_null());

    // Create link from a host-native local file path -> normalized to file:// URL, accepting cross-platform "safari".
    let local_link = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws2.id,
            "type": "link",
            "title": "Local Specs",
            "targetPath": SAMPLE_LOCAL_FILE_PATH,
            "preferredApp": "safari",
            "profileName": "Work"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(local_link.target_path, EXPECTED_LOCAL_FILE_URL);
    assert_eq!(local_link.preferred_app, "safari");
    assert_eq!(local_link.profile_name.as_deref(), Some("Work"));

    // Create folder resource (keeps native path untouched).
    let folder = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws1.id,
            "type": "folder",
            "title": "Checkout Repo",
            "targetPath": "/repos/checkout"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(folder.resource_type, "folder");
    assert_eq!(folder.target_path, "/repos/checkout");
    assert_eq!(folder.sort_order, 2);

    // Validation rejections.
    let bad_scheme: NewResource = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "type": "link",
        "title": "Bad",
        "targetPath": "javascript:alert(1)"
    }))
    .unwrap();
    assert!(commands::create_resource_in_conn(&conn, bad_scheme).is_err());

    let bad_type: NewResource = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "type": "widget",
        "title": "Bad",
        "targetPath": "https://example.com"
    }))
    .unwrap();
    assert!(commands::create_resource_in_conn(&conn, bad_type).is_err());

    let bad_app: NewResource = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "type": "link",
        "title": "Bad App",
        "targetPath": "https://example.com",
        "preferredApp": "opera"
    }))
    .unwrap();
    assert!(commands::create_resource_in_conn(&conn, bad_app).is_err());

    let bad_ws: NewResource = serde_json::from_value(json!({
        "workspaceId": "missing-ws",
        "type": "link",
        "title": "Orphan",
        "targetPath": "https://example.com"
    }))
    .unwrap();
    assert_eq!(
        commands::create_resource_in_conn(&conn, bad_ws).unwrap_err(),
        "Workspace does not exist"
    );

    // Update resource via camelCase ResourcePatch (clearing profileName with empty string).
    let patch: ResourcePatch = serde_json::from_value(json!({
        "title": "Specs PDF",
        "preferredApp": "chrome",
        "profileName": "  "
    }))
    .unwrap();
    let updated = commands::update_resource_in_conn(&conn, &local_link.id, patch).unwrap();
    assert_eq!(updated.title, "Specs PDF");
    assert_eq!(updated.preferred_app, "chrome");
    assert_eq!(updated.profile_name, None);

    // Exact duplicate lookup through path normalization & camelCase ResourceSuggestion shape.
    let exact = commands::find_resource_by_target_in_conn(&conn, "link", SAMPLE_LOCAL_FILE_PATH)
        .unwrap()
        .expect("bare local path must match stored file:// URL");
    assert_eq!(exact.id, local_link.id);
    assert_eq!(exact.workspace_name, "Infra");
    assert_eq!(exact.match_kind, "exact");

    let exact_json = serde_json::to_value(&exact).unwrap();
    assert_json_keys(
        &exact_json,
        &[
            "id",
            "type",
            "title",
            "targetPath",
            "workspaceId",
            "workspaceName",
            "matchKind",
        ],
    );
    assert_eq!(exact_json["matchKind"], "exact");

    assert!(
        commands::find_resource_by_target_in_conn(&conn, "link", "https://not-saved.example")
            .unwrap()
            .is_none()
    );

    // Keyword suggestions: short term (<2 chars) returns empty; matches title or target across workspaces.
    assert!(commands::suggest_resources_from_conn(&conn, "s").unwrap().is_empty());
    let by_target = commands::suggest_resources_from_conn(&conn, "stripe.com").unwrap();
    assert_eq!(by_target.len(), 1);
    assert_eq!(by_target[0].id, link.id);
    assert_eq!(by_target[0].workspace_name, "Payments");
    assert_eq!(by_target[0].match_kind, "keyword");

    // Scoped reorder in ws1 does not touch ws2.
    commands::reorder_resources_in_conn(&mut conn, &ws1.id, &[folder.id.clone(), link.id.clone()])
        .unwrap();
    let ws1_resources = commands::get_resources_from_conn(&conn, &ws1.id).unwrap();
    assert_eq!(
        ws1_resources
            .iter()
            .map(|r| (r.id.as_str(), r.sort_order))
            .collect::<Vec<_>>(),
        vec![(folder.id.as_str(), 0), (link.id.as_str(), 1)]
    );

    // Delete cleans up vector index.
    insert_dummy_vector(&conn, &link.id, "link");
    assert!(commands::delete_resource_in_conn(&conn, &link.id).unwrap());
    assert!(!commands::delete_resource_in_conn(&conn, &link.id).unwrap());
    assert_eq!(count_rows(&conn, "vec_items"), 0);
}

#[test]
fn scripts_crud_validation_cross_platform_edit_reorder_and_camel_case_contract() {
    let mut conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Automation" })).unwrap(),
    )
    .unwrap();

    // Create workspace script and global script with portable runnable types.
    let s1 = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "  Seed DB  ",
            "scriptType": "python",
            "scriptContent": "print('seed')"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(s1.title, "Seed DB");
    assert_eq!(s1.workspace_id.as_deref(), Some(ws.id.as_str()));
    assert_eq!(s1.sort_order, 1);

    let s1_json = serde_json::to_value(&s1).unwrap();
    assert_json_keys(
        &s1_json,
        &[
            "id",
            "workspaceId",
            "title",
            "scriptType",
            "scriptContent",
            "sortOrder",
            "createdAt",
        ],
    );
    assert_eq!(s1_json["scriptType"], "python");

    let s2 = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Lint",
            "scriptType": "node",
            "scriptContent": "console.log('lint')"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(s2.sort_order, 2);

    // Global script (workspaceId: null) orders independently.
    let g1 = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": null,
            "title": "Global One",
            "scriptType": "python",
            "scriptContent": "print(1)"
        }))
        .unwrap(),
    )
    .unwrap();
    let g2 = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": "   ",
            "title": "Global Two",
            "scriptType": "node",
            "scriptContent": "console.log(2)"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(g1.workspace_id, None);
    assert_eq!(g2.workspace_id, None);
    assert_eq!(g1.sort_order, 1);
    assert_eq!(g2.sort_order, 2);

    // Creating a script with an unrunnable type on this host is rejected.
    let bad_create: NewScript = serde_json::from_value(json!({
        "workspaceId": ws.id,
        "title": "Other OS",
        "scriptType": CROSS_PLATFORM_SCRIPT_TYPE,
        "scriptContent": "echo hi"
    }))
    .unwrap();
    assert!(commands::create_script_in_conn(&conn, bad_create).is_err());

    // Empty title or content is rejected.
    let empty_content: NewScript = serde_json::from_value(json!({
        "workspaceId": ws.id,
        "title": "Empty",
        "scriptType": "python",
        "scriptContent": "   "
    }))
    .unwrap();
    assert_eq!(
        commands::create_script_in_conn(&conn, empty_content).unwrap_err(),
        "Script content cannot be empty"
    );

    // Updating a script accepts any storable cross-platform type, but rejects unknown types.
    let edit_cross: ScriptPatch = serde_json::from_value(json!({
        "title": "Seed DB v2",
        "scriptType": CROSS_PLATFORM_SCRIPT_TYPE,
        "scriptContent": "echo updated"
    }))
    .unwrap();
    let updated = commands::update_script_in_conn(&conn, &s1.id, edit_cross).unwrap();
    assert_eq!(updated.title, "Seed DB v2");
    assert_eq!(updated.script_type, CROSS_PLATFORM_SCRIPT_TYPE);
    assert_eq!(updated.script_content, "echo updated");

    let bad_edit: ScriptPatch = serde_json::from_value(json!({
        "scriptType": "fish"
    }))
    .unwrap();
    assert!(commands::update_script_in_conn(&conn, &s1.id, bad_edit).is_err());

    // Scoped reorder for workspace scripts and global scripts independently.
    commands::reorder_scripts_in_conn(&mut conn, Some(&ws.id), &[s2.id.clone(), s1.id.clone()])
        .unwrap();
    commands::reorder_scripts_in_conn(&mut conn, None, &[g2.id.clone(), g1.id.clone()]).unwrap();

    let ws_scripts = commands::get_scripts_from_conn(&conn, Some(&ws.id)).unwrap();
    assert_eq!(
        ws_scripts.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec![s2.id.as_str(), s1.id.as_str()]
    );
    let global_scripts = commands::get_scripts_from_conn(&conn, None).unwrap();
    assert_eq!(
        global_scripts
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec![g2.id.as_str(), g1.id.as_str()]
    );

    // Delete removes row and vector.
    insert_dummy_vector(&conn, &s1.id, "script");
    assert!(commands::delete_script_in_conn(&conn, &s1.id).unwrap());
    assert!(!commands::delete_script_in_conn(&conn, &s1.id).unwrap());
    assert_eq!(count_rows(&conn, "vec_items"), 0);
}

#[test]
fn scoped_keyword_search_ai_status_and_camel_case_contract() {
    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Orion Core" })).unwrap(),
    )
    .unwrap();
    let link = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "link",
            "title": "Orion 100% Docs",
            "targetPath": "https://docs.orion.dev"
        }))
        .unwrap(),
    )
    .unwrap();
    let folder = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "folder",
            "title": "Orion Repo",
            "targetPath": SAMPLE_FOLDER_PATH
        }))
        .unwrap(),
    )
    .unwrap();
    let ws_script = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Orion Build",
            "scriptType": "python",
            "scriptContent": "print('build')"
        }))
        .unwrap(),
    )
    .unwrap();
    let global_script = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": null,
            "title": "Orion Global",
            "scriptType": "python",
            "scriptContent": "print('global')"
        }))
        .unwrap(),
    )
    .unwrap();

    // Unscoped empty query and bare /ai return empty.
    assert!(commands::search_keyword_in_conn(&conn, "").unwrap().is_empty());
    assert!(commands::search_keyword_in_conn(&conn, "   ").unwrap().is_empty());
    assert!(commands::search_keyword_in_conn(&conn, "/ai").unwrap().is_empty());

    // Overlong query is rejected.
    assert_eq!(
        commands::search_keyword_in_conn(&conn, &"x".repeat(101)).unwrap_err(),
        "Search query is too long"
    );

    // Unscoped query finds all 5 items sorted case-insensitively by title.
    let all = commands::search_keyword_in_conn(&conn, "orion").unwrap();
    assert_eq!(all.len(), 5);
    assert_eq!(
        all.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
        vec![
            "Orion 100% Docs",
            "Orion Build",
            "Orion Core",
            "Orion Global",
            "Orion Repo",
        ]
    );

    // Explicit camelCase JSON shape assertion matching src/types.ts SearchResult.
    let first_json = serde_json::to_value(&all[0]).unwrap();
    assert_json_keys(&first_json, &["itemType", "id", "title", "subtitle", "action"]);
    assert_eq!(first_json["itemType"], "link");
    assert_eq!(first_json["id"], link.id);
    assert_eq!(first_json["action"], "launch_resource");

    // Scoped prefixes (case-insensitive, optional space, bare prefix lists all in scope).
    let ws_hits = commands::search_keyword_in_conn(&conn, "/WS").unwrap();
    assert_eq!(ws_hits.len(), 1);
    assert_eq!(ws_hits[0].item_type, "workspace");
    assert_eq!(ws_hits[0].subtitle, "Workspace");
    assert_eq!(ws_hits[0].action, "open_workspace");

    let link_hits = commands::search_keyword_in_conn(&conn, "/link 100%").unwrap();
    assert_eq!(link_hits.len(), 1);
    assert_eq!(link_hits[0].id, link.id);

    // LIKE wildcard escaping: literal '%' does not match items without '%'.
    let pct_hits = commands::search_keyword_in_conn(&conn, "%").unwrap();
    assert_eq!(pct_hits.len(), 1);
    assert_eq!(pct_hits[0].id, link.id);

    let folder_hits = commands::search_keyword_in_conn(&conn, "/folderRepo").unwrap();
    assert_eq!(folder_hits.len(), 1);
    assert_eq!(folder_hits[0].id, folder.id);
    assert_eq!(folder_hits[0].action, "launch_resource");

    let script_hits = commands::search_keyword_in_conn(&conn, "/script").unwrap();
    assert_eq!(script_hits.len(), 2);
    let build_hit = script_hits.iter().find(|r| r.id == ws_script.id).unwrap();
    assert_eq!(build_hit.subtitle, "Orion Core");
    assert_eq!(build_hit.action, "execute_script");
    let global_hit = script_hits
        .iter()
        .find(|r| r.id == global_script.id)
        .unwrap();
    assert_eq!(global_hit.subtitle, "Global script");

    // Semantic scope without a downloaded model returns the inert notice.
    let ai_notice = commands::search_keyword_in_conn(&conn, "/ai deploy script").unwrap();
    assert_eq!(ai_notice.len(), 1);
    assert_eq!(ai_notice[0].item_type, "notice");
    assert_eq!(ai_notice[0].id, "ai-model-missing");
    assert_eq!(ai_notice[0].action, "none");

    // AI status counts & camelCase JSON shape matching src/types.ts AiStatus.
    insert_dummy_vector(&conn, &ws.id, "workspace");
    insert_dummy_vector(&conn, &link.id, "link");
    let ai_status = commands::get_ai_status_from_conn(&conn, false, 0).unwrap();
    assert_eq!(ai_status.indexed_count, 2);
    assert_eq!(ai_status.indexable_count, 5);
    let ai_json = serde_json::to_value(&ai_status).unwrap();
    assert_json_keys(
        &ai_json,
        &["downloaded", "indexedCount", "indexableCount", "modelBytes"],
    );
    assert_eq!(ai_json["downloaded"], false);
    assert_eq!(ai_json["indexedCount"], 2);
    assert_eq!(ai_json["indexableCount"], 5);
    assert_eq!(ai_json["modelBytes"], 0);
}

#[test]
fn timers_logging_totals_reset_and_camel_case_contract() {
    let conn = db::open_in_memory().unwrap();
    let ws1 = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Focus" })).unwrap(),
    )
    .unwrap();
    let ws2 = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Idle" })).unwrap(),
    )
    .unwrap();

    // Validation errors.
    let zero_dur: NewTimerLog = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "durationSeconds": 0
    }))
    .unwrap();
    assert_eq!(
        commands::log_timer_session_in_conn(&conn, zero_dur).unwrap_err(),
        "Timer duration must be positive"
    );

    let too_long: NewTimerLog = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "durationSeconds": 86_401
    }))
    .unwrap();
    assert_eq!(
        commands::log_timer_session_in_conn(&conn, too_long).unwrap_err(),
        "Timer duration exceeds 24 hours"
    );

    let bad_session: NewTimerLog = serde_json::from_value(json!({
        "workspaceId": ws1.id,
        "durationSeconds": 60,
        "sessionType": "sprint"
    }))
    .unwrap();
    assert!(commands::log_timer_session_in_conn(&conn, bad_session).is_err());

    let missing_ws: NewTimerLog = serde_json::from_value(json!({
        "workspaceId": "no-such-ws",
        "durationSeconds": 60,
        "sessionType": "pomodoro"
    }))
    .unwrap();
    assert_eq!(
        commands::log_timer_session_in_conn(&conn, missing_ws).unwrap_err(),
        "Workspace does not exist"
    );

    // Omitting sessionType defaults to "stopwatch".
    let default_log = commands::log_timer_session_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws1.id,
            "durationSeconds": 300
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(default_log.session_type, "stopwatch");
    assert_eq!(default_log.duration_seconds, 300);

    let log_json = serde_json::to_value(&default_log).unwrap();
    assert_json_keys(
        &log_json,
        &[
            "id",
            "workspaceId",
            "durationSeconds",
            "sessionType",
            "startedAt",
            "endedAt",
        ],
    );
    assert_eq!(log_json["durationSeconds"], 300);
    assert_eq!(log_json["sessionType"], "stopwatch");

    let pomo_log = commands::log_timer_session_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws1.id,
            "durationSeconds": 1500,
            "sessionType": "pomodoro"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(pomo_log.session_type, "pomodoro");

    // Per-workspace and batched totals agree, and untimed workspace comes back as 0.
    assert_eq!(
        commands::get_workspace_time_from_conn(&conn, &ws1.id).unwrap(),
        1800
    );
    assert_eq!(
        commands::get_workspace_time_from_conn(&conn, &ws2.id).unwrap(),
        0
    );
    let all_times = commands::get_all_workspace_times_from_conn(&conn).unwrap();
    assert_eq!(all_times.get(&ws1.id), Some(&1800));
    assert_eq!(all_times.get(&ws2.id), Some(&0));

    // Resetting moves timer_reset_at to now, zeroing accumulated time while preserving history rows.
    commands::reset_workspace_time_in_conn(&conn, &ws1.id).unwrap();
    assert_eq!(
        commands::get_workspace_time_from_conn(&conn, &ws1.id).unwrap(),
        0
    );
    assert_eq!(count_rows(&conn, "timer_logs"), 2);
    assert!(commands::reset_workspace_time_in_conn(&conn, "missing-ws").is_err());

    // Sessions started after a reset marker still accumulate normally.
    conn.execute(
        "UPDATE workspaces
         SET timer_reset_at = CAST(strftime('%s', 'now') AS INTEGER) - 600
         WHERE id = ?1",
        params![ws1.id],
    )
    .unwrap();
    commands::log_timer_session_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws1.id,
            "durationSeconds": 120,
            "sessionType": "stopwatch"
        }))
        .unwrap(),
    )
    .unwrap();
    // Both the 300s session (started now-300s > now-600s) and 120s session (started now-120s > now-600s) count;
    // the 1500s session (started now-1500s < now-600s) stays excluded.
    assert_eq!(
        commands::get_workspace_time_from_conn(&conn, &ws1.id).unwrap(),
        420
    );
}

#[test]
fn tasks_crud_toggling_ordering_and_camel_case_contract() {
    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Roadmap" })).unwrap(),
    )
    .unwrap();

    // Validation errors.
    let empty_task: NewTask = serde_json::from_value(json!({
        "workspaceId": ws.id,
        "title": "   "
    }))
    .unwrap();
    assert_eq!(
        commands::create_task_in_conn(&conn, empty_task).unwrap_err(),
        "Task title cannot be empty"
    );

    let long_task: NewTask = serde_json::from_value(json!({
        "workspaceId": ws.id,
        "title": "t".repeat(121)
    }))
    .unwrap();
    assert_eq!(
        commands::create_task_in_conn(&conn, long_task).unwrap_err(),
        "Task title is too long (max 120 characters)"
    );

    let missing_ws: NewTask = serde_json::from_value(json!({
        "workspaceId": "no-such-ws",
        "title": "Orphan"
    }))
    .unwrap();
    assert_eq!(
        commands::create_task_in_conn(&conn, missing_ws).unwrap_err(),
        "Workspace does not exist"
    );

    let t1 = commands::create_task_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "  First task  "
        }))
        .unwrap(),
    )
    .unwrap();
    let t2 = commands::create_task_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Second task"
        }))
        .unwrap(),
    )
    .unwrap();

    assert_eq!(t1.title, "First task");
    assert!(!t1.is_completed);

    let t1_json = serde_json::to_value(&t1).unwrap();
    assert_json_keys(
        &t1_json,
        &["id", "workspaceId", "title", "isCompleted", "createdAt"],
    );
    assert_eq!(t1_json["isCompleted"], false);

    // Completing t1 moves it after incomplete t2 in get_tasks ordering.
    let done_t1 = commands::update_task_status_in_conn(&conn, &t1.id, true).unwrap();
    assert!(done_t1.is_completed);
    let ordered = commands::get_tasks_from_conn(&conn, &ws.id).unwrap();
    assert_eq!(
        ordered.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec![t2.id.as_str(), t1.id.as_str()]
    );

    // Toggling back to incomplete and rejecting unknown task ids.
    let undone_t1 = commands::update_task_status_in_conn(&conn, &t1.id, false).unwrap();
    assert!(!undone_t1.is_completed);
    assert!(commands::update_task_status_in_conn(&conn, "missing-task", true).is_err());

    assert!(commands::delete_task_in_conn(&conn, &t1.id).unwrap());
    assert!(!commands::delete_task_in_conn(&conn, &t1.id).unwrap());
    assert_eq!(commands::get_tasks_from_conn(&conn, &ws.id).unwrap().len(), 1);
}

#[test]
fn env_vars_upsert_validation_delete_and_camel_case_contract() {
    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Secrets" })).unwrap(),
    )
    .unwrap();

    // Validation rules.
    assert_eq!(
        commands::set_env_var_in_conn(&conn, &ws.id, "   ", "val").unwrap_err(),
        "Variable name cannot be empty"
    );
    assert!(commands::set_env_var_in_conn(&conn, &ws.id, "BAD=KEY", "val").is_err());
    assert!(commands::set_env_var_in_conn(&conn, &ws.id, "BAD KEY", "val").is_err());
    assert!(commands::set_env_var_in_conn(&conn, &ws.id, &"K".repeat(129), "val").is_err());
    assert!(commands::set_env_var_in_conn(&conn, &ws.id, "GOOD", "bad\0val").is_err());
    assert!(commands::set_env_var_in_conn(&conn, &ws.id, "GOOD", &"v".repeat(4097)).is_err());
    assert_eq!(
        commands::set_env_var_in_conn(&conn, "missing-ws", "API_KEY", "secret").unwrap_err(),
        "Workspace does not exist"
    );

    // Insert and upsert (empty values are allowed, keys are trimmed).
    let z_var = commands::set_env_var_in_conn(&conn, &ws.id, "  Z_TOKEN  ", "first").unwrap();
    assert_eq!(z_var.env_key, "Z_TOKEN");
    assert_eq!(z_var.env_value, "first");

    let z_json = serde_json::to_value(&z_var).unwrap();
    assert_json_keys(&z_json, &["id", "workspaceId", "envKey", "envValue"]);
    assert_eq!(z_json["envKey"], "Z_TOKEN");
    assert_eq!(z_json["envValue"], "first");

    let z_updated = commands::set_env_var_in_conn(&conn, &ws.id, "Z_TOKEN", "second").unwrap();
    assert_eq!(z_updated.id, z_var.id);
    assert_eq!(z_updated.env_value, "second");

    let a_var = commands::set_env_var_in_conn(&conn, &ws.id, "a_empty", "").unwrap();
    assert_eq!(a_var.env_value, "");

    // Alphabetical case-insensitive listing.
    let listed = commands::get_env_vars_from_conn(&conn, &ws.id).unwrap();
    assert_eq!(
        listed.iter().map(|v| v.env_key.as_str()).collect::<Vec<_>>(),
        vec!["a_empty", "Z_TOKEN"]
    );

    assert!(commands::delete_env_var_in_conn(&conn, &z_var.id).unwrap());
    assert!(!commands::delete_env_var_in_conn(&conn, &z_var.id).unwrap());
    assert_eq!(
        commands::get_env_vars_from_conn(&conn, &ws.id).unwrap().len(),
        1
    );
}

#[test]
fn settings_read_write_validation_and_spotlight_shortcut_contract() {
    let conn = db::open_in_memory().unwrap();

    // Fresh DB has empty settings and default platform shortcut.
    assert!(commands::get_settings_from_conn(&conn).unwrap().is_empty());
    assert_eq!(
        commands::stored_spotlight_shortcut(&conn),
        platform::DEFAULT_SPOTLIGHT_SHORTCUT
    );

    // Validation errors.
    assert_eq!(
        commands::update_setting_in_conn(&conn, "   ", "value").unwrap_err(),
        "Setting key cannot be empty"
    );
    assert!(commands::update_setting_in_conn(&conn, &"k".repeat(129), "v").is_err());
    assert!(commands::update_setting_in_conn(&conn, "k", &"v".repeat(8193)).is_err());

    // Insert, overwrite, and read back.
    commands::update_setting_in_conn(&conn, "  theme  ", "midnight").unwrap();
    commands::update_setting_in_conn(&conn, "theme", "aurora").unwrap();
    commands::update_setting_in_conn(&conn, "spotlight_shortcut", "Alt+K").unwrap();

    let settings = commands::get_settings_from_conn(&conn).unwrap();
    assert_eq!(settings.get("theme").map(String::as_str), Some("aurora"));
    assert_eq!(
        settings.get("spotlight_shortcut").map(String::as_str),
        Some("Alt+K")
    );
    assert_eq!(commands::stored_spotlight_shortcut(&conn), "Alt+K");
}

#[test]
fn backup_export_inspect_import_and_platform_info_camel_case_contracts() {
    let src = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &src,
        serde_json::from_value(json!({ "name": "Backup WS", "color": "#22c55e" })).unwrap(),
    )
    .unwrap();
    commands::create_resource_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "link",
            "title": "Home",
            "targetPath": "https://example.com"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::create_script_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Check",
            "scriptType": "python",
            "scriptContent": "print('ok')"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::log_timer_session_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "durationSeconds": 900,
            "sessionType": "pomodoro"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::create_task_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Ship"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::set_env_var_in_conn(&src, &ws.id, "SECRET", "token").unwrap();

    // Plaintext export payload keys & BackupInfo shape.
    let exported = commands::export_all_data_from_conn(&src, None).unwrap();
    let payload_json: Value = serde_json::from_str(&exported).unwrap();
    assert_json_keys(
        &payload_json,
        &[
            "version",
            "exportedAt",
            "workspaces",
            "resources",
            "automationScripts",
            "timerLogs",
            "tasks",
            "workspaceEnvVars",
        ],
    );

    let info = commands::inspect_backup_text(&exported);
    let info_json = serde_json::to_value(&info).unwrap();
    assert_json_keys(&info_json, &["encrypted"]);
    assert_eq!(info_json["encrypted"], false);

    // Atomic replacement import into a target DB with pre-existing data.
    let mut dst = db::open_in_memory().unwrap();
    commands::create_workspace_in_conn(
        &dst,
        serde_json::from_value(json!({ "name": "Old Workspace" })).unwrap(),
    )
    .unwrap();

    let summary = commands::import_data_into_conn(&mut dst, exported, None).unwrap();
    let summary_json = serde_json::to_value(&summary).unwrap();
    assert_json_keys(
        &summary_json,
        &[
            "workspaces",
            "resources",
            "scripts",
            "timerLogs",
            "tasks",
            "envVars",
            "unrunnableScripts",
            "unrunnableCount",
            "unrunnableTypes",
        ],
    );
    assert_eq!(summary_json["workspaces"], 1);
    assert_eq!(summary_json["resources"], 1);
    assert_eq!(summary_json["scripts"], 1);
    assert_eq!(summary_json["timerLogs"], 1);
    assert_eq!(summary_json["tasks"], 1);
    assert_eq!(summary_json["envVars"], 1);
    assert_eq!(summary_json["unrunnableCount"], 0);

    // Pre-existing data in dst was replaced atomically.
    let imported_ws = commands::get_workspaces_from_conn(&dst).unwrap();
    assert_eq!(imported_ws.len(), 1);
    assert_eq!(imported_ws[0].name, "Backup WS");

    // PlatformInfo camelCase JSON shape matching src/utils/platform.ts.
    let platform_info = commands::get_platform_info();
    let platform_json = serde_json::to_value(&platform_info).unwrap();
    assert_json_keys(
        &platform_json,
        &[
            "os",
            "runnableScriptTypes",
            "allScriptTypes",
            "browsers",
            "terminalLabel",
            "fileManagerLabel",
            "pathSeparator",
            "defaultShortcut",
        ],
    );
}


#[test]
fn export_pack_to_file_command_and_camel_case_options_contract() {
    let cmd_ptr = commands::export_pack_to_file as *const () as usize;
    assert_ne!(cmd_ptr, 0);

    let options: orion_lib::pack_codec::PackExportOptions = serde_json::from_value(json!({
        "includeScripts": true,
        "includeEnvKeys": true,
        "includeTasks": false,
        "localPathMode": "portable_stubs"
    }))
    .unwrap();
    assert!(options.include_scripts);
    assert!(options.include_env_keys);
    assert!(!options.include_tasks);
    assert_eq!(
        options.local_path_mode,
        orion_lib::path_portability::LocalPathExportMode::PortableStubs
    );
}


#[test]
fn scan_pack_export_command_and_camel_case_warning_contract() {
    let cmd_ptr = commands::scan_pack_export as *const () as usize;
    assert_ne!(cmd_ptr, 0);

    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Deploy Hub" })).unwrap(),
    )
    .unwrap();
    commands::set_env_var_in_conn(&conn, &ws.id, "API_SECRET", "top-secret-token-42").unwrap();
    let script = commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Push Release",
            "scriptType": "python",
            "scriptContent": r#"print(r"C:\Users\alice\repo", "top-secret-token-42")"#
        }))
        .unwrap(),
    )
    .unwrap();
    // Global script must not be scanned for workspace packs.
    commands::create_script_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": null,
            "title": "Global Script",
            "scriptType": "python",
            "scriptContent": r#"print(r"C:\Users\alice\global", "top-secret-token-42")"#
        }))
        .unwrap(),
    )
    .unwrap();

    // When include_scripts is false, returns empty.
    assert!(commands::scan_pack_export_from_conn(
        &conn,
        std::slice::from_ref(&ws.id),
        false,
        Some(r"C:\Users\alice"),
        Some("alice"),
    )
    .unwrap()
    .is_empty());

    let warnings = commands::scan_pack_export_from_conn(
        &conn,
        std::slice::from_ref(&ws.id),
        true,
        Some(r"C:\Users\alice"),
        Some("alice"),
    )
    .unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].script_id, script.id);

    let warning_json = serde_json::to_value(&warnings[0]).unwrap();
    assert_json_keys(
        &warning_json,
        &["scriptId", "workspaceId", "scriptTitle", "matches"],
    );
    assert_eq!(warning_json["scriptTitle"], "Push Release");
    let matches = warning_json["matches"].as_array().unwrap();
    assert_eq!(matches.len(), 3);
    assert_json_keys(&matches[0], &["kind"]);
    assert_eq!(matches[0]["kind"], "homePath");
    assert_json_keys(&matches[1], &["kind"]);
    assert_eq!(matches[1]["kind"], "username");
    assert_json_keys(&matches[2], &["kind", "envKey"]);
    assert_eq!(matches[2]["kind"], "envValue");
    assert_eq!(matches[2]["envKey"], "API_SECRET");
}


#[test]
fn preview_and_import_workspace_pack_commands_and_camel_case_contract() {
    let preview_ptr = commands::preview_workspace_pack as *const () as usize;
    let import_ptr = commands::import_workspace_pack as *const () as usize;
    assert_ne!(preview_ptr, 0);
    assert_ne!(import_ptr, 0);

    let src = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &src,
        serde_json::from_value(json!({ "name": "Shared Kit", "color": "#38bdf8" })).unwrap(),
    )
    .unwrap();
    commands::create_resource_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "link",
            "title": "Docs",
            "targetPath": "https://example.com/docs"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::create_script_in_conn(
        &src,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "title": "Setup",
            "scriptType": "python",
            "scriptContent": "print('setup')"
        }))
        .unwrap(),
    )
    .unwrap();
    commands::set_env_var_in_conn(&src, &ws.id, "KIT_KEY", "secret-val").unwrap();

    let pack_json = orion_lib::pack_codec::build_pack_json(
        &src,
        std::slice::from_ref(&ws.id),
        &orion_lib::pack_codec::PackExportOptions::default(),
        None,
    )
    .unwrap();

    let mut dst = db::open_in_memory().unwrap();
    let preview = commands::preview_workspace_pack_from_conn(&dst, &pack_json, None).unwrap();
    let preview_json = serde_json::to_value(&preview).unwrap();
    assert_json_keys(
        &preview_json,
        &[
            "status",
            "fileKind",
            "sourceOs",
            "exportedAt",
            "workspaces",
            "scripts",
        ],
    );
    assert_eq!(preview_json["status"], "ready");
    assert_eq!(preview_json["fileKind"], "workspacePack");

    let ws_preview = &preview_json["workspaces"].as_array().unwrap()[0];
    assert_json_keys(
        ws_preview,
        &[
            "packWorkspaceId",
            "name",
            "color",
            "icon",
            "resourceCount",
            "scriptCount",
            "taskCount",
            "envVarCount",
            "conflict",
            "existingWorkspaceId",
            "existingWorkspaceName",
        ],
    );

    let script_preview = &preview_json["scripts"].as_array().unwrap()[0];
    assert_json_keys(
        script_preview,
        &[
            "workspaceId",
            "workspaceName",
            "title",
            "scriptType",
            "runnable",
            "scriptLabel",
        ],
    );

    let choice: orion_lib::import_planner::WorkspaceImportChoice = serde_json::from_value(json!({
        "packWorkspaceId": ws.id,
        "include": true,
        "conflictAction": "skip"
    }))
    .unwrap();

    let summary =
        commands::import_workspace_pack_into_conn(&mut dst, &pack_json, None, &[choice]).unwrap();
    let summary_json = serde_json::to_value(&summary).unwrap();
    assert_json_keys(
        &summary_json,
        &[
            "workspacesAdded",
            "workspacesMerged",
            "workspacesSkipped",
            "resourcesAdded",
            "resourcesSkipped",
            "scriptsAdded",
            "scriptsSkipped",
            "tasksAdded",
            "tasksSkipped",
            "envVarsAdded",
            "envVarsSkipped",
            "envVarsNeedingValues",
            "skippedItems",
            "unrunnableScripts",
            "unrunnableCount",
            "unrunnableTypes",
            "firstWorkspaceId",
        ],
    );
    assert_eq!(summary_json["workspacesAdded"], 1);
    assert_eq!(summary_json["resourcesAdded"], 1);
    assert_eq!(summary_json["scriptsAdded"], 1);
    assert_eq!(summary_json["envVarsAdded"], 1);
    assert_eq!(summary_json["envVarsNeedingValues"], 1);
    assert!(summary_json["firstWorkspaceId"].as_str().is_some());
}

#[test]
fn pack_import_conflict_action_merge_copy_and_full_backup_camel_case_contract() {
    // Omitting conflictAction in JSON must default to "merge".
    let default_choice: orion_lib::import_planner::WorkspaceImportChoice =
        serde_json::from_value(json!({
            "packWorkspaceId": "pw-1",
            "include": true
        }))
        .unwrap();
    assert_eq!(
        default_choice.conflict_action,
        orion_lib::import_planner::ConflictAction::Merge
    );

    let copy_choice: orion_lib::import_planner::WorkspaceImportChoice =
        serde_json::from_value(json!({
            "packWorkspaceId": "pw-1",
            "include": true,
            "conflictAction": "copy"
        }))
        .unwrap();
    assert_eq!(
        copy_choice.conflict_action,
        orion_lib::import_planner::ConflictAction::Copy
    );

    // Full backup preview returns camelCase `fileKind: "fullBackup"`.
    let src = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &src,
        serde_json::from_value(json!({ "name": "Backup Hub" })).unwrap(),
    )
    .unwrap();
    commands::set_env_var_in_conn(&src, &ws.id, "MY_SECRET", "retained-secret").unwrap();
    let backup_json = commands::export_all_data_from_conn(&src, None).unwrap();

    let dst = db::open_in_memory().unwrap();
    let preview = commands::preview_workspace_pack_from_conn(&dst, &backup_json, None).unwrap();
    let preview_json = serde_json::to_value(&preview).unwrap();
    assert_eq!(preview_json["status"], "ready");
    assert_eq!(preview_json["fileKind"], "fullBackup");
    assert_eq!(preview_json["workspaces"].as_array().unwrap().len(), 1);
}

#[test]
fn link_resource_local_path_command_and_camel_case_contract() {
    let cmd_ptr = commands::link_resource_local_path as *const () as usize;
    assert_ne!(cmd_ptr, 0);

    // Picker selection chooses folder vs. file picker by resource type.
    assert_eq!(
        commands::picker_kind_for_resource_type("folder").unwrap(),
        commands::LocalPickerKind::Folder
    );
    assert_eq!(
        commands::picker_kind_for_resource_type("link").unwrap(),
        commands::LocalPickerKind::File
    );
    assert!(commands::picker_kind_for_resource_type("widget").is_err());

    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Relink Hub" })).unwrap(),
    )
    .unwrap();

    // Seed unlinked portable stubs (a bare folder stub and a `file:` link stub).
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path, preferred_app, sort_order)
         VALUES ('stub-folder', ?1, 'folder', 'Project Repo', 'orion', 'default', 0)",
        params![ws.id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path, preferred_app, sort_order)
         VALUES ('stub-file', ?1, 'link', 'Specs PDF', 'file:Specs #1.pdf', 'default', 1)",
        params![ws.id],
    )
    .unwrap();
    assert!(orion_lib::path_portability::is_unlinked_resource("folder", "orion"));
    assert!(orion_lib::path_portability::is_unlinked_resource("link", "file:Specs #1.pdf"));

    // Cancelling the picker (None) returns Ok(None) and leaves the stub untouched.
    let cancelled = commands::link_resource_local_path_in_conn(&conn, "stub-folder", None).unwrap();
    assert!(cancelled.is_none());

    // Unknown resource id returns an error.
    assert!(commands::link_resource_local_path_in_conn(&conn, "missing-id", None).is_err());

    // Linking a folder stub stores the chosen native path and clears unlinked status.
    #[cfg(target_os = "windows")]
    let native_folder = r"C:\OrionContractTest\Projects\orion";
    #[cfg(target_os = "macos")]
    let native_folder = "/OrionContractTest/Projects/orion";

    let linked_folder =
        commands::link_resource_local_path_in_conn(&conn, "stub-folder", Some(native_folder))
            .unwrap()
            .expect("linking folder stub must return updated Resource");
    assert_eq!(linked_folder.target_path, native_folder);
    assert!(!orion_lib::path_portability::is_unlinked_resource(
        &linked_folder.resource_type,
        &linked_folder.target_path
    ));

    // Linking a file-link stub normalizes the chosen native path to a file:// URL.
    let linked_file = commands::link_resource_local_path_in_conn(
        &conn,
        "stub-file",
        Some(SAMPLE_LOCAL_FILE_PATH),
    )
    .unwrap()
    .expect("linking file stub must return updated Resource");
    assert_eq!(linked_file.target_path, EXPECTED_LOCAL_FILE_URL);
    assert!(!orion_lib::path_portability::is_unlinked_resource(
        &linked_file.resource_type,
        &linked_file.target_path
    ));

    let linked_json = serde_json::to_value(&linked_file).unwrap();
    assert_json_keys(
        &linked_json,
        &[
            "id",
            "workspaceId",
            "type",
            "title",
            "targetPath",
            "preferredApp",
            "profileName",
            "sortOrder",
            "createdAt",
        ],
    );
    assert_eq!(linked_json["targetPath"], EXPECTED_LOCAL_FILE_URL);
}

#[test]
fn unlinked_resources_route_to_open_workspace_in_keyword_and_semantic_search() {
    let conn = db::open_in_memory().unwrap();
    let ws = commands::create_workspace_in_conn(
        &conn,
        serde_json::from_value(json!({ "name": "Routing Hub" })).unwrap(),
    )
    .unwrap();

    #[cfg(target_os = "windows")]
    let (foreign_folder, foreign_file_url) = (
        "/Users/alice/routing-foreign-repo",
        "file:///Users/alice/routing-foreign.pdf",
    );
    #[cfg(target_os = "macos")]
    let (foreign_folder, foreign_file_url) = (
        r"C:\Users\alice\routing-foreign-repo",
        "file:///C:/Users/alice/routing-foreign.pdf",
    );

    // Linked resources (web link, native folder, native file link).
    let web_link = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "link",
            "title": "Routing Web Link",
            "targetPath": "https://docs.orion.dev/routing"
        }))
        .unwrap(),
    )
    .unwrap();
    let native_folder = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "folder",
            "title": "Routing Native Folder",
            "targetPath": SAMPLE_FOLDER_PATH
        }))
        .unwrap(),
    )
    .unwrap();
    let native_file = commands::create_resource_in_conn(
        &conn,
        serde_json::from_value(json!({
            "workspaceId": ws.id,
            "type": "link",
            "title": "Routing Native File",
            "targetPath": SAMPLE_LOCAL_FILE_PATH
        }))
        .unwrap(),
    )
    .unwrap();

    // Unlinked resources: portable stubs + foreign-OS absolute paths.
    conn.execute(
        "INSERT INTO resources (id, workspace_id, type, title, target_path, preferred_app, sort_order)
         VALUES
           ('stub-folder', ?1, 'folder', 'Routing Stub Folder', 'orion-stub', 'default', 3),
           ('stub-file', ?1, 'link', 'Routing Stub File', 'file:guide.pdf', 'default', 4),
           ('foreign-folder', ?1, 'folder', 'Routing Foreign Folder', ?2, 'default', 5),
           ('foreign-file', ?1, 'link', 'Routing Foreign File', ?3, 'default', 6)",
        params![ws.id, foreign_folder, foreign_file_url],
    )
    .unwrap();

    // Keyword search: unscoped and scoped (/folder, /link) route unlinked items to open_workspace.
    let keyword_all = commands::search_keyword_in_conn(&conn, "Routing").unwrap();
    fn by_title<'a>(
        results: &'a [orion_lib::models::SearchResult],
        title: &str,
    ) -> &'a orion_lib::models::SearchResult {
        results
            .iter()
            .find(|r| r.title == title)
            .unwrap_or_else(|| panic!("expected search result titled '{title}' in {results:?}"))
    }

    for (title, expected_id, expected_type) in [
        ("Routing Web Link", web_link.id.as_str(), "link"),
        ("Routing Native Folder", native_folder.id.as_str(), "folder"),
        ("Routing Native File", native_file.id.as_str(), "link"),
    ] {
        let hit = by_title(&keyword_all, title);
        assert_eq!(hit.item_type, expected_type);
        assert_eq!(hit.action, "launch_resource", "{title} should launch");
        assert_eq!(hit.id, expected_id, "{title} should carry resource id");
    }

    for (title, expected_type, expected_subtitle) in [
        ("Routing Stub Folder", "folder", "orion-stub"),
        ("Routing Stub File", "link", "file:guide.pdf"),
        ("Routing Foreign Folder", "folder", foreign_folder),
        ("Routing Foreign File", "link", foreign_file_url),
    ] {
        let hit = by_title(&keyword_all, title);
        assert_eq!(hit.item_type, expected_type);
        assert_eq!(hit.subtitle, expected_subtitle);
        assert_eq!(
            hit.action, "open_workspace",
            "{title} must route to open_workspace in keyword search"
        );
        assert_eq!(
            hit.id, ws.id,
            "{title} must target its owning workspace id in keyword search"
        );
    }

    // Scoped /folder and /link searches preserve the same routing.
    let folder_hits = commands::search_keyword_in_conn(&conn, "/folder Routing").unwrap();
    assert_eq!(
        by_title(&folder_hits, "Routing Stub Folder").action,
        "open_workspace"
    );
    assert_eq!(by_title(&folder_hits, "Routing Stub Folder").id, ws.id);
    assert_eq!(
        by_title(&folder_hits, "Routing Native Folder").action,
        "launch_resource"
    );

    let link_hits = commands::search_keyword_in_conn(&conn, "/link Routing").unwrap();
    assert_eq!(
        by_title(&link_hits, "Routing Foreign File").action,
        "open_workspace"
    );
    assert_eq!(by_title(&link_hits, "Routing Foreign File").id, ws.id);
    assert_eq!(
        by_title(&link_hits, "Routing Web Link").action,
        "launch_resource"
    );

    // Semantic search: index all resources and verify KNN hydration routes unlinked items identically.
    for (id, kind) in [
        (web_link.id.as_str(), "link"),
        (native_folder.id.as_str(), "folder"),
        (native_file.id.as_str(), "link"),
        ("stub-folder", "folder"),
        ("stub-file", "link"),
        ("foreign-folder", "folder"),
        ("foreign-file", "link"),
    ] {
        insert_dummy_vector(&conn, id, kind);
    }
    let query_blob = embedding_to_blob(&vec![0.1f32; EMBEDDING_DIM]);
    let semantic_hits = commands::search_semantic_in_conn(&conn, &query_blob).unwrap();

    for (title, expected_id) in [
        ("Routing Web Link", web_link.id.as_str()),
        ("Routing Native Folder", native_folder.id.as_str()),
        ("Routing Native File", native_file.id.as_str()),
    ] {
        let hit = by_title(&semantic_hits, title);
        assert_eq!(
            hit.action, "launch_resource",
            "{title} should launch in semantic search"
        );
        assert_eq!(hit.id, expected_id);
    }

    for title in [
        "Routing Stub Folder",
        "Routing Stub File",
        "Routing Foreign Folder",
        "Routing Foreign File",
    ] {
        let hit = by_title(&semantic_hits, title);
        assert_eq!(
            hit.action, "open_workspace",
            "{title} must route to open_workspace in semantic search"
        );
        assert_eq!(
            hit.id, ws.id,
            "{title} must target its owning workspace id in semantic search"
        );
    }

    // Relinking a stub immediately restores launch_resource in both keyword and semantic search.
    commands::link_resource_local_path_in_conn(&conn, "stub-folder", Some(SAMPLE_FOLDER_PATH))
        .unwrap()
        .expect("relinking stub-folder must succeed");

    let keyword_after = commands::search_keyword_in_conn(&conn, "/folder Routing Stub").unwrap();
    assert_eq!(keyword_after.len(), 1);
    assert_eq!(keyword_after[0].action, "launch_resource");
    assert_eq!(keyword_after[0].id, "stub-folder");

    let semantic_after = commands::search_semantic_in_conn(&conn, &query_blob).unwrap();
    let relinked_sem = by_title(&semantic_after, "Routing Stub Folder");
    assert_eq!(relinked_sem.action, "launch_resource");
    assert_eq!(relinked_sem.id, "stub-folder");
}
