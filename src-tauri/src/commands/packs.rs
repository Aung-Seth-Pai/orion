//! Workspace sharing (`.orionpack`) IPC commands.
//!
//! Keeps native save dialogs and filesystem writes on the Rust side so the
//! webview never needs wildcard filesystem write grants (`E9`).

use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tokio::task::spawn_blocking;

use crate::db::Db;
use crate::pack_codec::{
    normalize_workspace_ids, suggested_pack_filename, write_pack_to_path, PackExportOptions,
};

use super::lock_db;

/// Opens the native save dialog on the Rust side with a suggested `.orionpack`
/// filename and writes the selected workspaces as a privacy-safe pack.
///
/// Returning `None` means the user cancelled the dialog; no database read
/// happens in that case. The pack is built completely before touching the
/// destination path so errors leave any existing file untouched.
///
/// COMPROMISE(026): Optional password encryption in `export_pack_to_file` is
/// deferred to `issues/027-script-secret-scanner-and-pack-encryption.md`.
/// COMPROMISE(026): Inline pre-export script secret-scan warnings are deferred
/// to `issues/027-script-secret-scanner-and-pack-encryption.md`.
/// COMPROMISE(026): Real-desktop verification of the native `.orionpack` save
/// dialog is deferred to `issues/031-real-desktop-qa-walkthrough-v070.md`.
#[tauri::command]
pub async fn export_pack_to_file(
    app: AppHandle,
    db: State<'_, Db>,
    workspace_ids: Vec<String>,
    options: PackExportOptions,
    suggested_name: Option<String>,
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

    // Cancel performs zero database work.
    let Some(file_path) = chosen else {
        return Ok(None);
    };
    let dest = file_path
        .into_path()
        .map_err(|e| format!("invalid pack save path: {e}"))?;

    let conn = db.0.clone();
    let saved_path = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        write_pack_to_path(&guard, &dest, &normalized_ids, &options)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    Ok(Some(saved_path))
}
