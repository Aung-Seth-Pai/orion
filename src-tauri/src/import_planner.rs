//! Pure additive import planner and thin atomic SQLite apply for `.orionpack`
//! workspace packs.
//!
//! Planning runs purely over an in-memory [`RecipientSnapshot`] so conflict
//! detection, row validation, ID minting, and sort-order computation are
//! testable without touching SQLite. Applying executes the plan inside a single
//! SQLite transaction with all-or-nothing rollback on failure.

use std::collections::{HashMap, HashSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::commands::normalize_target_path;
use crate::models::BackupPayload;
use crate::modules::EnabledModules;
use crate::pack_codec::WorkspacePack;
use crate::path_portability;
use crate::platform;

const MAX_WORKSPACE_NAME: usize = 100;
const MAX_RESOURCE_TITLE: usize = 120;
const MAX_RESOURCE_TARGET: usize = 2048;
const MAX_SCRIPT_TITLE: usize = 120;
const MAX_SCRIPT_TYPE: usize = 64;
const MAX_SCRIPT_BYTES: usize = 131_072;
const MAX_TASK_TITLE: usize = 120;
const MAX_ENV_KEY: usize = 128;
const MAX_ENV_VALUE: usize = 4096;
const MAX_LISTED_UNRUNNABLE: usize = 5;

/// Distinguishes which file format was classified for additive import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackFileKind {
    WorkspacePack,
    FullBackup,
}

/// How to handle a workspace whose trimmed, case-insensitive name already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictAction {
    #[default]
    Merge,
    Copy,
    Skip,
}

/// User selection for a single workspace in the pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceImportChoice {
    pub pack_workspace_id: String,
    pub include: bool,
    #[serde(default)]
    pub conflict_action: ConflictAction,
}

/// Script metadata shown in the Import Preview review list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPreviewScript {
    pub workspace_id: String,
    pub workspace_name: String,
    pub title: String,
    pub script_type: String,
    pub runnable: bool,
    pub script_label: String,
}

/// Per-workspace summary shown in the Import Preview dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPreviewWorkspace {
    pub pack_workspace_id: String,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub resource_count: usize,
    pub script_count: usize,
    pub task_count: usize,
    pub env_var_count: usize,
    pub conflict: bool,
    pub existing_workspace_id: Option<String>,
    pub existing_workspace_name: Option<String>,
}

/// Read-only preview returned by `preview_workspace_pack`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPreview {
    pub status: String,
    pub file_kind: Option<PackFileKind>,
    pub source_os: Option<String>,
    pub exported_at: Option<String>,
    pub workspaces: Vec<PackPreviewWorkspace>,
    pub scripts: Vec<PackPreviewScript>,
}

impl PackPreview {
    pub fn needs_password() -> Self {
        Self {
            status: "needsPassword".to_string(),
            file_kind: None,
            source_os: None,
            exported_at: None,
            workspaces: Vec::new(),
            scripts: Vec::new(),
        }
    }
}

/// A single invalid or conflicting item skipped during additive import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedImportItem {
    pub kind: String,
    pub title: String,
    pub reason: String,
}

/// Observable summary returned after an atomic additive pack import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackImportSummary {
    pub workspaces_added: usize,
    pub workspaces_merged: usize,
    pub workspaces_skipped: usize,
    pub resources_added: usize,
    pub resources_skipped: usize,
    pub scripts_added: usize,
    pub scripts_skipped: usize,
    pub tasks_added: usize,
    pub tasks_skipped: usize,
    pub env_vars_added: usize,
    pub env_vars_skipped: usize,
    pub env_vars_needing_values: usize,
    pub skipped_items: Vec<SkippedImportItem>,
    pub unrunnable_scripts: Vec<String>,
    pub unrunnable_count: usize,
    pub unrunnable_types: Vec<String>,
    pub first_workspace_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImportWorkspaceInput {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ImportResourceInput {
    pub workspace_id: String,
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    pub preferred_app: String,
    pub profile_name: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ImportScriptInput {
    pub workspace_id: String,
    pub title: String,
    pub script_type: String,
    pub script_content: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ImportTaskInput {
    pub workspace_id: String,
    pub title: String,
    pub is_completed: bool,
}

#[derive(Debug, Clone)]
pub struct ImportEnvVarInput {
    pub workspace_id: String,
    pub env_key: String,
    pub env_value: String,
}

#[derive(Debug, Clone)]
pub struct ImportPackInput {
    pub source_os: Option<String>,
    pub exported_at: Option<String>,
    pub workspaces: Vec<ImportWorkspaceInput>,
    pub resources: Vec<ImportResourceInput>,
    pub automation_scripts: Vec<ImportScriptInput>,
    pub tasks: Vec<ImportTaskInput>,
    pub env_vars: Vec<ImportEnvVarInput>,
}

impl ImportPackInput {
    pub fn from_workspace_pack(pack: WorkspacePack) -> Self {
        Self {
            source_os: (!pack.source_os.trim().is_empty()).then_some(pack.source_os),
            exported_at: (!pack.exported_at.trim().is_empty()).then_some(pack.exported_at),
            workspaces: pack
                .workspaces
                .into_iter()
                .map(|w| ImportWorkspaceInput {
                    id: w.id,
                    name: w.name,
                    color: w.color,
                    icon: w.icon,
                    sort_order: w.sort_order,
                })
                .collect(),
            resources: pack
                .resources
                .into_iter()
                .map(|r| ImportResourceInput {
                    workspace_id: r.workspace_id,
                    resource_type: r.resource_type,
                    title: r.title,
                    target_path: r.target_path,
                    preferred_app: r.preferred_app,
                    profile_name: None,
                    sort_order: r.sort_order,
                })
                .collect(),
            automation_scripts: pack
                .automation_scripts
                .into_iter()
                .map(|s| ImportScriptInput {
                    workspace_id: s.workspace_id,
                    title: s.title,
                    script_type: s.script_type,
                    script_content: s.script_content,
                    sort_order: s.sort_order,
                })
                .collect(),
            tasks: pack
                .tasks
                .into_iter()
                .map(|t| ImportTaskInput {
                    workspace_id: t.workspace_id,
                    title: t.title,
                    is_completed: t.is_completed,
                })
                .collect(),
            env_vars: pack
                .env_var_keys
                .into_iter()
                .map(|e| ImportEnvVarInput {
                    workspace_id: e.workspace_id,
                    env_key: e.env_key,
                    env_value: String::new(),
                })
                .collect(),
        }
    }

    /// Converts a full personal backup (v1 or v2) into the additive import
    /// input shape, retaining env var values and workspace-scoped items while
    /// omitting global scripts and timer logs.
    pub fn from_backup_payload(payload: BackupPayload) -> Self {
        Self {
            source_os: None,
            exported_at: (!payload.exported_at.trim().is_empty()).then_some(payload.exported_at),
            workspaces: payload
                .workspaces
                .into_iter()
                .map(|w| ImportWorkspaceInput {
                    id: w.id,
                    name: w.name,
                    color: w.color,
                    icon: w.icon,
                    sort_order: w.sort_order,
                })
                .collect(),
            resources: payload
                .resources
                .into_iter()
                .map(|r| ImportResourceInput {
                    workspace_id: r.workspace_id,
                    resource_type: r.resource_type,
                    title: r.title,
                    target_path: r.target_path,
                    preferred_app: r.preferred_app,
                    profile_name: r.profile_name,
                    sort_order: r.sort_order,
                })
                .collect(),
            automation_scripts: payload
                .automation_scripts
                .into_iter()
                .filter_map(|s| {
                    let workspace_id = s.workspace_id?;
                    Some(ImportScriptInput {
                        workspace_id,
                        title: s.title,
                        script_type: s.script_type,
                        script_content: s.script_content,
                        sort_order: s.sort_order,
                    })
                })
                .collect(),
            tasks: payload
                .tasks
                .into_iter()
                .map(|t| ImportTaskInput {
                    workspace_id: t.workspace_id,
                    title: t.title,
                    is_completed: t.is_completed,
                })
                .collect(),
            env_vars: payload
                .workspace_env_vars
                .into_iter()
                .map(|e| ImportEnvVarInput {
                    workspace_id: e.workspace_id,
                    env_key: e.env_key,
                    env_value: e.env_value,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExistingWorkspaceSnapshot {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ExistingResourceSnapshot {
    pub workspace_id: String,
    pub resource_type: String,
    pub target_path: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ExistingScriptSnapshot {
    pub workspace_id: String,
    pub title: String,
    pub script_type: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct ExistingTaskSnapshot {
    pub workspace_id: String,
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct ExistingEnvVarSnapshot {
    pub workspace_id: String,
    pub env_key: String,
}

#[derive(Debug, Clone, Default)]
pub struct RecipientSnapshot {
    pub existing_workspaces: Vec<ExistingWorkspaceSnapshot>,
    pub existing_resources: Vec<ExistingResourceSnapshot>,
    pub existing_scripts: Vec<ExistingScriptSnapshot>,
    pub existing_tasks: Vec<ExistingTaskSnapshot>,
    pub existing_env_vars: Vec<ExistingEnvVarSnapshot>,
    pub max_workspace_sort_order: Option<i64>,
}

/// Normalizes a workspace name for case-insensitive, trimmed conflict matching.
pub fn normalize_workspace_name(name: &str) -> String {
    name.trim().to_lowercase()
}

pub fn load_recipient_snapshot(conn: &rusqlite::Connection) -> Result<RecipientSnapshot, String> {
    let existing_workspaces = {
        let mut stmt = conn
            .prepare("SELECT id, name, sort_order FROM workspaces ORDER BY sort_order ASC, rowid ASC")
            .map_err(|e| format!("failed to prepare recipient snapshot query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExistingWorkspaceSnapshot {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    sort_order: row.get(2)?,
                })
            })
            .map_err(|e| format!("failed to query recipient workspaces: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read recipient workspace row: {e}"))?
    };

    let existing_resources = {
        let mut stmt = conn
            .prepare("SELECT workspace_id, type, target_path, sort_order FROM resources")
            .map_err(|e| format!("failed to prepare recipient resources query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExistingResourceSnapshot {
                    workspace_id: row.get(0)?,
                    resource_type: row.get(1)?,
                    target_path: row.get(2)?,
                    sort_order: row.get(3)?,
                })
            })
            .map_err(|e| format!("failed to query recipient resources: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read recipient resource row: {e}"))?
    };

    let existing_scripts = {
        let mut stmt = conn
            .prepare(
                "SELECT workspace_id, title, script_type, sort_order
                 FROM automation_scripts
                 WHERE workspace_id IS NOT NULL",
            )
            .map_err(|e| format!("failed to prepare recipient scripts query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExistingScriptSnapshot {
                    workspace_id: row.get(0)?,
                    title: row.get(1)?,
                    script_type: row.get(2)?,
                    sort_order: row.get(3)?,
                })
            })
            .map_err(|e| format!("failed to query recipient scripts: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read recipient script row: {e}"))?
    };

    let existing_tasks = {
        let mut stmt = conn
            .prepare("SELECT workspace_id, title FROM tasks")
            .map_err(|e| format!("failed to prepare recipient tasks query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExistingTaskSnapshot {
                    workspace_id: row.get(0)?,
                    title: row.get(1)?,
                })
            })
            .map_err(|e| format!("failed to query recipient tasks: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read recipient task row: {e}"))?
    };

    let existing_env_vars = {
        let mut stmt = conn
            .prepare("SELECT workspace_id, env_key FROM workspace_env_vars")
            .map_err(|e| format!("failed to prepare recipient env vars query: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ExistingEnvVarSnapshot {
                    workspace_id: row.get(0)?,
                    env_key: row.get(1)?,
                })
            })
            .map_err(|e| format!("failed to query recipient env vars: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("failed to read recipient env var row: {e}"))?
    };

    let max_workspace_sort_order = existing_workspaces.iter().map(|w| w.sort_order).max();
    Ok(RecipientSnapshot {
        existing_workspaces,
        existing_resources,
        existing_scripts,
        existing_tasks,
        existing_env_vars,
        max_workspace_sort_order,
    })
}

#[derive(Debug, Clone)]
pub struct PlannedWorkspace {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct PlannedResource {
    pub id: String,
    pub workspace_id: String,
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    pub preferred_app: String,
    pub profile_name: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct PlannedScript {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub script_type: String,
    pub script_content: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone)]
pub struct PlannedTask {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub is_completed: bool,
}

#[derive(Debug, Clone)]
pub struct PlannedEnvVar {
    pub id: String,
    pub workspace_id: String,
    pub env_key: String,
    pub env_value: String,
}

#[derive(Debug, Clone, Default)]
pub struct ImportPlan {
    pub workspaces: Vec<PlannedWorkspace>,
    pub resources: Vec<PlannedResource>,
    pub scripts: Vec<PlannedScript>,
    pub tasks: Vec<PlannedTask>,
    pub env_vars: Vec<PlannedEnvVar>,
    pub summary: PackImportSummary,
}

/// Builds the read-only preview model for the Import Preview dialog.
pub fn build_preview(
    input: &ImportPackInput,
    file_kind: PackFileKind,
    snapshot: &RecipientSnapshot,
) -> PackPreview {
    let existing_by_norm: HashMap<String, &ExistingWorkspaceSnapshot> = snapshot
        .existing_workspaces
        .iter()
        .map(|w| (normalize_workspace_name(&w.name), w))
        .collect();

    let mut resource_counts: HashMap<&str, usize> = HashMap::new();
    for r in &input.resources {
        *resource_counts.entry(r.workspace_id.as_str()).or_insert(0) += 1;
    }

    let mut script_counts: HashMap<&str, usize> = HashMap::new();
    for s in &input.automation_scripts {
        *script_counts.entry(s.workspace_id.as_str()).or_insert(0) += 1;
    }

    let mut task_counts: HashMap<&str, usize> = HashMap::new();
    for t in &input.tasks {
        *task_counts.entry(t.workspace_id.as_str()).or_insert(0) += 1;
    }

    let mut env_counts: HashMap<&str, usize> = HashMap::new();
    for e in &input.env_vars {
        *env_counts.entry(e.workspace_id.as_str()).or_insert(0) += 1;
    }

    let ws_name_by_id: HashMap<&str, &str> = input
        .workspaces
        .iter()
        .map(|w| (w.id.as_str(), w.name.as_str()))
        .collect();

    let workspaces = input
        .workspaces
        .iter()
        .map(|w| {
            let norm = normalize_workspace_name(&w.name);
            let existing = existing_by_norm.get(&norm).copied();
            PackPreviewWorkspace {
                pack_workspace_id: w.id.clone(),
                name: w.name.trim().to_string(),
                color: w.color.clone(),
                icon: w.icon.clone(),
                resource_count: resource_counts.get(w.id.as_str()).copied().unwrap_or(0),
                script_count: script_counts.get(w.id.as_str()).copied().unwrap_or(0),
                task_count: task_counts.get(w.id.as_str()).copied().unwrap_or(0),
                env_var_count: env_counts.get(w.id.as_str()).copied().unwrap_or(0),
                conflict: existing.is_some(),
                existing_workspace_id: existing.map(|e| e.id.clone()),
                existing_workspace_name: existing.map(|e| e.name.clone()),
            }
        })
        .collect();

    let scripts = input
        .automation_scripts
        .iter()
        .filter_map(|s| {
            let ws_name = ws_name_by_id.get(s.workspace_id.as_str())?;
            let script_type = s.script_type.trim();
            Some(PackPreviewScript {
                workspace_id: s.workspace_id.clone(),
                workspace_name: ws_name.trim().to_string(),
                title: s.title.trim().to_string(),
                script_type: script_type.to_string(),
                runnable: platform::can_run_script(script_type),
                script_label: platform::script_label(script_type).to_string(),
            })
        })
        .collect();

    PackPreview {
        status: "ready".to_string(),
        file_kind: Some(file_kind),
        source_os: input.source_os.clone(),
        exported_at: input.exported_at.clone(),
        workspaces,
        scripts,
    }
}

fn display_title(primary: &str, fallback: &str) -> String {
    let trimmed = primary.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn clean_opt(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn is_valid_pack_link_target(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("http://") {
        return target.len() > "http://".len();
    }
    if lower.starts_with("https://") {
        return target.len() > "https://".len();
    }
    if lower.starts_with("file://") {
        return target.len() > "file://".len();
    }
    // Portable file-link stub form: `file:<filename>` (non-empty bare name).
    if lower.starts_with("file:") {
        return !target[5..].trim().is_empty();
    }
    false
}

fn validate_pack_resource(
    r: &ImportResourceInput,
) -> Result<(String, String, String, String), String> {
    let resource_type = r.resource_type.trim().to_lowercase();
    if resource_type != "link" && resource_type != "folder" {
        return Err(format!(
            "Invalid resource type '{resource_type}' (expected 'link' or 'folder')"
        ));
    }
    let preferred_app = r.preferred_app.trim().to_lowercase();
    if !platform::ALL_PREFERRED_APPS.contains(&preferred_app.as_str()) {
        return Err(format!(
            "Invalid preferred app '{preferred_app}' (expected one of: {})",
            platform::ALL_PREFERRED_APPS.join(", ")
        ));
    }
    let title = r.title.trim();
    if title.is_empty() {
        return Err("Resource title cannot be empty".into());
    }
    if title.len() > MAX_RESOURCE_TITLE {
        return Err(format!(
            "Resource title is too long (max {MAX_RESOURCE_TITLE} characters)"
        ));
    }
    let target = r.target_path.trim();
    if target.is_empty() {
        return Err("Target path cannot be empty".into());
    }
    if target.len() > MAX_RESOURCE_TARGET {
        return Err(format!(
            "Target path is too long (max {MAX_RESOURCE_TARGET} characters)"
        ));
    }
    if target.contains('"') || target.contains('\0') || target.chars().any(char::is_control) {
        return Err("Target path contains invalid characters".into());
    }
    if resource_type == "link" && !is_valid_pack_link_target(target) {
        return Err("Links must use http://, https://, file://, or a portable file: stub".into());
    }
    Ok((
        resource_type,
        title.to_string(),
        target.to_string(),
        preferred_app,
    ))
}

fn validate_pack_script(s: &ImportScriptInput) -> Result<(String, String), String> {
    let title = s.title.trim();
    if title.is_empty() {
        return Err("Script title cannot be empty".into());
    }
    if title.len() > MAX_SCRIPT_TITLE {
        return Err(format!(
            "Script title is too long (max {MAX_SCRIPT_TITLE} characters)"
        ));
    }
    let script_type = s.script_type.trim();
    if script_type.is_empty() {
        return Err("Script type cannot be empty".into());
    }
    if script_type.len() > MAX_SCRIPT_TYPE {
        return Err(format!(
            "Script type is too long (max {MAX_SCRIPT_TYPE} characters)"
        ));
    }
    if s.script_content.trim().is_empty() {
        return Err("Script content cannot be empty".into());
    }
    if s.script_content.len() > MAX_SCRIPT_BYTES {
        return Err("Script is too large (max 128 KB)".into());
    }
    Ok((title.to_string(), script_type.to_string()))
}

fn validate_pack_task(t: &ImportTaskInput) -> Result<String, String> {
    let title = t.title.trim();
    if title.is_empty() {
        return Err("Task title cannot be empty".into());
    }
    if title.len() > MAX_TASK_TITLE {
        return Err(format!(
            "Task title is too long (max {MAX_TASK_TITLE} characters)"
        ));
    }
    Ok(title.to_string())
}

fn validate_pack_env_var(e: &ImportEnvVarInput) -> Result<String, String> {
    let key = e.env_key.trim();
    if key.is_empty() {
        return Err("Variable name cannot be empty".into());
    }
    if key.len() > MAX_ENV_KEY {
        return Err(format!(
            "Variable name is too long (max {MAX_ENV_KEY} characters)"
        ));
    }
    if key.contains('=')
        || key.contains('\0')
        || key.chars().any(char::is_whitespace)
        || key.chars().any(char::is_control)
    {
        return Err("Variable name cannot contain '=', whitespace or control characters".into());
    }
    if e.env_value.contains('\0') {
        return Err("Variable value cannot contain control characters".into());
    }
    if e.env_value.len() > MAX_ENV_VALUE {
        return Err(format!(
            "Variable value is too long (max {MAX_ENV_VALUE} characters)"
        ));
    }
    Ok(key.to_string())
}

fn canonical_resource_target(resource_type: &str, target_path: &str) -> String {
    let normalized = normalize_target_path(resource_type, target_path)
        .unwrap_or_else(|_| target_path.trim().to_string());
    normalized.trim().to_lowercase()
}

fn next_copy_name(base_name: &str, known_names: &HashSet<String>) -> String {
    let base = base_name.trim();
    let mut n: usize = 2;
    loop {
        let suffix = format!(" ({n})");
        let candidate = if base.len() + suffix.len() <= MAX_WORKSPACE_NAME {
            format!("{base}{suffix}")
        } else {
            let max_base = MAX_WORKSPACE_NAME.saturating_sub(suffix.len());
            let mut end = max_base.min(base.len());
            while end > 0 && !base.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}{suffix}", base[..end].trim_end())
        };
        if !known_names.contains(&normalize_workspace_name(&candidate)) {
            return candidate;
        }
        n += 1;
    }
}

/// Purely computes the full additive import plan (fresh IDs, merge deduplication,
/// copy suffixing, sort orders, validation, and skipped reasons) against `snapshot`
/// with all optional modules enabled.
pub fn plan_import(
    input: &ImportPackInput,
    snapshot: &RecipientSnapshot,
    choices: &[WorkspaceImportChoice],
) -> ImportPlan {
    plan_import_with_modules(
        input,
        snapshot,
        choices,
        EnabledModules {
            tasks: true,
            automation: true,
        },
    )
}

/// Purely computes the full additive import plan while enforcing `enabled_modules`:
/// scripts and environment variables are hard-skipped when `automation` is off,
/// and tasks are hard-skipped when `tasks` is off, so disabled-module items are
/// never scheduled for insertion into SQLite.
pub fn plan_import_with_modules(
    input: &ImportPackInput,
    snapshot: &RecipientSnapshot,
    choices: &[WorkspaceImportChoice],
    enabled_modules: EnabledModules,
) -> ImportPlan {
    let mut plan = ImportPlan::default();

    let choice_by_id: HashMap<&str, &WorkspaceImportChoice> = choices
        .iter()
        .map(|c| (c.pack_workspace_id.as_str(), c))
        .collect();

    let mut ws_id_by_norm: HashMap<String, String> = snapshot
        .existing_workspaces
        .iter()
        .map(|w| (normalize_workspace_name(&w.name), w.id.clone()))
        .collect();
    let mut known_names: HashSet<String> = ws_id_by_norm.keys().cloned().collect();
    let existing_ws_ids: HashSet<String> = snapshot
        .existing_workspaces
        .iter()
        .map(|w| w.id.clone())
        .collect();
    let mut merged_existing_ids: HashSet<String> = HashSet::new();

    let mut next_ws_sort_order = snapshot.max_workspace_sort_order.map_or(0, |m| m + 1);
    let mut ws_id_map: HashMap<String, String> = HashMap::new();

    for w in &input.workspaces {
        let Some(choice) = choice_by_id.get(w.id.as_str()).copied() else {
            continue;
        };
        if !choice.include {
            continue;
        }

        let trimmed = w.name.trim();
        if trimmed.is_empty() {
            plan.summary.workspaces_skipped += 1;
            plan.summary.skipped_items.push(SkippedImportItem {
                kind: "workspace".to_string(),
                title: "<untitled workspace>".to_string(),
                reason: "Workspace name cannot be empty".to_string(),
            });
            continue;
        }
        if trimmed.len() > MAX_WORKSPACE_NAME {
            plan.summary.workspaces_skipped += 1;
            plan.summary.skipped_items.push(SkippedImportItem {
                kind: "workspace".to_string(),
                title: trimmed.to_string(),
                reason: format!(
                    "Workspace name is too long (max {MAX_WORKSPACE_NAME} characters)"
                ),
            });
            continue;
        }

        let norm = normalize_workspace_name(trimmed);
        if known_names.contains(&norm) {
            match choice.conflict_action {
                ConflictAction::Skip => {
                    plan.summary.workspaces_skipped += 1;
                    plan.summary.skipped_items.push(SkippedImportItem {
                        kind: "workspace".to_string(),
                        title: trimmed.to_string(),
                        reason: "A workspace with this name already exists".to_string(),
                    });
                }
                ConflictAction::Merge => {
                    if let Some(target_id) = ws_id_by_norm.get(&norm).cloned() {
                        ws_id_map.insert(w.id.clone(), target_id.clone());
                        if existing_ws_ids.contains(&target_id)
                            && merged_existing_ids.insert(target_id.clone())
                        {
                            plan.summary.workspaces_merged += 1;
                        }
                        if plan.summary.first_workspace_id.is_none() {
                            plan.summary.first_workspace_id = Some(target_id);
                        }
                    }
                }
                ConflictAction::Copy => {
                    let copy_name = next_copy_name(trimmed, &known_names);
                    let copy_norm = normalize_workspace_name(&copy_name);
                    let new_id = Uuid::new_v4().to_string();
                    known_names.insert(copy_norm.clone());
                    ws_id_by_norm.insert(copy_norm, new_id.clone());
                    ws_id_map.insert(w.id.clone(), new_id.clone());

                    plan.workspaces.push(PlannedWorkspace {
                        id: new_id.clone(),
                        name: copy_name,
                        color: clean_opt(&w.color),
                        icon: clean_opt(&w.icon),
                        sort_order: next_ws_sort_order,
                    });
                    next_ws_sort_order += 1;
                    plan.summary.workspaces_added += 1;
                    if plan.summary.first_workspace_id.is_none() {
                        plan.summary.first_workspace_id = Some(new_id);
                    }
                }
            }
            continue;
        }

        let new_id = Uuid::new_v4().to_string();
        known_names.insert(norm.clone());
        ws_id_by_norm.insert(norm, new_id.clone());
        ws_id_map.insert(w.id.clone(), new_id.clone());

        plan.workspaces.push(PlannedWorkspace {
            id: new_id.clone(),
            name: trimmed.to_string(),
            color: clean_opt(&w.color),
            icon: clean_opt(&w.icon),
            sort_order: next_ws_sort_order,
        });
        next_ws_sort_order += 1;
        plan.summary.workspaces_added += 1;
        if plan.summary.first_workspace_id.is_none() {
            plan.summary.first_workspace_id = Some(new_id);
        }
    }

    // Seed per-workspace sort-order cursors and deduplication sets from existing recipient state.
    let mut next_resource_sort: HashMap<String, i64> = HashMap::new();
    let mut seen_resource_targets: HashSet<(String, String, String)> = HashSet::new();
    let mut seen_local_bare_names: HashSet<(String, String, String)> = HashSet::new();
    for er in &snapshot.existing_resources {
        let entry = next_resource_sort.entry(er.workspace_id.clone()).or_insert(0);
        if er.sort_order + 1 > *entry {
            *entry = er.sort_order + 1;
        }
        let rt = er.resource_type.trim().to_lowercase();
        let canonical = canonical_resource_target(&rt, &er.target_path);
        seen_resource_targets.insert((er.workspace_id.clone(), rt.clone(), canonical));
        if path_portability::is_local_resource(&rt, &er.target_path) {
            if let Some(bare) = path_portability::bare_name(&rt, &er.target_path) {
                seen_local_bare_names.insert((er.workspace_id.clone(), rt, bare.to_lowercase()));
            }
        }
    }

    for r in &input.resources {
        let Some(target_ws_id) = ws_id_map.get(&r.workspace_id) else {
            continue;
        };
        match validate_pack_resource(r) {
            Ok((resource_type, title, target_path, preferred_app)) => {
                let canonical = canonical_resource_target(&resource_type, &target_path);
                let exact_dup = seen_resource_targets.contains(&(
                    target_ws_id.clone(),
                    resource_type.clone(),
                    canonical.clone(),
                ));
                let stub_dup = !exact_dup
                    && path_portability::is_portable_stub(&resource_type, &target_path)
                    && path_portability::bare_name(&resource_type, &target_path).is_some_and(
                        |bare| {
                            seen_local_bare_names.contains(&(
                                target_ws_id.clone(),
                                resource_type.clone(),
                                bare.to_lowercase(),
                            ))
                        },
                    );
                if exact_dup || stub_dup {
                    plan.summary.resources_skipped += 1;
                    plan.summary.skipped_items.push(SkippedImportItem {
                        kind: "resource".to_string(),
                        title,
                        reason: "Already exists in workspace".to_string(),
                    });
                    continue;
                }

                seen_resource_targets.insert((
                    target_ws_id.clone(),
                    resource_type.clone(),
                    canonical,
                ));
                if path_portability::is_local_resource(&resource_type, &target_path) {
                    if let Some(bare) = path_portability::bare_name(&resource_type, &target_path) {
                        seen_local_bare_names.insert((
                            target_ws_id.clone(),
                            resource_type.clone(),
                            bare.to_lowercase(),
                        ));
                    }
                }

                let entry = next_resource_sort.entry(target_ws_id.clone()).or_insert(0);
                let sort_order = *entry;
                *entry += 1;
                plan.resources.push(PlannedResource {
                    id: Uuid::new_v4().to_string(),
                    workspace_id: target_ws_id.clone(),
                    resource_type,
                    title,
                    target_path,
                    preferred_app,
                    profile_name: clean_opt(&r.profile_name),
                    sort_order,
                });
                plan.summary.resources_added += 1;
            }
            Err(reason) => {
                plan.summary.resources_skipped += 1;
                plan.summary.skipped_items.push(SkippedImportItem {
                    kind: "resource".to_string(),
                    title: display_title(&r.title, &r.target_path),
                    reason,
                });
            }
        }
    }

    let mut next_script_sort: HashMap<String, i64> = HashMap::new();
    let mut seen_scripts: HashSet<(String, String, String)> = HashSet::new();
    for es in &snapshot.existing_scripts {
        let entry = next_script_sort.entry(es.workspace_id.clone()).or_insert(0);
        if es.sort_order + 1 > *entry {
            *entry = es.sort_order + 1;
        }
        seen_scripts.insert((
            es.workspace_id.clone(),
            es.title.trim().to_lowercase(),
            es.script_type.trim().to_lowercase(),
        ));
    }

    for s in &input.automation_scripts {
        let Some(target_ws_id) = ws_id_map.get(&s.workspace_id) else {
            continue;
        };
        if !enabled_modules.automation {
            plan.summary.scripts_skipped += 1;
            plan.summary.skipped_items.push(SkippedImportItem {
                kind: "script".to_string(),
                title: display_title(&s.title, "<untitled script>"),
                reason: "Automation & Developer Tools module is off".to_string(),
            });
            continue;
        }
        match validate_pack_script(s) {
            Ok((title, script_type)) => {
                let dedupe_key = (
                    target_ws_id.clone(),
                    title.to_lowercase(),
                    script_type.to_lowercase(),
                );
                if !seen_scripts.insert(dedupe_key) {
                    plan.summary.scripts_skipped += 1;
                    plan.summary.skipped_items.push(SkippedImportItem {
                        kind: "script".to_string(),
                        title,
                        reason: "Already exists in workspace".to_string(),
                    });
                    continue;
                }

                let entry = next_script_sort.entry(target_ws_id.clone()).or_insert(0);
                let sort_order = *entry;
                *entry += 1;
                if !platform::can_run_script(&script_type) {
                    plan.summary.unrunnable_count += 1;
                    if plan.summary.unrunnable_scripts.len() < MAX_LISTED_UNRUNNABLE {
                        plan.summary.unrunnable_scripts.push(title.clone());
                    }
                    let label = platform::script_label(&script_type).to_string();
                    if !plan.summary.unrunnable_types.contains(&label) {
                        plan.summary.unrunnable_types.push(label);
                    }
                }
                plan.scripts.push(PlannedScript {
                    id: Uuid::new_v4().to_string(),
                    workspace_id: target_ws_id.clone(),
                    title,
                    script_type,
                    script_content: s.script_content.clone(),
                    sort_order,
                });
                plan.summary.scripts_added += 1;
            }
            Err(reason) => {
                plan.summary.scripts_skipped += 1;
                plan.summary.skipped_items.push(SkippedImportItem {
                    kind: "script".to_string(),
                    title: display_title(&s.title, "<untitled script>"),
                    reason,
                });
            }
        }
    }

    let mut seen_tasks: HashSet<(String, String)> = snapshot
        .existing_tasks
        .iter()
        .map(|et| (et.workspace_id.clone(), et.title.trim().to_lowercase()))
        .collect();

    for t in &input.tasks {
        let Some(target_ws_id) = ws_id_map.get(&t.workspace_id) else {
            continue;
        };
        if !enabled_modules.tasks {
            plan.summary.tasks_skipped += 1;
            plan.summary.skipped_items.push(SkippedImportItem {
                kind: "task".to_string(),
                title: display_title(&t.title, "<untitled task>"),
                reason: "Tasks module is off".to_string(),
            });
            continue;
        }
        match validate_pack_task(t) {
            Ok(title) => {
                if !seen_tasks.insert((target_ws_id.clone(), title.to_lowercase())) {
                    plan.summary.tasks_skipped += 1;
                    plan.summary.skipped_items.push(SkippedImportItem {
                        kind: "task".to_string(),
                        title,
                        reason: "Already exists in workspace".to_string(),
                    });
                    continue;
                }
                plan.tasks.push(PlannedTask {
                    id: Uuid::new_v4().to_string(),
                    workspace_id: target_ws_id.clone(),
                    title,
                    is_completed: t.is_completed,
                });
                plan.summary.tasks_added += 1;
            }
            Err(reason) => {
                plan.summary.tasks_skipped += 1;
                plan.summary.skipped_items.push(SkippedImportItem {
                    kind: "task".to_string(),
                    title: display_title(&t.title, "<untitled task>"),
                    reason,
                });
            }
        }
    }

    let mut seen_env_keys: HashSet<(String, String)> = snapshot
        .existing_env_vars
        .iter()
        .map(|ee| (ee.workspace_id.clone(), ee.env_key.trim().to_string()))
        .collect();
    for e in &input.env_vars {
        let Some(target_ws_id) = ws_id_map.get(&e.workspace_id) else {
            continue;
        };
        if !enabled_modules.automation {
            plan.summary.env_vars_skipped += 1;
            plan.summary.skipped_items.push(SkippedImportItem {
                kind: "envVar".to_string(),
                title: display_title(&e.env_key, "<empty variable>"),
                reason: "Automation & Developer Tools module is off".to_string(),
            });
            continue;
        }
        match validate_pack_env_var(e) {
            Ok(key) => {
                if !seen_env_keys.insert((target_ws_id.clone(), key.clone())) {
                    plan.summary.env_vars_skipped += 1;
                    plan.summary.skipped_items.push(SkippedImportItem {
                        kind: "envVar".to_string(),
                        title: key,
                        reason: "Already exists in workspace".to_string(),
                    });
                    continue;
                }
                if e.env_value.is_empty() {
                    plan.summary.env_vars_needing_values += 1;
                }
                plan.env_vars.push(PlannedEnvVar {
                    id: Uuid::new_v4().to_string(),
                    workspace_id: target_ws_id.clone(),
                    env_key: key,
                    env_value: e.env_value.clone(),
                });
                plan.summary.env_vars_added += 1;
            }
            Err(reason) => {
                plan.summary.env_vars_skipped += 1;
                plan.summary.skipped_items.push(SkippedImportItem {
                    kind: "envVar".to_string(),
                    title: display_title(&e.env_key, "<empty variable>"),
                    reason,
                });
            }
        }
    }

    plan
}

/// Applies `plan` inside a single SQLite transaction (all-or-nothing rollback
/// on any failure) and returns the resulting [`PackImportSummary`].
pub fn apply_import_plan(
    conn: &mut rusqlite::Connection,
    plan: &ImportPlan,
) -> Result<PackImportSummary, String> {
    let tx = conn
        .transaction()
        .map_err(|e| format!("failed to begin pack import transaction: {e}"))?;

    for w in &plan.workspaces {
        tx.execute(
            "INSERT INTO workspaces (id, name, color, icon, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![w.id, w.name, w.color, w.icon, w.sort_order],
        )
        .map_err(|e| format!("failed to import workspace '{}': {e}", w.name))?;
    }

    for r in &plan.resources {
        tx.execute(
            "INSERT INTO resources (
                id, workspace_id, type, title, target_path,
                preferred_app, profile_name, sort_order
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                r.id,
                r.workspace_id,
                r.resource_type,
                r.title,
                r.target_path,
                r.preferred_app,
                r.profile_name,
                r.sort_order
            ],
        )
        .map_err(|e| format!("failed to import resource '{}': {e}", r.title))?;
    }

    for s in &plan.scripts {
        tx.execute(
            "INSERT INTO automation_scripts (
                id, workspace_id, title, script_type, script_content, sort_order
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                s.id,
                s.workspace_id,
                s.title,
                s.script_type,
                s.script_content,
                s.sort_order
            ],
        )
        .map_err(|e| format!("failed to import script '{}': {e}", s.title))?;
    }

    for t in &plan.tasks {
        tx.execute(
            "INSERT INTO tasks (id, workspace_id, title, is_completed)
             VALUES (?1, ?2, ?3, ?4)",
            params![t.id, t.workspace_id, t.title, t.is_completed as i64],
        )
        .map_err(|e| format!("failed to import task '{}': {e}", t.title))?;
    }

    for e in &plan.env_vars {
        tx.execute(
            "INSERT INTO workspace_env_vars (id, workspace_id, env_key, env_value)
             VALUES (?1, ?2, ?3, ?4)",
            params![e.id, e.workspace_id, e.env_key, e.env_value],
        )
        .map_err(|e_err| format!("failed to import variable '{}': {e_err}", e.env_key))?;
    }

    tx.commit()
        .map_err(|e| format!("failed to commit pack import: {e}"))?;

    Ok(plan.summary.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input() -> ImportPackInput {
        ImportPackInput {
            source_os: Some("macos".to_string()),
            exported_at: Some("2026-12-10 00:00:00".to_string()),
            workspaces: vec![
                ImportWorkspaceInput {
                    id: "pw1".to_string(),
                    name: "  Learn Guitar ".to_string(),
                    color: Some("#38bdf8".to_string()),
                    icon: None,
                    sort_order: 0,
                },
                ImportWorkspaceInput {
                    id: "pw2".to_string(),
                    name: "Rust Labs".to_string(),
                    color: None,
                    icon: None,
                    sort_order: 1,
                },
            ],
            resources: vec![ImportResourceInput {
                workspace_id: "pw2".to_string(),
                resource_type: "link".to_string(),
                title: "Book".to_string(),
                target_path: "https://doc.rust-lang.org/book/".to_string(),
                preferred_app: "default".to_string(),
                profile_name: None,
                sort_order: 0,
            }],
            automation_scripts: vec![ImportScriptInput {
                workspace_id: "pw2".to_string(),
                title: "Check".to_string(),
                script_type: "python".to_string(),
                script_content: "print('ok')".to_string(),
                sort_order: 0,
            }],
            tasks: vec![],
            env_vars: vec![],
        }
    }

    #[test]
    fn unselected_workspaces_are_omitted_without_adding_skip_warnings() {
        let input = sample_input();
        let snapshot = RecipientSnapshot::default();
        let choices = vec![
            WorkspaceImportChoice {
                pack_workspace_id: "pw1".to_string(),
                include: false,
                conflict_action: ConflictAction::Skip,
            },
            WorkspaceImportChoice {
                pack_workspace_id: "pw2".to_string(),
                include: true,
                conflict_action: ConflictAction::Skip,
            },
        ];

        let plan = plan_import(&input, &snapshot, &choices);
        assert_eq!(plan.workspaces.len(), 1);
        assert_eq!(plan.workspaces[0].name, "Rust Labs");
        assert_eq!(plan.summary.workspaces_added, 1);
        assert_eq!(plan.summary.workspaces_skipped, 0);
        assert!(plan.summary.skipped_items.is_empty());
    }

    #[test]
    fn rejects_disallowed_link_schemes_and_accepts_http_https_file_and_stubs() {
        assert!(is_valid_pack_link_target("https://example.com"));
        assert!(is_valid_pack_link_target("http://localhost:8080/a"));
        assert!(is_valid_pack_link_target("file:///C:/Users/alice/doc.pdf"));
        assert!(is_valid_pack_link_target("file:doc.pdf"));
        assert!(!is_valid_pack_link_target("javascript:alert(1)"));
        assert!(!is_valid_pack_link_target("data:text/html,hi"));
        assert!(!is_valid_pack_link_target("ftp://example.com/file"));
        assert!(!is_valid_pack_link_target("file:"));
        assert!(!is_valid_pack_link_target("file://"));
    }
}
