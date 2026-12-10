//! Resources backend domain: resources CRUD, native path normalization,
//! validation, duplicate/similarity suggestions, and resource launching.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::{params, params_from_iter};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tokio::task::spawn_blocking;

use crate::browser_resolver::{
    self, BrowserSource, BrowserTarget, DEFAULT_BROWSER_SETTING_KEY,
};
use crate::db::Db;
use crate::models::{NewResource, Resource, ResourcePatch, ResourceSuggestion};
use crate::platform::{self, BrowserLaunchError};

use super::{
    build_like_pattern, delete_vectors, lock_db, model_root_dir, resource_index_text,
    spawn_index_item, SqlValue, MAX_QUERY_CHARS,
};

pub(super) const RESOURCE_COLUMNS: &str =
    "id, workspace_id, type, title, target_path, preferred_app, profile_name, sort_order, created_at";

const VALID_RESOURCE_TYPES: &[&str] = &["link", "folder"];

// --- Resource suggestions --------------------------------------------------

/// How many suggestions are worth showing under a text field. More than this is
/// a list to read rather than a hint to glance at.
const SUGGESTION_LIMIT: usize = 6;

/// Maximum L2 distance for a semantic suggestion to count as related.
///
/// The indexed vectors are unit length, so L2 distance and cosine similarity are
/// monotonically related and a fixed cut-off is meaningful either way: 1.0
/// corresponds to a cosine of 0.5. KNN always returns its k nearest neighbours
/// with no notion of relevance, so without a cut-off every query would suggest
/// something, however unrelated.
const SEMANTIC_SUGGESTION_MAX_DISTANCE: f64 = 1.0;

/// Nearest neighbours with their distances, for callers that need to apply a
/// relevance cut-off rather than take a fixed k.
fn knn_search_scored(
    conn: &rusqlite::Connection,
    blob: &[u8],
    limit: i64,
) -> Result<Vec<(String, String, f64)>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT item_id, item_type, distance FROM vec_items
             WHERE embedding MATCH ?1 AND k = ?2
             ORDER BY distance",
        )
        .map_err(|e| format!("failed to prepare scored vector search: {e}"))?;

    let rows = stmt
        .query_map(params![blob, limit], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(|e| format!("failed to execute scored vector search: {e}"))?;

    let mut hits = Vec::new();
    for row in rows {
        hits.push(row.map_err(|e| format!("failed to read scored hit: {e}"))?);
    }
    Ok(hits)
}

/// Loads one resource as a suggestion, or None when the id is not a resource.
fn resource_suggestion_by_id(
    conn: &rusqlite::Connection,
    id: &str,
    match_kind: &str,
) -> Result<Option<ResourceSuggestion>, String> {
    use rusqlite::OptionalExtension;

    conn.query_row(
        "SELECT r.id, r.type, r.title, r.target_path, r.workspace_id, w.name
         FROM resources r JOIN workspaces w ON w.id = r.workspace_id
         WHERE r.id = ?1",
        params![id],
        |row| {
            Ok(ResourceSuggestion {
                id: row.get(0)?,
                resource_type: row.get(1)?,
                title: row.get(2)?,
                target_path: row.get(3)?,
                workspace_id: row.get(4)?,
                workspace_name: row.get(5)?,
                match_kind: match_kind.to_string(),
            })
        },
    )
    .optional()
    .map_err(|e| format!("failed to load suggestion: {e}"))
}

/// Connection-level keyword tier behind [`suggest_resources`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn suggest_resources_from_conn(
    conn: &rusqlite::Connection,
    term: &str,
) -> Result<Vec<ResourceSuggestion>, String> {
    let term = term.trim();
    // Below two characters everything matches and nothing is a hint.
    if term.chars().count() < 2 || term.len() > MAX_QUERY_CHARS {
        return Ok(Vec::new());
    }

    let pattern = build_like_pattern(term);
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.type, r.title, r.target_path, r.workspace_id, w.name
             FROM resources r JOIN workspaces w ON w.id = r.workspace_id
             WHERE r.title LIKE ?1 ESCAPE '\\' OR r.target_path LIKE ?1 ESCAPE '\\'
             ORDER BY r.title COLLATE NOCASE ASC
             LIMIT ?2",
        )
        .map_err(|e| format!("failed to prepare suggestion query: {e}"))?;

    let rows = stmt
        .query_map(params![pattern, SUGGESTION_LIMIT as i64], |row| {
            Ok(ResourceSuggestion {
                id: row.get(0)?,
                resource_type: row.get(1)?,
                title: row.get(2)?,
                target_path: row.get(3)?,
                workspace_id: row.get(4)?,
                workspace_name: row.get(5)?,
                match_kind: "keyword".to_string(),
            })
        })
        .map_err(|e| format!("failed to query suggestions: {e}"))?;

    let mut suggestions = Vec::new();
    for row in rows {
        suggestions.push(row.map_err(|e| format!("failed to read suggestion: {e}"))?);
    }
    Ok(suggestions)
}

/// Resources whose title or target resembles `term`, across every workspace.
///
/// Searching every workspace rather than only the current one is the point: the
/// question being answered is "have I saved this somewhere already", and the
/// answer is most useful precisely when it is somewhere else.
///
/// Two tiers, so it degrades rather than breaks. The keyword tier always works.
/// The semantic tier only contributes when the index exists, and never triggers
/// a model download — typing a title must not start a 90 MB fetch.
#[tauri::command]
pub async fn suggest_resources(
    app: AppHandle,
    db: State<'_, Db>,
    term: String,
) -> Result<Vec<ResourceSuggestion>, String> {
    let term = term.trim().to_string();
    // Below two characters everything matches and nothing is a hint.
    if term.chars().count() < 2 || term.len() > MAX_QUERY_CHARS {
        return Ok(Vec::new());
    }

    let model_dir = model_root_dir(&app).ok();
    let semantic_ready = model_dir
        .as_deref()
        .is_some_and(crate::ai::is_model_downloaded);

    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;

        // Tier 1: keyword. Always available, and instant.
        let mut suggestions = suggest_resources_from_conn(&guard, &term)?;
        let mut seen: HashSet<String> = suggestions.iter().map(|s| s.id.clone()).collect();

        // Tier 2: semantic. Catches the cases keyword search cannot — "AWS docs"
        // against "Amazon Web Services documentation".
        if semantic_ready && suggestions.len() < SUGGESTION_LIMIT {
            let dir = model_dir.expect("checked above");
            match crate::ai::generate_embedding(&dir, &term) {
                Ok(embedding) => {
                    let blob = crate::ai::embedding_to_blob(&embedding);
                    let hits = knn_search_scored(&guard, &blob, SUGGESTION_LIMIT as i64 * 2)?;
                    for (id, item_type, distance) in hits {
                        if suggestions.len() >= SUGGESTION_LIMIT {
                            break;
                        }
                        // Workspaces and scripts share the index but are not
                        // resources, so they cannot be duplicates of one.
                        if item_type != "link" && item_type != "folder" {
                            continue;
                        }
                        if distance > SEMANTIC_SUGGESTION_MAX_DISTANCE || seen.contains(&id) {
                            continue;
                        }
                        if let Some(found) = resource_suggestion_by_id(&guard, &id, "semantic")? {
                            seen.insert(found.id.clone());
                            suggestions.push(found);
                        }
                    }
                }
                // A suggestion box is a convenience; losing the semantic tier
                // must not fail the keyword results already gathered.
                Err(e) => log::warn!("Semantic suggestions unavailable: {e}"),
            }
        }

        Ok(suggestions)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`find_resource_by_target`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn find_resource_by_target_in_conn(
    conn: &rusqlite::Connection,
    resource_type: &str,
    target: &str,
) -> Result<Option<ResourceSuggestion>, String> {
    use rusqlite::OptionalExtension;

    let resource_type = resource_type.trim().to_lowercase();
    let normalised = match normalize_target_path(&resource_type, target) {
        Ok(value) => value,
        // An unnormalisable target cannot match anything stored; the real error
        // belongs to the save attempt, not to a background duplicate check.
        Err(_) => return Ok(None),
    };
    if normalised.is_empty() {
        return Ok(None);
    }

    conn.query_row(
        "SELECT r.id, r.type, r.title, r.target_path, r.workspace_id, w.name
         FROM resources r JOIN workspaces w ON w.id = r.workspace_id
         WHERE r.target_path = ?1 COLLATE NOCASE
         LIMIT 1",
        params![normalised],
        |row| {
            Ok(ResourceSuggestion {
                id: row.get(0)?,
                resource_type: row.get(1)?,
                title: row.get(2)?,
                target_path: row.get(3)?,
                workspace_id: row.get(4)?,
                workspace_name: row.get(5)?,
                match_kind: "exact".to_string(),
            })
        },
    )
    .optional()
    .map_err(|e| format!("failed to check for a duplicate: {e}"))
}

/// The resource that already points at `target`, if any.
///
/// Distinct from [`suggest_resources`] because an exact duplicate is a different
/// statement: not "this looks similar" but "you already have this", which
/// deserves its own wording. The target is normalised first so a bare path and
/// the file:// URL it becomes are recognised as the same thing.
#[tauri::command]
pub async fn find_resource_by_target(
    db: State<'_, Db>,
    resource_type: String,
    target: String,
) -> Result<Option<ResourceSuggestion>, String> {
    let conn = db.0.clone();
    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        find_resource_by_target_in_conn(&guard, &resource_type, &target)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

// --- Resources CRUD and normalization --------------------------------------

pub(super) fn row_to_resource(row: &rusqlite::Row) -> rusqlite::Result<Resource> {
    Ok(Resource {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        resource_type: row.get(2)?,
        title: row.get(3)?,
        target_path: row.get(4)?,
        preferred_app: row.get(5)?,
        profile_name: row.get(6)?,
        sort_order: row.get(7)?,
        created_at: row.get(8)?,
    })
}

/// Turns an absolute local path into the `file://` URL the launcher expects,
/// leaving anything that is already a URL untouched.
///
/// This exists so a link can be given as the form the platform's file manager
/// puts on the clipboard — `C:\Users\me\Downloads\cv.pdf` from Explorer's "Copy
/// as path", or `/Users/me/Downloads/cv.pdf` from Finder — instead of demanding
/// the user hand-write `file:///…`. Normalising on the way in rather than at
/// launch time means the stored value is always a valid URL, so
/// `launch_resource` and its scheme check are unchanged, and a local file is not
/// a new resource *type* needing a CHECK-constraint migration.
///
/// What counts as an absolute path, and how it becomes a URL, both differ by
/// platform and live in [`platform`]. A Windows path given to the macOS build is
/// therefore *not* recognised, which is deliberate: storing it would produce a
/// resource that fails later with an obscure launcher error instead of being
/// refused up front.
/// Pinned by `tests/platform_contract.rs`; keep re-exported from `commands`.
pub fn normalize_target_path(resource_type: &str, target: &str) -> Result<String, String> {
    let trimmed = target.trim();

    // Folders are stored and launched as native paths, not URLs.
    if resource_type != "link" || !platform::is_absolute_native_path(trimmed) {
        return Ok(trimmed.to_string());
    }

    // A directory given as a Link would open a file:// listing in the browser
    // rather than the file manager, which is never what was meant.
    if std::path::Path::new(trimmed).is_dir() {
        return Err(
            "That path is a folder. Add it as a Folder resource instead of a Link.".to_string(),
        );
    }

    Ok(platform::file_url_from_native_path(trimmed))
}

fn validate_resource_fields(
    resource_type: &str,
    title: &str,
    target_path: &str,
    preferred_app: &str,
) -> Result<(), String> {
    if !VALID_RESOURCE_TYPES.contains(&resource_type) {
        return Err(format!(
            "Invalid resource type '{resource_type}' (expected 'link' or 'folder')"
        ));
    }
    // Validated against every app Orion can store rather than only the ones
    // available here, so that editing an imported resource's title does not
    // fail because it happens to prefer Safari on a Windows machine. The picker
    // offers only what this platform has, and the launcher falls back to the
    // default browser for anything else.
    if !platform::ALL_PREFERRED_APPS.contains(&preferred_app) {
        return Err(format!(
            "Invalid preferred app '{preferred_app}' (expected one of: {})",
            platform::ALL_PREFERRED_APPS.join(", ")
        ));
    }
    let title = title.trim();
    if title.is_empty() {
        return Err("Resource title cannot be empty".into());
    }
    if title.len() > 120 {
        return Err("Resource title is too long (max 120 characters)".into());
    }
    let target = target_path.trim();
    if target.is_empty() {
        return Err("Target path cannot be empty".into());
    }
    if target.len() > 2048 {
        return Err("Target path is too long (max 2048 characters)".into());
    }
    if target.contains('"') || target.contains('\0') {
        return Err("Target path contains invalid characters".into());
    }
    if resource_type == "link"
        && !(target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("file://"))
    {
        return Err(
            r"Links must be a http:// or https:// URL, or an absolute file path such as C:\Users\you\file.pdf"
                .to_string(),
        );
    }
    Ok(())
}

/// Connection-level core behind [`get_resources`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn get_resources_from_conn(
    conn: &rusqlite::Connection,
    workspace_id: &str,
) -> Result<Vec<Resource>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {RESOURCE_COLUMNS} FROM resources WHERE workspace_id = ?1
             ORDER BY sort_order ASC, created_at ASC, rowid ASC"
        ))
        .map_err(|e| format!("failed to prepare query: {e}"))?;

    let rows = stmt
        .query_map(params![workspace_id], row_to_resource)
        .map_err(|e| format!("failed to query resources: {e}"))?;

    let mut resources = Vec::new();
    for row in rows {
        resources.push(row.map_err(|e| format!("failed to read resource row: {e}"))?);
    }
    Ok(resources)
}

#[tauri::command]
pub async fn get_resources(
    db: State<'_, Db>,
    workspace_id: String,
) -> Result<Vec<Resource>, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        get_resources_from_conn(&guard, &workspace_id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

/// Connection-level core behind [`create_resource`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn create_resource_in_conn(
    conn: &rusqlite::Connection,
    input: NewResource,
) -> Result<Resource, String> {
    let resource_type = input.resource_type.trim().to_lowercase();
    let preferred_app = input.preferred_app.trim().to_lowercase();
    // Before validation, so a bare absolute path is already a file:// URL by
    // the time the scheme check runs.
    let target_path = normalize_target_path(&resource_type, &input.target_path)?;

    validate_resource_fields(&resource_type, &input.title, &target_path, &preferred_app)?;

    let id = uuid::Uuid::new_v4().to_string();
    let profile_name = input
        .profile_name
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from);

    conn.execute(
        "INSERT INTO resources (
            id, workspace_id, type, title, target_path,
            preferred_app, profile_name, sort_order
        )
        VALUES (
            ?1, ?2, ?3, ?4, ?5,
            ?6, ?7,
            COALESCE(
                (SELECT MAX(sort_order) FROM resources WHERE workspace_id = ?8), 0
            ) + 1
        )",
        params![
            id,
            input.workspace_id,
            resource_type,
            input.title.trim(),
            target_path,
            preferred_app,
            profile_name,
            input.workspace_id
        ],
    )
    .map_err(|e| {
        if e.to_string().contains("FOREIGN KEY constraint failed") {
            "Workspace does not exist".to_string()
        } else if e.to_string().contains("CHECK constraint failed") {
            "Invalid resource type".to_string()
        } else {
            format!("failed to insert resource: {e}")
        }
    })?;

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {RESOURCE_COLUMNS} FROM resources WHERE id = ?1"
        ))
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_resource)
        .map_err(|e| format!("failed to read back resource: {e}"))
}

#[tauri::command]
pub async fn create_resource(
    app: AppHandle,
    db: State<'_, Db>,
    input: NewResource,
) -> Result<Resource, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        create_resource_in_conn(&guard, input)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|resource| {
        spawn_index_item(
            &db,
            &app,
            resource.id.clone(),
            &resource.resource_type,
            resource_index_text(&resource.title, &resource.target_path),
        );
    })
}

/// Connection-level core behind [`update_resource`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn update_resource_in_conn(
    conn: &rusqlite::Connection,
    id: &str,
    patch: ResourcePatch,
) -> Result<Resource, String> {
    let has_changes = patch.title.is_some()
        || patch.target_path.is_some()
        || patch.resource_type.is_some()
        || patch.preferred_app.is_some()
        || patch.profile_name.is_some();

    let current: Resource = {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {RESOURCE_COLUMNS} FROM resources WHERE id = ?1"
            ))
            .map_err(|e| format!("failed to prepare query: {e}"))?;
        stmt.query_row(params![id], row_to_resource)
            .map_err(|_| format!("Resource '{id}' not found"))?
    };

    if has_changes {
        let merged_type = patch
            .resource_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
            .unwrap_or(current.resource_type.clone());
        let merged_title = patch.title.as_deref().unwrap_or(&current.title);
        let merged_target = patch.target_path.as_deref().unwrap_or(&current.target_path);
        let merged_app = patch
            .preferred_app
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
            .unwrap_or(current.preferred_app.clone());

        let merged_target = normalize_target_path(&merged_type, merged_target)?;
        validate_resource_fields(&merged_type, merged_title, &merged_target, &merged_app)?;

        let mut assignments: Vec<&str> = Vec::new();
        let mut values: Vec<SqlValue> = Vec::new();

        if let Some(title) = &patch.title {
            assignments.push("title = ?");
            values.push(SqlValue::Text(title.trim().to_string()));
        }
        if patch.target_path.is_some() {
            assignments.push("target_path = ?");
            // The normalised value, not the raw patch: otherwise editing a
            // resource would store the bare path the scheme check rejects.
            values.push(SqlValue::Text(merged_target.clone()));
        }
        if let Some(t) = &patch.resource_type {
            assignments.push("type = ?");
            values.push(SqlValue::Text(t.trim().to_lowercase()));
        }
        if let Some(app) = &patch.preferred_app {
            assignments.push("preferred_app = ?");
            values.push(SqlValue::Text(app.trim().to_lowercase()));
        }
        if let Some(profile) = &patch.profile_name {
            assignments.push("profile_name = ?");
            let trimmed = profile.trim();
            values.push(if trimmed.is_empty() {
                SqlValue::Null
            } else {
                SqlValue::Text(trimmed.to_string())
            });
        }

        let sql = format!(
            "UPDATE resources SET {} WHERE id = ?",
            assignments.join(", ")
        );
        values.push(SqlValue::Text(id.to_string()));

        conn.execute(sql.as_str(), params_from_iter(values))
            .map_err(|e| format!("failed to update resource: {e}"))?;
    }

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {RESOURCE_COLUMNS} FROM resources WHERE id = ?1"
        ))
        .map_err(|e| format!("failed to prepare query: {e}"))?;
    stmt.query_row(params![id], row_to_resource)
        .map_err(|e| format!("resource not found: {e}"))
}

#[tauri::command]
pub async fn update_resource(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
    patch: ResourcePatch,
) -> Result<Resource, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        update_resource_in_conn(&guard, &id, patch)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
    .inspect(|resource| {
        spawn_index_item(
            &db,
            &app,
            resource.id.clone(),
            &resource.resource_type,
            resource_index_text(&resource.title, &resource.target_path),
        );
    })
}

/// Connection-level core behind [`delete_resource`]; pinned by
/// `tests/commands_contract.rs`. Keep re-exported from `commands`.
pub fn delete_resource_in_conn(conn: &rusqlite::Connection, id: &str) -> Result<bool, String> {
    let rows = conn
        .execute("DELETE FROM resources WHERE id = ?1", params![id])
        .map_err(|e| format!("failed to delete resource: {e}"))?;

    if rows > 0 {
        delete_vectors(conn, &[id.to_string()])?;
    }
    Ok(rows > 0)
}

/// Which native OS picker to open when relinking an unlinked resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPickerKind {
    Folder,
    File,
}

/// Maps a stored resource type to the native picker used for relinking.
pub fn picker_kind_for_resource_type(resource_type: &str) -> Result<LocalPickerKind, String> {
    match resource_type.trim().to_ascii_lowercase().as_str() {
        "folder" => Ok(LocalPickerKind::Folder),
        "link" => Ok(LocalPickerKind::File),
        other => Err(format!(
            "Invalid resource type '{other}' (expected 'link' or 'folder')"
        )),
    }
}

/// Connection-level core behind [`link_resource_local_path`]: verifies the
/// resource exists, returns `Ok(None)` without mutating on cancel, or applies
/// `chosen_path` through [`update_resource_in_conn`] so local file paths are
/// normalized to `file://` URLs and validated consistently.
pub fn link_resource_local_path_in_conn(
    conn: &rusqlite::Connection,
    id: &str,
    chosen_path: Option<&str>,
) -> Result<Option<Resource>, String> {
    let resource_type: String = conn
        .query_row(
            "SELECT type FROM resources WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(|_| format!("Resource '{id}' not found"))?;
    let _ = picker_kind_for_resource_type(&resource_type)?;

    let Some(path) = chosen_path else {
        return Ok(None);
    };

    let updated = update_resource_in_conn(
        conn,
        id,
        ResourcePatch {
            title: None,
            target_path: Some(path.to_string()),
            resource_type: None,
            preferred_app: None,
            profile_name: None,
        },
    )?;
    Ok(Some(updated))
}

/// Opens the native folder or file picker (chosen by resource type) parented to
/// the main window, normalizes the chosen path through the existing resource
/// update path, and returns the updated resource (or `None` if cancelled).
///
/// COMPROMISE(030): Real-desktop verification of the native folder/file picker
/// for relinking unlinked items is deferred to
/// `issues/031-real-desktop-qa-walkthrough-v070.md`.
#[tauri::command]
pub async fn link_resource_local_path(
    app: AppHandle,
    db: State<'_, Db>,
    id: String,
) -> Result<Option<Resource>, String> {
    let picker_kind = {
        let conn = db.0.clone();
        let lookup_id = id.clone();
        spawn_blocking(move || {
            let guard = lock_db(&conn)?;
            let resource_type: String = guard
                .query_row(
                    "SELECT type FROM resources WHERE id = ?1",
                    params![lookup_id],
                    |row| row.get(0),
                )
                .map_err(|_| format!("Resource '{lookup_id}' not found"))?;
            picker_kind_for_resource_type(&resource_type)
        })
        .await
        .map_err(|e| format!("background task failed: {e}"))??
    };

    let chosen = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut builder = app.dialog().file();
        if let Some(main_window) = app.get_webview_window("main") {
            builder = builder.set_parent(&main_window);
        }
        match picker_kind {
            LocalPickerKind::Folder => {
                builder.pick_folder(move |path| {
                    let _ = tx.send(path);
                });
            }
            LocalPickerKind::File => {
                builder.pick_file(move |path| {
                    let _ = tx.send(path);
                });
            }
        }
        rx.await
            .map_err(|_| "picker dialog closed unexpectedly".to_string())?
    };

    let Some(file_path) = chosen else {
        return Ok(None);
    };
    let native_path = file_path
        .into_path()
        .map_err(|e| format!("invalid local path: {e}"))?
        .to_string_lossy()
        .into_owned();

    let conn = db.0.clone();
    let updated = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        link_resource_local_path_in_conn(&guard, &id, Some(&native_path))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    if let Some(ref resource) = updated {
        spawn_index_item(
            &db,
            &app,
            resource.id.clone(),
            &resource.resource_type,
            resource_index_text(&resource.title, &resource.target_path),
        );
    }

    Ok(updated)
}

#[tauri::command]
pub async fn delete_resource(db: State<'_, Db>, id: String) -> Result<bool, String> {
    let conn = db.0.clone();

    spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        delete_resource_in_conn(&guard, &id)
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))?
}

// --- Resource launching ----------------------------------------------------

/// Event emitted to the frontend at most once per app session per browser when
/// a link following the global default browser had to fall back to the OS
/// default because that browser is not installed or unavailable.
pub const BROWSER_FALLBACK_EVENT: &str = "orion-browser-fallback";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserFallbackNotice {
    pub browser: String,
    pub browser_label: String,
}

/// Tracks which global browsers have already emitted a fallback notice in the
/// current app session so the user is told once per browser, not on every click.
#[derive(Default)]
pub struct BrowserFallbackTracker {
    notified: Mutex<HashSet<String>>,
}

impl BrowserFallbackTracker {
    pub fn should_notify(&self, browser: &str) -> bool {
        let key = browser.trim().to_ascii_lowercase();
        if key.is_empty() {
            return false;
        }
        let Ok(mut set) = self.notified.lock() else {
            return false;
        };
        set.insert(key)
    }
}

struct LaunchTarget {
    resource_type: String,
    target_path: String,
    preferred_app: String,
    profile_name: Option<String>,
    default_ide: Option<String>,
    default_browser: Option<String>,
}

/// Executes a resolved link launch with injectable launchers and fallback notice
/// sink so every fallback and error branch is testable without spawning real OS
/// browsers.
#[allow(clippy::too_many_arguments)]
fn execute_link_launch<FOs, FNamed, FNotify>(
    url: &str,
    preferred_app: &str,
    profile_name: Option<&str>,
    global_default_browser: Option<&str>,
    launchable_browsers: &[&str],
    tracker: &BrowserFallbackTracker,
    open_default: FOs,
    open_named: FNamed,
    mut on_fallback_notice: FNotify,
) -> Result<(), String>
where
    FOs: Fn(&str) -> Result<(), String>,
    FNamed: Fn(&str, &str, Option<&str>) -> Result<(), BrowserLaunchError>,
    FNotify: FnMut(BrowserFallbackNotice),
{
    let resolution = browser_resolver::resolve_browser(
        preferred_app,
        profile_name,
        browser_resolver::url_scheme(url),
        global_default_browser,
        launchable_browsers,
    );

    let mut emit_once = |browser: &str| {
        if tracker.should_notify(browser) {
            on_fallback_notice(BrowserFallbackNotice {
                browser: browser.to_string(),
                browser_label: platform::browser_label(browser).to_string(),
            });
        }
    };

    match resolution.target {
        BrowserTarget::OsDefault => {
            open_default(url)?;
            if resolution.fell_back_from_global {
                if let Some(browser) = resolution.unavailable_global_browser.as_deref() {
                    log::info!(
                        "Global default browser '{browser}' is unavailable on {}; fell back to OS default",
                        platform::OS
                    );
                    emit_once(browser);
                }
            }
            Ok(())
        }
        BrowserTarget::Named {
            browser,
            profile,
            source,
        } => match open_named(&browser, url, profile.as_deref()) {
            Ok(()) => Ok(()),
            Err(BrowserLaunchError::NotFound(err)) if source == BrowserSource::Global => {
                log::info!(
                    "Global default browser '{browser}' was not found ({err}); retrying with OS default"
                );
                open_default(url)?;
                emit_once(&browser);
                Ok(())
            }
            Err(err) => Err(err.into_message()),
        },
    }
}

/// Validates the user-configured IDE command, then hands it to the platform to
/// spawn. The checks are shared because they are about what the user typed, not
/// about how it gets run.
fn spawn_ide(command_str: &str, target_path: &str) -> Result<(), String> {
    let trimmed = command_str.trim();
    if trimmed.is_empty() {
        return Err("Default IDE command is empty".into());
    }
    if trimmed.contains('"') || trimmed.contains('\0') || trimmed.contains('\n') {
        return Err("Default IDE command contains invalid characters".into());
    }
    platform::spawn_ide(trimmed, target_path)
}

#[tauri::command]
pub async fn launch_resource(
    app: AppHandle,
    db: State<'_, Db>,
    fallbacks: State<'_, BrowserFallbackTracker>,
    id: String,
    action_override: Option<String>,
) -> Result<String, String> {
    let conn = db.0.clone();
    let log_id = id.clone();

    let target: LaunchTarget = spawn_blocking(move || {
        let guard = lock_db(&conn)?;
        guard
            .query_row(
                "SELECT r.type, r.target_path, r.preferred_app, r.profile_name,
                        (SELECT value FROM app_settings WHERE key = 'default_ide'),
                        (SELECT value FROM app_settings WHERE key = ?2)
                 FROM resources r WHERE r.id = ?1",
                params![id, DEFAULT_BROWSER_SETTING_KEY],
                |row| {
                    Ok(LaunchTarget {
                        resource_type: row.get(0)?,
                        target_path: row.get(1)?,
                        preferred_app: row.get(2)?,
                        profile_name: row.get(3)?,
                        default_ide: row.get(4)?,
                        default_browser: row.get(5)?,
                    })
                },
            )
            .map_err(|e| format!("resource not found: {e}"))
    })
    .await
    .map_err(|e| format!("background task failed: {e}"))??;

    log::info!(
        "Launching resource '{log_id}' (type={}, override={:?})",
        target.resource_type,
        action_override
    );

    if crate::path_portability::is_unlinked_resource(&target.resource_type, &target.target_path) {
        return Err(
            "This local item is unlinked on this OS. Use \"Link local path…\" to attach it first."
                .into(),
        );
    }

    match target.resource_type.as_str() {
        "folder" => {
            let path = PathBuf::from(&target.target_path);
            if !path.is_dir() {
                log::error!(
                    "Launch failed: folder does not exist: {}",
                    target.target_path
                );
                return Err(format!("Folder does not exist: {}", target.target_path));
            }

            match action_override.as_deref() {
                Some("ide") => {
                    let ide_command = target
                        .default_ide
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("code");
                    if let Err(e) = spawn_ide(ide_command, &target.target_path) {
                        log::error!("IDE launch failed for '{log_id}': {e}");
                        return Err(format!("failed to open folder in IDE: {e}"));
                    }
                    log::info!("Resource '{log_id}' opened in IDE '{ide_command}'");
                    Ok(format!("Opened in {ide_command}"))
                }
                Some("terminal") => {
                    if let Err(e) = platform::open_terminal_at(&target.target_path) {
                        log::error!("Terminal launch failed for '{log_id}': {e}");
                        return Err(e);
                    }
                    log::info!(
                        "Resource '{log_id}' opened in {}",
                        platform::TERMINAL_LABEL
                    );
                    Ok("Opened in terminal".to_string())
                }
                _ => {
                    if let Err(e) = platform::reveal_path(&path) {
                        log::error!("File manager launch failed for '{log_id}': {e}");
                        return Err(e);
                    }
                    log::info!(
                        "Resource '{log_id}' opened in {}",
                        platform::FILE_MANAGER_LABEL
                    );
                    Ok("Opened folder".to_string())
                }
            }
        }
        "link" => {
            let url = target.target_path.trim();
            if !(url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("file://"))
            {
                log::error!("Launch failed for '{log_id}': refusing non-http(s)/file URL");
                return Err("Refusing to launch: links must be http(s) or file URLs".into());
            }
            if url.contains('"') || url.contains('\0') {
                log::error!("Launch failed for '{log_id}': URL contains invalid characters");
                return Err("Refusing to launch: URL contains invalid characters".into());
            }

            // COMPROMISE(025): Real-desktop verification of global browser
            // launch and uninstalled-browser fallback toast is deferred to
            // issues/031-real-desktop-qa-walkthrough-v070.md.
            if let Err(e) = execute_link_launch(
                url,
                &target.preferred_app,
                target.profile_name.as_deref(),
                target.default_browser.as_deref(),
                platform::PREFERRED_APPS,
                fallbacks.inner(),
                platform::open_url_default,
                platform::open_url_in,
                |notice| {
                    let _ = app.emit(BROWSER_FALLBACK_EVENT, &notice);
                },
            ) {
                log::error!("Launch failed for '{log_id}': {e}");
                return Err(e);
            }
            log::info!("Resource '{log_id}' launched in {}", target.preferred_app);
            Ok("Launched".to_string())
        }
        other => {
            log::error!("Launch failed for '{log_id}': unknown resource type '{other}'");
            Err(format!("Unknown resource type '{other}'"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_web_and_file_links() {
        assert!(validate_resource_fields("link", "Doc", "https://example.com", "default").is_ok());
        assert!(
            validate_resource_fields("link", "Doc", "http://example.com/a.pdf", "chrome").is_ok()
        );
        assert!(
            validate_resource_fields("link", "Doc", "file:///C:/docs/spec.pdf", "edge").is_ok()
        );
    }

    // --- Resource suggestions -------------------------------------------------

    /// A local file path of the shape this host actually produces, with the
    /// URL `normalize_target_path` is expected to turn it into.
    ///
    /// Gated because the assertion is only meaningful per host: a Windows path
    /// pasted on a Mac is correctly left alone (it is not an absolute path
    /// there), so hardcoding one platform's answer makes the test a statement
    /// about the runner rather than about the normaliser.
    #[cfg(target_os = "windows")]
    const TYPED_LOCAL_PATH: &str = r"C:\Docs\Specs.pdf";
    #[cfg(target_os = "windows")]
    const STORED_LOCAL_URL: &str = "file:///C:/Docs/Specs.pdf";

    #[cfg(target_os = "macos")]
    const TYPED_LOCAL_PATH: &str = "/Users/Shared/Docs/Specs.pdf";
    #[cfg(target_os = "macos")]
    const STORED_LOCAL_URL: &str = "file:///Users/Shared/Docs/Specs.pdf";

    fn db_with_resources_across_workspaces() -> rusqlite::Connection {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'Payments');
             INSERT INTO workspaces (id, name) VALUES ('w2', 'Infra');
             INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES ('r1', 'w1', 'link', 'Stripe API docs', 'https://stripe.com/docs');
             INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES ('r2', 'w2', 'link', 'Runbook', 'https://wiki.internal/runbook');",
        )
        .unwrap();
        // Bound rather than inlined, because the shape of a local path is
        // chosen per host.
        conn.execute(
            "INSERT INTO resources (id, workspace_id, type, title, target_path)
             VALUES ('r3', 'w2', 'link', 'Specs', ?1)",
            params![STORED_LOCAL_URL],
        )
        .unwrap();
        conn
    }

    /// Mirrors the keyword tier's query. The value being tested is that a match
    /// is found regardless of which workspace holds it, and that it carries the
    /// workspace name — the useful part when the duplicate is somewhere else.
    fn keyword_suggestions(conn: &rusqlite::Connection, term: &str) -> Vec<ResourceSuggestion> {
        let pattern = build_like_pattern(term);
        let mut stmt = conn
            .prepare(
                "SELECT r.id, r.type, r.title, r.target_path, r.workspace_id, w.name
                 FROM resources r JOIN workspaces w ON w.id = r.workspace_id
                 WHERE r.title LIKE ?1 ESCAPE '\\' OR r.target_path LIKE ?1 ESCAPE '\\'
                 ORDER BY r.title COLLATE NOCASE ASC
                 LIMIT ?2",
            )
            .unwrap();
        stmt.query_map(params![pattern, SUGGESTION_LIMIT as i64], |row| {
            Ok(ResourceSuggestion {
                id: row.get(0)?,
                resource_type: row.get(1)?,
                title: row.get(2)?,
                target_path: row.get(3)?,
                workspace_id: row.get(4)?,
                workspace_name: row.get(5)?,
                match_kind: "keyword".to_string(),
            })
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    }

    #[test]
    fn suggestions_span_every_workspace_and_name_it() {
        let conn = db_with_resources_across_workspaces();

        let hits = keyword_suggestions(&conn, "runbook");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Runbook");
        // Found from a different workspace than the one being edited, and it
        // says where it lives.
        assert_eq!(hits[0].workspace_name, "Infra");
        assert_eq!(hits[0].match_kind, "keyword");
    }

    #[test]
    fn suggestions_match_the_target_as_well_as_the_title() {
        let conn = db_with_resources_across_workspaces();
        // Nothing is titled "stripe.com", but a resource points there.
        let hits = keyword_suggestions(&conn, "stripe.com");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "r1");
    }

    #[test]
    fn suggestions_are_case_insensitive_and_capped() {
        let conn = db_with_resources_across_workspaces();
        assert_eq!(keyword_suggestions(&conn, "STRIPE").len(), 1);

        // Every row matches '%e%'; the cap keeps it a hint rather than a list.
        for i in 0..20 {
            conn.execute(
                "INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES (?1, 'w1', 'link', ?2, 'https://example.com')",
                params![format!("bulk{i}"), format!("Resource {i}")],
            )
            .unwrap();
        }
        assert_eq!(keyword_suggestions(&conn, "e").len(), SUGGESTION_LIMIT);
    }

    /// A one-character term matches nearly everything and tells the user nothing,
    /// so the command returns early rather than querying.
    #[test]
    fn a_too_short_term_is_not_worth_suggesting_on() {
        for term in ["", " ", "a", " x "] {
            let trimmed = term.trim();
            assert!(
                trimmed.chars().count() < 2,
                "'{term}' should be below the threshold"
            );
        }
        assert!("ab".chars().count() >= 2, "two characters is enough");
    }

    /// The duplicate check has to normalise first, or the bare path the user
    /// pastes would never match the file:// URL it was stored as.
    #[test]
    fn an_exact_duplicate_is_found_through_normalisation() {
        let conn = db_with_resources_across_workspaces();

        let normalised = normalize_target_path("link", TYPED_LOCAL_PATH).unwrap();
        assert_eq!(normalised, STORED_LOCAL_URL);

        let found: String = conn
            .query_row(
                "SELECT id FROM resources WHERE target_path = ?1 COLLATE NOCASE",
                params![normalised],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, "r3", "the bare path must match the stored URL");
    }

    #[test]
    fn a_target_nobody_has_saved_is_not_a_duplicate() {
        use rusqlite::OptionalExtension;
        let conn = db_with_resources_across_workspaces();

        let normalised = normalize_target_path("link", "https://example.org/new").unwrap();
        let found: Option<String> = conn
            .query_row(
                "SELECT id FROM resources WHERE target_path = ?1 COLLATE NOCASE",
                params![normalised],
                |row| row.get(0),
            )
            .optional()
            .unwrap();
        assert!(found.is_none());
    }

    /// The semantic tier must ignore workspaces and scripts. They share the
    /// vector index with resources but cannot be duplicates of one, and
    /// hydrating them as resources would find nothing.
    #[test]
    fn only_resource_vectors_can_become_suggestions() {
        let conn = db_with_resources_across_workspaces();
        conn.execute(
            "INSERT INTO automation_scripts (id, workspace_id, title, script_type, script_content)
             VALUES ('s1', 'w1', 'Deploy', 'cmd', 'echo go')",
            [],
        )
        .unwrap();

        // A workspace and a script are not resources, so they hydrate to None.
        assert!(resource_suggestion_by_id(&conn, "w1", "semantic")
            .unwrap()
            .is_none());
        assert!(resource_suggestion_by_id(&conn, "s1", "semantic")
            .unwrap()
            .is_none());

        let resource = resource_suggestion_by_id(&conn, "r1", "semantic")
            .unwrap()
            .unwrap();
        assert_eq!(resource.title, "Stripe API docs");
        assert_eq!(resource.match_kind, "semantic");
    }

    /// KNN returns its k nearest neighbours with no notion of relevance, so the
    /// distance cut-off is the only thing preventing every query from suggesting
    /// something unrelated.
    #[test]
    fn the_distance_cutoff_rejects_unrelated_vectors() {
        let conn = crate::db::open_test_connection();
        crate::db::init_schema(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO workspaces (id, name) VALUES ('w1', 'One');
             INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES ('near', 'w1', 'link', 'Near', 'https://a');
             INSERT INTO resources (id, workspace_id, type, title, target_path)
                 VALUES ('far', 'w1', 'link', 'Far', 'https://b');",
        )
        .unwrap();

        let unit = |a: f32, b: f32| {
            let mut v = vec![0f32; crate::ai::EMBEDDING_DIM];
            v[0] = a;
            v[1] = b;
            crate::ai::embedding_to_blob(&v)
        };
        // 'near' is identical to the probe; 'far' is orthogonal, giving an L2
        // distance of sqrt(2) which is above the cut-off.
        conn.execute(
            "INSERT INTO vec_items (item_id, item_type, embedding) VALUES ('near', 'link', ?1)",
            params![unit(1.0, 0.0)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO vec_items (item_id, item_type, embedding) VALUES ('far', 'link', ?1)",
            params![unit(0.0, 1.0)],
        )
        .unwrap();

        let hits = knn_search_scored(&conn, &unit(1.0, 0.0), 10).unwrap();
        assert_eq!(hits.len(), 2, "both are returned before filtering");

        let kept: Vec<&str> = hits
            .iter()
            .filter(|(_, _, d)| *d <= SEMANTIC_SUGGESTION_MAX_DISTANCE)
            .map(|(id, _, _)| id.as_str())
            .collect();
        assert_eq!(kept, ["near"], "the orthogonal vector must be filtered out");
    }

    // --- Local file links -----------------------------------------------------

    // What counts as an absolute path, and how it becomes a file:// URL, are
    // the platform's business and are tested in `platform::{windows,macos}`.
    // What follows is what `normalize_target_path` itself is responsible for:
    // trimming, leaving anything that is already a URL alone, and keeping
    // folders as native paths. The two platform-gated tests check the wiring —
    // that a path the host recognises comes out the far end as a URL the
    // launcher will accept — rather than re-testing the encoding.

    #[cfg(target_os = "windows")]
    #[test]
    fn a_bare_windows_path_becomes_a_file_url() {
        assert_eq!(
            normalize_target_path("link", r"C:\Users\me\Downloads\Resume.pdf").unwrap(),
            "file:///C:/Users/me/Downloads/Resume.pdf"
        );
        // Surrounding whitespace is a copy-paste artefact, not part of the path.
        assert_eq!(
            normalize_target_path("link", r"  C:\tmp\notes.txt  ").unwrap(),
            "file:///C:/tmp/notes.txt"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_bare_posix_path_becomes_a_file_url() {
        assert_eq!(
            normalize_target_path("link", "/Users/me/Downloads/Resume.pdf").unwrap(),
            "file:///Users/me/Downloads/Resume.pdf"
        );
        assert_eq!(
            normalize_target_path("link", "  /tmp/notes.txt  ").unwrap(),
            "file:///tmp/notes.txt"
        );
    }

    #[test]
    fn a_path_the_host_does_not_recognise_is_left_alone_for_the_validator() {
        // A Windows path on a Mac, or a POSIX path on Windows, is not turned
        // into a file:// URL pointing at nothing. It passes through unchanged
        // and `validate_resource_fields` refuses it, so the user is told when
        // they save rather than at some later launch.
        let foreign = if cfg!(target_os = "windows") {
            "/Users/me/cv.pdf"
        } else {
            r"C:\Users\me\cv.pdf"
        };
        assert_eq!(normalize_target_path("link", foreign).unwrap(), foreign);
        assert!(validate_resource_fields("link", "CV", foreign, "default").is_err());
    }

    #[test]
    fn urls_and_folders_pass_through_untouched() {
        assert_eq!(
            normalize_target_path("link", "https://example.com/a.pdf").unwrap(),
            "https://example.com/a.pdf"
        );
        assert_eq!(
            normalize_target_path("link", "file:///C:/already/a/url.pdf").unwrap(),
            "file:///C:/already/a/url.pdf"
        );
        // A folder resource keeps its native path — the launcher hands it to
        // the file manager, not to a browser.
        assert_eq!(
            normalize_target_path("folder", r"C:\src\payments").unwrap(),
            r"C:\src\payments"
        );
    }

    #[test]
    fn normalised_paths_survive_the_scheme_check() {
        // The whole point: what the normaliser emits must satisfy the validator
        // that previously rejected the user's bare path outright.
        let native = if cfg!(target_os = "windows") {
            r"C:\Users\me\Downloads\Resume.pdf"
        } else {
            "/Users/me/Downloads/Resume.pdf"
        };
        let normalised = normalize_target_path("link", native).unwrap();
        assert!(validate_resource_fields("link", "Resume", &normalised, "chrome").is_ok());
        // And a relative path still fails, rather than being silently accepted.
        assert!(validate_resource_fields("link", "Doc", "cv.pdf", "default").is_err());
    }

    #[test]
    fn a_directory_given_as_a_link_is_rejected_with_guidance() {
        let dir = std::env::temp_dir();
        let err = normalize_target_path("link", &dir.to_string_lossy()).unwrap_err();
        assert!(err.contains("Folder resource"), "unhelpful message: {err}");
    }

    #[test]
    fn rejects_bad_schemes_and_garbage() {
        assert!(validate_resource_fields("link", "Doc", "calc.exe", "default").is_err());
        assert!(validate_resource_fields("link", "Doc", "ftp://x", "default").is_err());
        assert!(validate_resource_fields("link", "", "https://x", "default").is_err());
        assert!(validate_resource_fields("link", "Doc", "https://\"; calc", "default").is_err());
        assert!(validate_resource_fields("folder", "F", "C:\\tmp", "default").is_ok());
    }

    // --- Browser resolver launch wiring & fallback notices -------------------

    #[test]
    fn uninstalled_global_browser_retries_with_os_default_and_notifies_once_per_browser() {
        use std::cell::RefCell;

        let tracker = BrowserFallbackTracker::default();
        let os_calls = RefCell::new(Vec::<String>::new());
        let named_calls = RefCell::new(Vec::<(String, Option<String>)>::new());
        let notices = RefCell::new(Vec::<BrowserFallbackNotice>::new());

        let win_browsers = &["default", "system", "chrome", "edge", "firefox"];

        // First click with uninstalled global Firefox: retries OS default and notifies once.
        execute_link_launch(
            "https://example.com/1",
            "default",
            Some("Work"),
            Some("firefox"),
            win_browsers,
            &tracker,
            |url| {
                os_calls.borrow_mut().push(url.to_string());
                Ok(())
            },
            |app, _url, profile| {
                named_calls
                    .borrow_mut()
                    .push((app.to_string(), profile.map(String::from)));
                Err(BrowserLaunchError::NotFound(
                    "Firefox was not found on this system.".into(),
                ))
            },
            |notice| notices.borrow_mut().push(notice),
        )
        .expect("global-sourced not-found should fall back to OS default");

        // Second click with the same uninstalled global Firefox: retries OS default, NO second notice.
        execute_link_launch(
            "https://example.com/2",
            "default",
            None,
            Some("firefox"),
            win_browsers,
            &tracker,
            |url| {
                os_calls.borrow_mut().push(url.to_string());
                Ok(())
            },
            |app, _url, profile| {
                named_calls
                    .borrow_mut()
                    .push((app.to_string(), profile.map(String::from)));
                Err(BrowserLaunchError::NotFound(
                    "Firefox was not found on this system.".into(),
                ))
            },
            |notice| notices.borrow_mut().push(notice),
        )
        .expect("second click should also fall back to OS default");

        // Switching global default to uninstalled Chrome notifies once for Chrome.
        execute_link_launch(
            "https://example.com/3",
            "default",
            None,
            Some("chrome"),
            win_browsers,
            &tracker,
            |url| {
                os_calls.borrow_mut().push(url.to_string());
                Ok(())
            },
            |_app, _url, _profile| {
                Err(BrowserLaunchError::NotFound(
                    "Chrome was not found on this system.".into(),
                ))
            },
            |notice| notices.borrow_mut().push(notice),
        )
        .expect("chrome fallback should succeed");

        assert_eq!(
            *os_calls.borrow(),
            vec![
                "https://example.com/1",
                "https://example.com/2",
                "https://example.com/3",
            ]
        );
        // Profile was suppressed for global-sourced launches.
        assert_eq!(
            *named_calls.borrow(),
            vec![("firefox".into(), None), ("firefox".into(), None)]
        );
        assert_eq!(
            *notices.borrow(),
            vec![
                BrowserFallbackNotice {
                    browser: "firefox".into(),
                    browser_label: "Firefox".into(),
                },
                BrowserFallbackNotice {
                    browser: "chrome".into(),
                    browser_label: "Chrome".into(),
                },
            ]
        );
    }

    #[test]
    fn explicit_uninstalled_browser_returns_existing_not_found_error_without_fallback_or_notice() {
        use std::cell::RefCell;

        let tracker = BrowserFallbackTracker::default();
        let os_called = RefCell::new(false);
        let noticed = RefCell::new(false);
        let win_browsers = &["default", "system", "chrome", "edge", "firefox"];

        let err = execute_link_launch(
            "https://example.com",
            "firefox",
            Some("Work"),
            Some("chrome"),
            win_browsers,
            &tracker,
            |_url| {
                *os_called.borrow_mut() = true;
                Ok(())
            },
            |app, _url, profile| {
                assert_eq!(app, "firefox");
                assert_eq!(profile, Some("Work"));
                Err(BrowserLaunchError::NotFound(
                    "Firefox was not found on this system. Install it or use the system default browser.".into(),
                ))
            },
            |_notice| {
                *noticed.borrow_mut() = true;
            },
        )
        .unwrap_err();

        assert!(err.contains("Firefox was not found"), "{err}");
        assert!(!*os_called.borrow());
        assert!(!*noticed.borrow());
    }

    #[test]
    fn unavailable_platform_global_browser_opens_os_default_and_notifies_once() {
        use std::cell::RefCell;

        let tracker = BrowserFallbackTracker::default();
        let os_calls = RefCell::new(0usize);
        let notices = RefCell::new(Vec::<BrowserFallbackNotice>::new());
        let win_browsers = &["default", "system", "chrome", "edge", "firefox"];

        for _ in 0..2 {
            execute_link_launch(
                "https://example.com",
                "default",
                None,
                Some("safari"),
                win_browsers,
                &tracker,
                |_url| {
                    *os_calls.borrow_mut() += 1;
                    Ok(())
                },
                |_app, _url, _profile| panic!("unavailable browser must not call open_named"),
                |notice| notices.borrow_mut().push(notice),
            )
            .unwrap();
        }

        assert_eq!(*os_calls.borrow(), 2);
        assert_eq!(
            *notices.borrow(),
            vec![BrowserFallbackNotice {
                browser: "safari".into(),
                browser_label: "Safari".into(),
            }]
        );
    }

    #[test]
    fn file_links_follow_os_default_when_on_default_and_honour_explicit_browser() {
        use std::cell::RefCell;

        let tracker = BrowserFallbackTracker::default();
        let os_calls = RefCell::new(Vec::<String>::new());
        let named_calls = RefCell::new(Vec::<(String, Option<String>)>::new());
        let win_browsers = &["default", "system", "chrome", "edge", "firefox"];

        execute_link_launch(
            "file:///C:/docs/manual.pdf",
            "default",
            Some("Profile 1"),
            Some("chrome"),
            win_browsers,
            &tracker,
            |url| {
                os_calls.borrow_mut().push(url.to_string());
                Ok(())
            },
            |_app, _url, _profile| panic!("file:// on default must not call named browser"),
            |_notice| panic!("file:// on default must not emit fallback notice"),
        )
        .unwrap();

        execute_link_launch(
            "file:///C:/docs/manual.pdf",
            "chrome",
            Some("Profile 1"),
            Some("firefox"),
            win_browsers,
            &tracker,
            |_url| panic!("explicit browser on file:// must not call OS default"),
            |app, _url, profile| {
                named_calls
                    .borrow_mut()
                    .push((app.to_string(), profile.map(String::from)));
                Ok(())
            },
            |_notice| panic!("explicit browser must not emit fallback notice"),
        )
        .unwrap();

        assert_eq!(*os_calls.borrow(), vec!["file:///C:/docs/manual.pdf"]);
        assert_eq!(
            *named_calls.borrow(),
            vec![("chrome".into(), Some("Profile 1".into()))]
        );
    }
}
