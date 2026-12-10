//! Pure pre-export secret scanner for workspace automation scripts.
//!
//! Scans selected scripts against the user's home directory, username, and
//! selected workspaces' current environment variable values, returning
//! non-blocking per-script warnings without ever echoing secret values or
//! modifying script content.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// Minimum length (in Unicode scalar values) an env var value must have to
/// trigger a match, avoiding noise on short flags like `"1"`, `"dev"`, `"yes"`.
pub const MIN_ENV_VALUE_CHARS: usize = 4;

/// A script input to inspect for potential hard-coded secrets or local paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanScriptInput {
    pub script_id: String,
    pub workspace_id: String,
    pub script_title: String,
    pub script_content: String,
}

/// An environment variable name/value pair from the selected workspaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanEnvVarInput {
    pub env_key: String,
    pub env_value: String,
}

/// Category of sensitive data matched in a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecretMatchKind {
    HomePath,
    Username,
    EnvValue,
}

/// A single match category for a script. Never contains any secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretMatch {
    pub kind: SecretMatchKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_key: Option<String>,
}

/// Non-blocking warning for one script that matched at least one category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSecretWarning {
    pub script_id: String,
    pub workspace_id: String,
    pub script_title: String,
    pub matches: Vec<SecretMatch>,
}

fn normalize_home_pattern(home_dir: Option<&str>) -> Option<String> {
    let trimmed = home_dir?.trim().trim_end_matches(['/', '\\']);
    if trimmed.len() < 2 {
        return None;
    }
    // Reject bare Windows drive prefixes like "C:" that would cause noisy matches.
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        return None;
    }
    let normalized = trimmed.replace('\\', "/").to_lowercase();
    if normalized.trim_matches('/').is_empty() {
        return None;
    }
    Some(normalized)
}

fn normalize_username_pattern(username: Option<&str>) -> Option<String> {
    let trimmed = username?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_lowercase())
}

/// Scans `scripts` for references to `home_dir`, `username`, or any env var
/// value in `env_vars` of length >= [`MIN_ENV_VALUE_CHARS`].
///
/// Matching is case-insensitive for `home_dir` and `username`, and exact
/// (case-sensitive) for env var values. Secret values are never echoed in the
/// returned warnings, and scripts are never modified.
pub fn scan_scripts(
    scripts: &[ScanScriptInput],
    home_dir: Option<&str>,
    username: Option<&str>,
    env_vars: &[ScanEnvVarInput],
) -> Vec<ScriptSecretWarning> {
    let home_pattern = normalize_home_pattern(home_dir);
    let user_pattern = normalize_username_pattern(username);
    let active_env_vars: Vec<&ScanEnvVarInput> = env_vars
        .iter()
        .filter(|ev| {
            !ev.env_key.trim().is_empty() && ev.env_value.chars().count() >= MIN_ENV_VALUE_CHARS
        })
        .collect();

    let mut warnings = Vec::new();

    for script in scripts {
        let mut matches = Vec::new();

        if let Some(ref home_pat) = home_pattern {
            let content_path_lower = script
                .script_content
                .replace("\\\\", "/")
                .replace('\\', "/")
                .to_lowercase();
            if content_path_lower.contains(home_pat.as_str()) {
                matches.push(SecretMatch {
                    kind: SecretMatchKind::HomePath,
                    env_key: None,
                });
            }
        }

        if let Some(ref user_pat) = user_pattern {
            if script.script_content.to_lowercase().contains(user_pat.as_str()) {
                matches.push(SecretMatch {
                    kind: SecretMatchKind::Username,
                    env_key: None,
                });
            }
        }

        if !active_env_vars.is_empty() {
            let mut matched_keys = HashSet::new();
            for ev in &active_env_vars {
                if script.script_content.contains(ev.env_value.as_str())
                    && matched_keys.insert(ev.env_key.as_str())
                {
                    matches.push(SecretMatch {
                        kind: SecretMatchKind::EnvValue,
                        env_key: Some(ev.env_key.clone()),
                    });
                }
            }
        }

        if !matches.is_empty() {
            warnings.push(ScriptSecretWarning {
                script_id: script.script_id.clone(),
                workspace_id: script.workspace_id.clone(),
                script_title: script.script_title.clone(),
                matches,
            });
        }
    }

    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(id: &str, title: &str, content: &str) -> ScanScriptInput {
        ScanScriptInput {
            script_id: id.to_string(),
            workspace_id: "ws-1".to_string(),
            script_title: title.to_string(),
            script_content: content.to_string(),
        }
    }

    fn env_var(key: &str, value: &str) -> ScanEnvVarInput {
        ScanEnvVarInput {
            env_key: key.to_string(),
            env_value: value.to_string(),
        }
    }

    #[test]
    fn detects_home_path_case_insensitively_across_windows_and_posix_separators() {
        let scripts = vec![
            script("s1", "Win Backslash", r#"cd c:\users\ALICE\projects"#),
            script("s2", "Win Forward", "open('C:/Users/alice/notes.txt')"),
            script("s3", "Win Escaped", r#"const p = "C:\\Users\\Alice\\app";"#),
            script("s4", "Clean Script", "echo hello world"),
        ];

        let warnings = scan_scripts(&scripts, Some(r"C:\Users\alice\"), None, &[]);
        assert_eq!(warnings.len(), 3);
        assert_eq!(warnings[0].script_id, "s1");
        assert_eq!(warnings[1].script_id, "s2");
        assert_eq!(warnings[2].script_id, "s3");
        for w in &warnings {
            assert_eq!(
                w.matches,
                vec![SecretMatch {
                    kind: SecretMatchKind::HomePath,
                    env_key: None,
                }]
            );
        }

        let mac_scripts = vec![script("s5", "Mac Script", "cat /users/BOB/.ssh/config")];
        let mac_warnings = scan_scripts(&mac_scripts, Some("/Users/bob"), None, &[]);
        assert_eq!(mac_warnings.len(), 1);
        assert_eq!(mac_warnings[0].matches[0].kind, SecretMatchKind::HomePath);
    }

    #[test]
    fn detects_username_case_insensitively_and_ignores_blank_username() {
        let scripts = vec![
            script("s1", "Mentions User", "ssh ALICE@prod.example.com"),
            script("s2", "Clean", "npm run build"),
        ];

        let warnings = scan_scripts(&scripts, None, Some("alice"), &[]);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].script_id, "s1");
        assert_eq!(
            warnings[0].matches,
            vec![SecretMatch {
                kind: SecretMatchKind::Username,
                env_key: None,
            }]
        );

        assert!(scan_scripts(&scripts, None, Some("   "), &[]).is_empty());
        assert!(scan_scripts(&scripts, None, None, &[]).is_empty());
    }

    #[test]
    fn matches_env_values_exactly_and_ignores_empty_or_under_four_chars() {
        let env_vars = vec![
            env_var("EMPTY_KEY", ""),
            env_var("SHORT_ONE", "a"),
            env_var("SHORT_THREE", "dev"),
            env_var("EXACT_FOUR", "Ab12"),
            env_var("API_TOKEN", "sk-LiveSecretToken99"),
        ];
        let scripts = vec![
            script("s1", "Short Only", "echo a dev"),
            script("s2", "Wrong Case", "TOKEN=sk-livesecrettoken99"),
            script("s3", "Exact Four", "PASS=Ab12"),
            script(
                "s4",
                "Exact Token",
                "curl -H 'Authorization: Bearer sk-LiveSecretToken99' https://api.example",
            ),
        ];

        let warnings = scan_scripts(&scripts, None, None, &env_vars);
        assert_eq!(warnings.len(), 2);

        assert_eq!(warnings[0].script_id, "s3");
        assert_eq!(
            warnings[0].matches,
            vec![SecretMatch {
                kind: SecretMatchKind::EnvValue,
                env_key: Some("EXACT_FOUR".to_string()),
            }]
        );

        assert_eq!(warnings[1].script_id, "s4");
        assert_eq!(
            warnings[1].matches,
            vec![SecretMatch {
                kind: SecretMatchKind::EnvValue,
                env_key: Some("API_TOKEN".to_string()),
            }]
        );
    }

    #[test]
    fn never_echoes_secret_values_home_paths_or_usernames_and_deduplicates_keys() {
        let scripts = vec![script(
            "s1",
            "Deploy",
            r#"cd C:\Users\alice\repo && curl -H "X-Key: super-secret-999" && echo super-secret-999"#,
        )];
        let env_vars = vec![
            env_var("DEPLOY_KEY", "super-secret-999"),
            env_var("DEPLOY_KEY", "super-secret-999"),
        ];

        let original_content = scripts[0].script_content.clone();
        let warnings = scan_scripts(
            &scripts,
            Some(r"C:\Users\alice"),
            Some("alice"),
            &env_vars,
        );

        // Input scripts remain untouched.
        assert_eq!(scripts[0].script_content, original_content);

        assert_eq!(warnings.len(), 1);
        assert_eq!(
            warnings[0].matches,
            vec![
                SecretMatch {
                    kind: SecretMatchKind::HomePath,
                    env_key: None,
                },
                SecretMatch {
                    kind: SecretMatchKind::Username,
                    env_key: None,
                },
                SecretMatch {
                    kind: SecretMatchKind::EnvValue,
                    env_key: Some("DEPLOY_KEY".to_string()),
                },
            ]
        );

        let json = serde_json::to_string(&warnings).unwrap();
        assert!(json.contains("\"homePath\""));
        assert!(json.contains("\"username\""));
        assert!(json.contains("\"envValue\""));
        assert!(json.contains("\"envKey\":\"DEPLOY_KEY\""));
        for forbidden in ["super-secret-999", r"C:\Users\alice", "alice"] {
            assert!(
                !json.contains(forbidden),
                "warning JSON must never echo '{forbidden}': {json}"
            );
        }
    }
}
