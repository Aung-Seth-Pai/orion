//! Workspace sharing (`.orionpack`) IPC commands.
//!
//! Keeps native save dialogs and filesystem writes on the Rust side so the
//! webview never needs wildcard filesystem write grants (`E9`).

use rusqlite::params_from_iter;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tokio::task::spawn_blocking;

use crate::db::Db;
use crate::import_planner::{
    apply_import_plan, build_preview, load_recipient_snapshot, plan_import_with_modules,
    ImportPackInput, ImportPlan, PackFileKind, PackImportSummary, PackPreview,
    WorkspaceImportChoice,
};
use crate::modules::{enabled_modules, is_module_enabled, EnabledModules, ModuleId};
use crate::pack_codec::{
    classify_file, normalize_workspace_ids, suggested_pack_filename, write_pack_to_path,
    ClassifiedFile, PackExportOptions,
};
use crate::platform;
use crate::secret_scanner::{
    scan_scripts, ScanEnvVarInput, ScanScriptInput, ScriptSecretWarning,
};

use super::{
    lock_db, resource_index_text, spawn_index_items, IndexableItem, INDEX_SCRIPT, INDEX_WORKSPACE,
};

fn sql_placeholders(count: usize) -> String {
    (1..=count)
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Connection-level core behind [`scan_pack_export`].
pub fn scan_pack_export_from_conn(
    conn: &rusqlite::Connection,
    workspace_ids: &[String],
    include_scripts: bool,
    home_dir: Option<&str>,
    username: Option<&str>,
) -> Result<Vec<ScriptSecretWarning>, String> {
    if !include_scripts {
        return Ok(Vec::new());
    }
    let requested = normalize_workspace_ids(workspace_ids);
    if requested.is_empty() {
        return Ok(Vec::new());
    }

    let ph = sql_placeholders(requested.len());

    let scripts: Vec<ScanScriptInput> = {
        let sql = format!(
            "SELECT id, workspace_id, title, script_content
             FROM automation_scripts
             WHERE workspace_id IN ({ph})
             ORDER BY sort_order ASC, created_at ASC, rowid ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare secret scan scripts query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(requested.iter()), |row| {
                Ok(ScanScriptInput {
                    script_id: row.get(0)?,
                    workspace_id: row.get(1)?,
                    script_title: row.get(2)?,
                    script_content: row.get(3)?,
                })
            })
            .map_err(|e| format!("failed to query scripts for secret scan: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read script row for secret scan: {e}"))?
    };

    if scripts.is_empty() {
        return Ok(Vec::new());
    }

    let env_vars: Vec<ScanEnvVarInput> = {
        let sql = format!(
            "SELECT env_key, env_value
             FROM workspace_env_vars
             WHERE workspace_id IN ({ph})
             ORDER BY workspace_id ASC, env_key COLLATE NOCASE ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare secret scan env vars query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(requested.iter()), |row| {
                Ok(ScanEnvVarInput {
                    env_key: row.get(0)?,
                    env_value: row.get(1)?,
                })
            })
            .map_err(|e| format!("failed to query env vars for secret scan: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read env var row for secret scan: {e}"))?
    };

    Ok(scan_scripts(&scripts, home_dir, username, &env_vars))
}

/// Scans the selected workspaces' scripts for potential hard-coded secrets
/// (home path, username, or current env var values) before pack export.
#[tauri::command]
pub async fn scan_pack_export(
    db: State<'_, Db>,
    workspace_ids: Vec<String>,
    include_scripts: bool,
) -> Result<Vec<ScriptSecretWarning>, String> {
    if !include_scripts {
        return Ok(Vec::new());
    }
    let normalized_ids = normalize_workspace_ids(&workspace_ids);
    if normalized_ids.is_empty() {
        return Ok(Vec::new());
    }
    let home_dir = platform::current_user_home_dir();
    let username = platform::current_username();
    let conn = db.0.clone();
    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        if !is_module_enabled(&guard, ModuleId::Automation) {
            return Ok(Vec::new());
        }
        scan_pack_export_from_conn(
            &guard,
            &normalized_ids,
            true,
            home_dir.as_deref(),
            username.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Opens the native save dialog on the Rust side with a suggested `.orionpack`
/// filename and writes the selected workspaces as a privacy-safe pack,
/// optionally sealed with the existing AES-256-GCM/Argon2id envelope when
/// `password` is provided.
///
/// Returning `None` means the user cancelled the dialog; no database read or
/// Argon2id key derivation happens in that case. The pack is built (and
/// encrypted, if requested) completely before touching the destination path so
/// errors leave any existing file untouched.
#[tauri::command]
pub async fn export_pack_to_file(
    app: AppHandle,
    db: State<'_, Db>,
    workspace_ids: Vec<String>,
    options: PackExportOptions,
    suggested_name: Option<String>,
    password: Option<String>,
) -> Result<Option<String>, String> {
    let normalized_ids = normalize_workspace_ids(&workspace_ids);
    if normalized_ids.is_empty() {
        return Err("Select at least one workspace to export".into());
    }

    let file_name = suggested_pack_filename(normalized_ids.len(), suggested_name.as_deref());

    let chosen = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut builder = app
            .dialog()
            .file()
            .set_file_name(&file_name)
            .add_filter("Orion Workspace Pack", &["orionpack"]);
        if let Some(main_window) = app.get_webview_window("main") {
            builder = builder.set_parent(&main_window);
        }
        builder.save_file(move |file_path| {
            let _ = tx.send(file_path);
        });
        rx.await
            .map_err(|_| "save dialog closed unexpectedly".to_string())?
    };

    // Cancel performs zero database work and zero key derivation.
    let Some(file_path) = chosen else {
        return Ok(None);
    };
    let dest = file_path
        .into_path()
        .map_err(|e| format!("invalid pack save path: {e}"))?;

    let conn = db.0.clone();
    let saved_path = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        let enabled = enabled_modules(&guard);
        let effective_options = PackExportOptions {
            include_scripts: options.include_scripts && enabled.automation,
            include_env_keys: options.include_env_keys && enabled.automation,
            include_tasks: options.include_tasks && enabled.tasks,
            local_path_mode: options.local_path_mode,
        };
        write_pack_to_path(
            &guard,
            &dest,
            &normalized_ids,
            &effective_options,
            password.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    Ok(Some(saved_path))
}

/// Connection-level core behind [`preview_workspace_pack`].
pub fn preview_workspace_pack_from_conn(
    conn: &rusqlite::Connection,
    text: &str,
    password: Option<&str>,
) -> Result<PackPreview, String> {
    match classify_file(text, password)? {
        ClassifiedFile::EncryptedNeedsPassword => Ok(PackPreview::needs_password()),
        ClassifiedFile::WorkspacePack(pack) => {
            let snapshot = load_recipient_snapshot(conn)?;
            let input = ImportPackInput::from_workspace_pack(pack);
            Ok(build_preview(&input, PackFileKind::WorkspacePack, &snapshot))
        }
        ClassifiedFile::FullBackup(payload) => {
            let snapshot = load_recipient_snapshot(conn)?;
            let input = ImportPackInput::from_backup_payload(payload);
            Ok(build_preview(&input, PackFileKind::FullBackup, &snapshot))
        }
    }
}

/// Read-only preview of a `.orionpack` file before additive import.
#[tauri::command]
pub async fn preview_workspace_pack(
    db: State<'_, Db>,
    text: String,
    password: Option<String>,
) -> Result<PackPreview, String> {
    let conn = db.0.clone();
    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        preview_workspace_pack_from_conn(&guard, &text, password.as_deref())
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Collects every newly inserted workspace, resource, and script from `plan`
/// using the exact same index text as individual CRUD commands.
pub fn collect_import_plan_index_items(plan: &ImportPlan) -> Vec<IndexableItem> {
    let mut items =
        Vec::with_capacity(plan.workspaces.len() + plan.resources.len() + plan.scripts.len());

    for w in &plan.workspaces {
        items.push(IndexableItem {
            id: w.id.clone(),
            item_type: INDEX_WORKSPACE.to_string(),
            text: w.name.clone(),
        });
    }
    for r in &plan.resources {
        items.push(IndexableItem {
            id: r.id.clone(),
            item_type: r.resource_type.clone(),
            text: resource_index_text(&r.title, &r.target_path),
        });
    }
    for s in &plan.scripts {
        items.push(IndexableItem {
            id: s.id.clone(),
            item_type: INDEX_SCRIPT.to_string(),
            text: s.title.clone(),
        });
    }

    items
}

/// Connection-level pack import core with explicit module enforcement,
/// returning both the summary and the newly imported items queued for
/// background semantic indexing.
pub fn import_workspace_pack_with_modules_into_conn(
    conn: &mut rusqlite::Connection,
    text: &str,
    password: Option<&str>,
    choices: &[WorkspaceImportChoice],
    enabled: EnabledModules,
) -> Result<(PackImportSummary, Vec<IndexableItem>), String> {
    let input = match classify_file(text, password)? {
        ClassifiedFile::EncryptedNeedsPassword => {
            return Err(
                "This workspace pack is encrypted. Enter the password it was exported with.".into(),
            );
        }
        ClassifiedFile::WorkspacePack(pack) => ImportPackInput::from_workspace_pack(pack),
        ClassifiedFile::FullBackup(payload) => ImportPackInput::from_backup_payload(payload),
    };

    let snapshot = load_recipient_snapshot(conn)?;
    let plan = plan_import_with_modules(&input, &snapshot, choices, enabled);
    let summary = apply_import_plan(conn, &plan)?;
    let index_items = collect_import_plan_index_items(&plan);
    Ok((summary, index_items))
}

/// Connection-level core behind [`import_workspace_pack`] enforcing the
/// recipient database's enabled modules and returning both the summary and the
/// newly imported items queued for background semantic indexing.
pub fn import_workspace_pack_with_index_items_into_conn(
    conn: &mut rusqlite::Connection,
    text: &str,
    password: Option<&str>,
    choices: &[WorkspaceImportChoice],
) -> Result<(PackImportSummary, Vec<IndexableItem>), String> {
    let enabled = enabled_modules(conn);
    import_workspace_pack_with_modules_into_conn(conn, text, password, choices, enabled)
}

/// Legacy v0.7 connection-level import helper assuming all optional modules are
/// enabled (pinned by E3 `commands_contract.rs` on bare in-memory databases).
/// Production [`import_workspace_pack`] and module-aware tests call
/// [`import_workspace_pack_with_index_items_into_conn`].
pub fn import_workspace_pack_into_conn(
    conn: &mut rusqlite::Connection,
    text: &str,
    password: Option<&str>,
    choices: &[WorkspaceImportChoice],
) -> Result<PackImportSummary, String> {
    import_workspace_pack_with_modules_into_conn(
        conn,
        text,
        password,
        choices,
        EnabledModules {
            tasks: true,
            automation: true,
        },
    )
    .map(|(summary, _)| summary)
}

/// Plans and atomically applies an additive workspace pack import, then queues
/// newly imported workspaces, resources, and scripts for background semantic
/// embedding when semantic search is enabled without blocking the response.
#[tauri::command]
pub async fn import_workspace_pack(
    app: AppHandle,
    db: State<'_, Db>,
    text: String,
    password: Option<String>,
    choices: Vec<WorkspaceImportChoice>,
) -> Result<PackImportSummary, String> {
    let conn = db.0.clone();
    let (summary, index_items) = spawn_blocking(move || {
        let mut guard = lock_db(&conn)?;
        import_workspace_pack_with_index_items_into_conn(
            &mut guard,
            &text,
            password.as_deref(),
            &choices,
        )
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    spawn_index_items(&db, &app, index_items);
    Ok(summary)
}
