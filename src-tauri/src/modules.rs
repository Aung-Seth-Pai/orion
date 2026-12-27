//! Optional workspace module registry, query helpers, and upgrade-safe default
//! initialization.
//!
//! Orion separates always-on Core surfaces (Workspaces, Resources, Focus Timer)
//! from toggleable modules stored in `app_settings` under `module.<id>.enabled`.
//! Keeping the canonical definitions and SQLite detection logic here ensures
//! database startup, backup restore, pack import, and Spotlight search all
//! enforce the exact same module boundaries.

use rusqlite::{params, Connection, OptionalExtension};

/// `app_settings` key controlling the Tasks module.
pub const TASKS_MODULE_KEY: &str = "module.tasks.enabled";
/// `app_settings` key controlling the Automation & Developer Tools module.
pub const AUTOMATION_MODULE_KEY: &str = "module.automation.enabled";

/// Default IDE command value that does NOT count as a custom developer override
/// during v0.7 -> v0.8 upgrade auto-detection.
const DEFAULT_IDE_FALLBACK: &str = "code";

/// Optional workspace capabilities that users can toggle in Settings → Modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    Tasks,
    Automation,
}

/// Every registered optional module in canonical display order.
pub const ALL_MODULES: &[ModuleId] = &[ModuleId::Tasks, ModuleId::Automation];

impl ModuleId {
    /// The `app_settings` key backing this module's enabled state.
    pub const fn setting_key(self) -> &'static str {
        match self {
            ModuleId::Tasks => TASKS_MODULE_KEY,
            ModuleId::Automation => AUTOMATION_MODULE_KEY,
        }
    }

    /// The default enabled state on a fresh install when no setting is stored.
    pub const fn default_enabled(self) -> bool {
        match self {
            ModuleId::Tasks => true,
            ModuleId::Automation => false,
        }
    }
}

/// Snapshot of every optional module's resolved enabled state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnabledModules {
    pub tasks: bool,
    pub automation: bool,
}

impl EnabledModules {
    pub const fn is_enabled(self, module: ModuleId) -> bool {
        match module {
            ModuleId::Tasks => self.tasks,
            ModuleId::Automation => self.automation,
        }
    }
}

/// Parses an explicit `"true"` or `"false"` setting value, returning `None`
/// for unrecognized or malformed inputs so callers fall back to defaults.
fn parse_bool_setting(raw: &str) -> Option<bool> {
    match raw.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Returns whether `module` is currently enabled according to `app_settings`,
/// falling back cleanly to `module.default_enabled()` if unset or unrecognized.
pub fn is_module_enabled(conn: &Connection, module: ModuleId) -> bool {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![module.setting_key()],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|v| parse_bool_setting(&v))
    .unwrap_or_else(|| module.default_enabled())
}

/// Returns the resolved enabled state for every optional module on `conn`.
pub fn enabled_modules(conn: &Connection) -> EnabledModules {
    EnabledModules {
        tasks: is_module_enabled(conn, ModuleId::Tasks),
        automation: is_module_enabled(conn, ModuleId::Automation),
    }
}

/// Returns `true` if `conn` already contains developer/automation data that
/// warrants auto-enabling `Automation & Developer Tools` during a v0.7 upgrade
/// or v0.7 Personal Backup restore:
///
/// - Any row in `automation_scripts` (workspace or global)
/// - Any row in `workspace_env_vars`
/// - A non-empty `python_path` or `node_path` in `app_settings`
/// - A non-empty `default_ide` in `app_settings` differing from `"code"`
pub fn has_automation_data(conn: &Connection) -> rusqlite::Result<bool> {
    let has_scripts: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM automation_scripts)",
        [],
        |row| row.get(0),
    )?;
    if has_scripts {
        return Ok(true);
    }

    let has_env_vars: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_env_vars)",
        [],
        |row| row.get(0),
    )?;
    if has_env_vars {
        return Ok(true);
    }

    for key in ["python_path", "node_path"] {
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        if value.is_some_and(|v| !v.trim().is_empty()) {
            return Ok(true);
        }
    }

    let default_ide: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'default_ide'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if default_ide.is_some_and(|v| {
        let trimmed = v.trim();
        !trimmed.is_empty() && trimmed != DEFAULT_IDE_FALLBACK
    }) {
        return Ok(true);
    }

    Ok(false)
}

/// Persists default module states in `app_settings` for any module key that is
/// not yet set. Already-present keys are never overwritten, so explicit user
/// choices (`"true"` or `"false"`) are preserved across restarts.
///
/// For an unset `module.automation.enabled`, inspects existing tables/settings
/// via [`has_automation_data`] so v0.7 upgrades with scripts, env vars, or
/// custom IDE/interpreter paths keep Automation enabled automatically.
pub fn ensure_module_defaults(conn: &Connection) -> rusqlite::Result<()> {
    for &module in ALL_MODULES {
        let key = module.setting_key();
        let existing: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        if existing.is_some() {
            continue;
        }

        let enabled = match module {
            ModuleId::Tasks => module.default_enabled(),
            ModuleId::Automation => has_automation_data(conn)?,
        };
        let value = if enabled { "true" } else { "false" };
        conn.execute(
            "INSERT OR IGNORE INTO app_settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_module_keys_and_defaults_match_spec() {
        assert_eq!(ALL_MODULES, &[ModuleId::Tasks, ModuleId::Automation]);
        assert_eq!(ModuleId::Tasks.setting_key(), "module.tasks.enabled");
        assert!(ModuleId::Tasks.default_enabled());
        assert_eq!(
            ModuleId::Automation.setting_key(),
            "module.automation.enabled"
        );
        assert!(!ModuleId::Automation.default_enabled());
    }

    #[test]
    fn enabled_modules_helper_indexes_each_module_id() {
        let state = EnabledModules {
            tasks: false,
            automation: true,
        };
        assert!(!state.is_enabled(ModuleId::Tasks));
        assert!(state.is_enabled(ModuleId::Automation));
    }
}
