//! Workspace pack (`.orionpack`) codec.
//!
//! Builds privacy-safe camelCase JSON packs for sharing selected workspaces
//! without exposing env var values, timer logs, global scripts, browser
//! profiles, or (by default) local absolute paths.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::params_from_iter;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::crypto;
use crate::models::Resource;
use crate::path_portability::{transform_resource_for_export, LocalPathExportMode};
use crate::platform;

/// Top-level marker identifying a workspace share pack.
pub const PACK_MARKER: &str = "workspace-pack";
/// Current `.orionpack` schema version.
pub const PACK_VERSION: i32 = 1;
/// Same payload ceiling as full backups (32 MB).
pub const MAX_PACK_BYTES: usize = 33_554_432;
/// Same envelope ceiling as full backups (48 MB).
pub const MAX_PACK_ENVELOPE_BYTES: usize = 50_331_648;

fn default_true() -> bool {
    true
}

/// Options controlling what goes into an exported `.orionpack` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackExportOptions {
    #[serde(default = "default_true")]
    pub include_scripts: bool,
    #[serde(default = "default_true")]
    pub include_env_keys: bool,
    #[serde(default)]
    pub include_tasks: bool,
    #[serde(default)]
    pub local_path_mode: LocalPathExportMode,
}

impl Default for PackExportOptions {
    fn default() -> Self {
        Self {
            include_scripts: true,
            include_env_keys: true,
            include_tasks: false,
            local_path_mode: LocalPathExportMode::PortableStubs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackWorkspace {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackResource {
    pub workspace_id: String,
    #[serde(rename = "type")]
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    pub preferred_app: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackScript {
    pub workspace_id: String,
    pub title: String,
    pub script_type: String,
    pub script_content: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackTask {
    pub workspace_id: String,
    pub title: String,
    pub is_completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEnvVarKey {
    pub workspace_id: String,
    pub env_key: String,
}

/// Serialized `.orionpack` payload. Deliberately omits any top-level `version`
/// field so v0.6 full-backup Restore fails to parse it instead of wiping data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePack {
    pub orion_export: String,
    pub pack_version: i32,
    pub exported_at: String,
    pub app_version: String,
    pub source_os: String,
    pub workspaces: Vec<PackWorkspace>,
    pub resources: Vec<PackResource>,
    pub automation_scripts: Vec<PackScript>,
    pub tasks: Vec<PackTask>,
    pub env_var_keys: Vec<PackEnvVarKey>,
}

fn slugify_workspace_name(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-');
    let capped = if trimmed.len() > 64 {
        trimmed[..64].trim_end_matches('-')
    } else {
        trimmed
    };
    capped.to_string()
}

/// Suggests a `.orionpack` filename based on selection cardinality and name.
pub fn suggested_pack_filename(
    workspace_count: usize,
    single_workspace_name: Option<&str>,
) -> String {
    if workspace_count == 1 {
        let slug = single_workspace_name
            .map(slugify_workspace_name)
            .unwrap_or_default();
        if slug.is_empty() {
            "orion-workspace.orionpack".to_string()
        } else {
            format!("{slug}.orionpack")
        }
    } else {
        "orion-workspaces.orionpack".to_string()
    }
}

fn sql_placeholders(count: usize) -> String {
    (1..=count)
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Normalizes and deduplicates requested workspace IDs while preserving order.
pub fn normalize_workspace_ids(workspace_ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in workspace_ids {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// Builds a [`WorkspacePack`] from `conn` for the selected workspace IDs.
pub fn build_pack_payload(
    conn: &rusqlite::Connection,
    workspace_ids: &[String],
    options: &PackExportOptions,
) -> Result<WorkspacePack, String> {
    let requested = normalize_workspace_ids(workspace_ids);
    if requested.is_empty() {
        return Err("Select at least one workspace to export".into());
    }

    let exported_at: String = conn
        .query_row("SELECT datetime('now')", [], |row| row.get(0))
        .map_err(|e| format!("failed to read timestamp: {e}"))?;

    let req_ph = sql_placeholders(requested.len());
    let workspaces: Vec<PackWorkspace> = {
        let sql = format!(
            "SELECT id, name, color, icon, sort_order
             FROM workspaces
             WHERE id IN ({req_ph})
             ORDER BY sort_order ASC, name COLLATE NOCASE ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare workspace pack query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(requested.iter()), |row| {
                Ok(PackWorkspace {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    color: row.get(2)?,
                    icon: row.get(3)?,
                    sort_order: row.get(4)?,
                })
            })
            .map_err(|e| format!("failed to query workspaces for pack: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read workspace row: {e}"))?
    };

    if workspaces.is_empty() {
        return Err("No matching workspaces found to export".into());
    }

    let matched_ids: Vec<String> = workspaces.iter().map(|w| w.id.clone()).collect();
    let ph = sql_placeholders(matched_ids.len());

    let resources: Vec<PackResource> = {
        let sql = format!(
            "SELECT id, workspace_id, type, title, target_path,
                    preferred_app, profile_name, sort_order, created_at
             FROM resources
             WHERE workspace_id IN ({ph})
             ORDER BY sort_order ASC, created_at ASC, rowid ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare resources pack query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(matched_ids.iter()), |row| {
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
            })
            .map_err(|e| format!("failed to query resources for pack: {e}"))?;
        let raw_resources = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read resource row: {e}"))?;

        raw_resources
            .into_iter()
            .filter_map(|res| {
                transform_resource_for_export(&res, options.local_path_mode).map(|t| PackResource {
                    workspace_id: t.workspace_id,
                    resource_type: t.resource_type,
                    title: t.title,
                    target_path: t.target_path,
                    // Always reset browser preference and drop profile name for privacy.
                    preferred_app: "default".to_string(),
                    sort_order: t.sort_order,
                })
            })
            .collect()
    };

    let automation_scripts: Vec<PackScript> = if options.include_scripts {
        let sql = format!(
            "SELECT workspace_id, title, script_type, script_content, sort_order
             FROM automation_scripts
             WHERE workspace_id IN ({ph})
             ORDER BY sort_order ASC, created_at ASC, rowid ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare scripts pack query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(matched_ids.iter()), |row| {
                Ok(PackScript {
                    workspace_id: row.get(0)?,
                    title: row.get(1)?,
                    script_type: row.get(2)?,
                    script_content: row.get(3)?,
                    sort_order: row.get(4)?,
                })
            })
            .map_err(|e| format!("failed to query scripts for pack: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read script row: {e}"))?
    } else {
        Vec::new()
    };

    let tasks: Vec<PackTask> = if options.include_tasks {
        let sql = format!(
            "SELECT workspace_id, title
             FROM tasks
             WHERE workspace_id IN ({ph})
             ORDER BY created_at ASC, rowid ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare tasks pack query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(matched_ids.iter()), |row| {
                Ok(PackTask {
                    workspace_id: row.get(0)?,
                    title: row.get(1)?,
                    // Tasks always arrive unchecked so personal progress stays private.
                    is_completed: false,
                })
            })
            .map_err(|e| format!("failed to query tasks for pack: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read task row: {e}"))?
    } else {
        Vec::new()
    };

    let env_var_keys: Vec<PackEnvVarKey> = if options.include_env_keys {
        let sql = format!(
            "SELECT workspace_id, env_key
             FROM workspace_env_vars
             WHERE workspace_id IN ({ph})
             ORDER BY workspace_id ASC, env_key COLLATE NOCASE ASC"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| format!("failed to prepare env keys pack query: {e}"))?;
        let rows = stmt
            .query_map(params_from_iter(matched_ids.iter()), |row| {
                Ok(PackEnvVarKey {
                    workspace_id: row.get(0)?,
                    env_key: row.get(1)?,
                })
            })
            .map_err(|e| format!("failed to query env keys for pack: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read env key row: {e}"))?
    } else {
        Vec::new()
    };

    Ok(WorkspacePack {
        orion_export: PACK_MARKER.to_string(),
        pack_version: PACK_VERSION,
        exported_at,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        source_os: platform::OS.to_string(),
        workspaces,
        resources,
        automation_scripts,
        tasks,
        env_var_keys,
    })
}

/// Builds and serializes a `.orionpack` JSON payload from `conn`, optionally
/// encrypting it with the existing AES-256-GCM/Argon2id envelope when
/// `password` is supplied.
pub fn build_pack_json(
    conn: &rusqlite::Connection,
    workspace_ids: &[String],
    options: &PackExportOptions,
    password: Option<&str>,
) -> Result<String, String> {
    let pack = build_pack_payload(conn, workspace_ids, options)?;
    let json = serde_json::to_string_pretty(&pack)
        .map_err(|e| format!("failed to serialize workspace pack: {e}"))?;
    if json.len() > MAX_PACK_BYTES {
        return Err("Workspace pack exceeds maximum size (32 MB)".into());
    }
    match password {
        Some(pw) => {
            let sealed = crypto::encrypt_backup(&json, pw)?;
            if sealed.len() > MAX_PACK_ENVELOPE_BYTES {
                return Err("Encrypted workspace pack exceeds maximum size (48 MB)".into());
            }
            Ok(sealed)
        }
        None => Ok(json),
    }
}

/// Builds the full pack in memory (and encrypts it when `password` is
/// supplied) and writes it atomically to `dest`, leaving any existing file at
/// `dest` untouched if building, encryption, or writing fails.
pub fn write_pack_to_path(
    conn: &rusqlite::Connection,
    dest: &Path,
    workspace_ids: &[String],
    options: &PackExportOptions,
    password: Option<&str>,
) -> Result<String, String> {
    let json = build_pack_json(conn, workspace_ids, options, password)?;

    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let tmp_name = format!(".orionpack-tmp-{}", Uuid::new_v4());
    let tmp_path = parent.join(tmp_name);

    if let Err(e) = std::fs::write(&tmp_path, json.as_bytes()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to write workspace pack: {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp_path, dest) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("failed to save workspace pack: {e}"));
    }

    Ok(dest.to_string_lossy().into_owned())
}
