use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i64,
    pub created_at: String,
    /// Unix seconds of the last "Total time" reset; 0 means never reset.
    /// Defaulted on deserialize so backups written before schema version 1
    /// still import.
    #[serde(default)]
    pub timer_reset_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorkspace {
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: String,
    pub workspace_id: String,
    #[serde(rename = "type")]
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    pub preferred_app: String,
    pub profile_name: Option<String>,
    pub sort_order: i64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewResource {
    pub workspace_id: String,
    #[serde(rename = "type")]
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    #[serde(default = "default_preferred_app")]
    pub preferred_app: String,
    pub profile_name: Option<String>,
}

fn default_preferred_app() -> String {
    "default".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePatch {
    pub title: Option<String>,
    pub target_path: Option<String>,
    #[serde(rename = "type")]
    pub resource_type: Option<String>,
    pub preferred_app: Option<String>,
    pub profile_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationScript {
    pub id: String,
    pub workspace_id: Option<String>,
    pub title: String,
    pub script_type: String,
    pub script_content: String,
    pub sort_order: i64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewScript {
    pub workspace_id: Option<String>,
    pub title: String,
    pub script_type: String,
    pub script_content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptPatch {
    pub title: Option<String>,
    pub script_type: Option<String>,
    pub script_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerLog {
    pub id: String,
    pub workspace_id: String,
    pub duration_seconds: i64,
    pub session_type: String,
    pub started_at: String,
    pub ended_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTimerLog {
    pub workspace_id: String,
    pub duration_seconds: i64,
    #[serde(default = "default_session_type")]
    pub session_type: String,
}

fn default_session_type() -> String {
    "stopwatch".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub item_type: String,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub action: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: i32,
    pub exported_at: String,
    pub workspaces: Vec<Workspace>,
    pub resources: Vec<Resource>,
    pub automation_scripts: Vec<AutomationScript>,
    pub timer_logs: Vec<TimerLog>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub workspace_env_vars: Vec<EnvVar>,
    /// Stored `app_settings` key-value pairs (including `module.*.enabled`,
    /// theme, IDE/interpreter overrides, and preferences). Omitted when empty
    /// to preserve legacy minimal backup JSON shape and defaulted on
    /// deserialize so v1/v2/v0.7 backups without `appSettings` import cleanly.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub app_settings: BTreeMap<String, String>,
}

/// Everything the frontend needs to know about the host platform, fetched once
/// at startup.
///
/// One command rather than a set of `cfg`-like checks in TypeScript, and
/// preferred over `tauri-plugin-os` because the answers are not really about
/// the OS — they are about what *this build of Orion* can do on it. Keeping
/// them in Rust means the dropdown and the launcher cannot disagree about which
/// script types are runnable, which is exactly the bug that would be invisible
/// until someone pressed Run.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    /// `"windows"` or `"macos"`.
    pub os: String,
    /// Script types this machine can execute, in the order to offer them.
    pub runnable_script_types: Vec<String>,
    /// Every script type Orion can store, so the UI can label an inert one.
    pub all_script_types: Vec<String>,
    /// `preferred_app` values with a launcher on this platform.
    pub browsers: Vec<String>,
    /// "Windows Terminal" / "Terminal".
    pub terminal_label: String,
    /// "Explorer" / "Finder".
    pub file_manager_label: String,
    /// `"\\"` or `"/"`, for displaying stored paths the way the user typed them.
    pub path_separator: String,
    /// The shortcut a fresh install uses, which differs per platform.
    pub default_shortcut: String,
}

/// What can be told about a backup file without being able to open it.
///
/// A struct rather than a bare `bool` so a later build can say more -- the
/// format version, say -- without changing the command's shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// Whether a password is needed to import it.
    pub encrypted: bool,
}

/// What an import actually brought in, so the UI can say so rather than just
/// "Done".
///
/// The counts are there to make a replacement import legible — it wipes
/// everything first, so "imported 4 workspaces" is the difference between
/// confidence and a quiet sense that something may have gone missing.
///
/// `unrunnable_scripts` is the part that matters across platforms. A setup
/// exported on Windows keeps its PowerShell scripts when imported on a Mac;
/// they are simply inert there. Saying nothing would leave the user to discover
/// that one script at a time, each time looking like a bug.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub workspaces: usize,
    pub resources: usize,
    pub scripts: usize,
    pub timer_logs: usize,
    pub tasks: usize,
    pub env_vars: usize,
    /// Titles of the scripts that cannot run on this platform, capped so a
    /// pathological backup cannot turn into a wall of text.
    pub unrunnable_scripts: Vec<String>,
    /// How many there were in total, which may exceed the titles listed.
    pub unrunnable_count: usize,
    /// The script types involved, deduplicated and labelled for display
    /// ("PowerShell", "WSL bash") rather than as stored ids.
    pub unrunnable_types: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub is_completed: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub workspace_id: String,
    pub title: String,
}

/// An existing resource offered as a possible duplicate while adding a new one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSuggestion {
    pub id: String,
    #[serde(rename = "type")]
    pub resource_type: String,
    pub title: String,
    pub target_path: String,
    /// Which workspace holds it — the useful part when the match is elsewhere.
    pub workspace_id: String,
    pub workspace_name: String,
    /// How this was found: "exact", "keyword" or "semantic". The UI words an
    /// exact duplicate differently from a resemblance.
    pub match_kind: String,
}

/// State of the local semantic search feature, for the Settings panel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    /// Whether the embedding model is present on disk and ready to use.
    pub downloaded: bool,
    /// How many items currently have a vector in the index.
    pub indexed_count: i64,
    /// How many items exist that *could* be indexed, so the UI can tell a
    /// finished backfill from a stale one.
    pub indexable_count: i64,
    /// Bytes the cached weights occupy, so the UI can say what removing them
    /// would reclaim. Zero when nothing is cached.
    pub model_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvVar {
    pub id: String,
    pub workspace_id: String,
    pub env_key: String,
    pub env_value: String,
}
