//! Characterization contract pinning expectation E4 (preserve):
//! Cross-platform scripts remain stored, visible, editable, and explicitly
//! inert with a reason rather than deleted; native paths normalize according
//! to host OS rules; unavailable preferred browsers fall back to system default.

use orion_lib::commands::{get_platform_info, import_data_into_conn, normalize_target_path};
use orion_lib::db;
use orion_lib::platform;

#[test]
fn runnable_script_types_are_a_subset_of_storable_types_and_match_platform_info() {
    for script_type in platform::RUNNABLE_SCRIPT_TYPES {
        assert!(
            platform::ALL_SCRIPT_TYPES.contains(script_type),
            "runnable type '{script_type}' must be storable"
        );
        assert!(platform::can_run_script(script_type));
        assert_eq!(platform::unrunnable_reason(script_type), None);
        assert!(!platform::script_label(script_type).is_empty());
        assert!(!platform::script_extension(script_type).is_empty());
    }

    for script_type in platform::ALL_SCRIPT_TYPES {
        assert!(!platform::script_label(script_type).is_empty());
    }

    let info = get_platform_info();
    assert_eq!(info.os, platform::OS);
    assert_eq!(
        info.runnable_script_types,
        platform::RUNNABLE_SCRIPT_TYPES
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        info.all_script_types,
        platform::ALL_SCRIPT_TYPES
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        info.browsers,
        platform::PREFERRED_APPS
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(info.terminal_label, platform::TERMINAL_LABEL);
    assert_eq!(info.file_manager_label, platform::FILE_MANAGER_LABEL);
    assert_eq!(info.path_separator, platform::PATH_SEPARATOR);
    assert_eq!(info.default_shortcut, platform::DEFAULT_SPOTLIGHT_SHORTCUT);

    #[cfg(target_os = "windows")]
    {
        assert_eq!(platform::OS, "windows");
        assert!(platform::can_run_script("powershell"));
        assert!(platform::can_run_script("cmd"));
        assert!(platform::can_run_script("wsl_bash"));
        assert!(platform::can_run_script("python"));
        assert!(platform::can_run_script("node"));
        assert!(!platform::can_run_script("zsh"));
        assert!(!platform::can_run_script("bash"));
    }

    #[cfg(target_os = "macos")]
    {
        assert_eq!(platform::OS, "macos");
        assert!(platform::can_run_script("zsh"));
        assert!(platform::can_run_script("bash"));
        assert!(platform::can_run_script("python"));
        assert!(platform::can_run_script("node"));
        assert!(!platform::can_run_script("powershell"));
        assert!(!platform::can_run_script("cmd"));
        assert!(!platform::can_run_script("wsl_bash"));
    }
}

#[test]
fn cross_platform_and_unknown_script_types_return_human_readable_unrunnable_reasons() {
    let mut non_runnable_count = 0usize;

    for script_type in platform::ALL_SCRIPT_TYPES {
        if platform::can_run_script(script_type) {
            assert_eq!(platform::unrunnable_reason(script_type), None);
        } else {
            non_runnable_count += 1;
            let reason = platform::unrunnable_reason(script_type)
                .unwrap_or_else(|| panic!("expected unrunnable reason for '{script_type}'"));
            assert!(
                reason.contains(platform::script_label(script_type)),
                "reason should label the script type: {reason}"
            );
            assert!(
                reason.contains("Windows") || reason.contains("macOS"),
                "reason should state which OS can run the script: {reason}"
            );
            assert!(
                reason.contains("kept"),
                "reason should reassure the user the script is preserved: {reason}"
            );
        }
    }

    assert!(
        non_runnable_count > 0,
        "each supported OS has at least one other-platform script type"
    );

    let unknown_reason = platform::unrunnable_reason("fish")
        .expect("unknown future script type must not be runnable");
    assert!(unknown_reason.contains("fish"), "{unknown_reason}");
    assert!(!platform::can_run_script("fish"));
}

#[test]
fn cross_platform_scripts_are_stored_verbatim_on_import_and_reported_as_unrunnable() {
    let backup = serde_json::json!({
        "version": 2,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [
            {
                "id": "w1",
                "name": "Cross-OS",
                "color": null,
                "icon": null,
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00",
                "timerResetAt": 0
            }
        ],
        "resources": [],
        "automationScripts": [
            {
                "id": "s-py",
                "workspaceId": "w1",
                "title": "Portable Python",
                "scriptType": "python",
                "scriptContent": "print('portable')",
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00"
            },
            {
                "id": "s-win",
                "workspaceId": "w1",
                "title": "Windows Deploy",
                "scriptType": "powershell",
                "scriptContent": "Write-Host 'win'",
                "sortOrder": 1,
                "createdAt": "2026-01-01 00:00:00"
            },
            {
                "id": "s-mac",
                "workspaceId": "w1",
                "title": "macOS Cleanup",
                "scriptType": "zsh",
                "scriptContent": "echo 'mac'",
                "sortOrder": 2,
                "createdAt": "2026-01-01 00:00:00"
            },
            {
                "id": "s-future",
                "workspaceId": null,
                "title": "Future Shell",
                "scriptType": "fish",
                "scriptContent": "echo 'future'",
                "sortOrder": 3,
                "createdAt": "2026-01-01 00:00:00"
            }
        ],
        "timerLogs": [],
        "tasks": [],
        "workspaceEnvVars": []
    })
    .to_string();

    let mut conn = db::open_in_memory().unwrap();
    let summary = import_data_into_conn(&mut conn, backup, None)
        .expect("cross-platform backup must import without dropping scripts");

    assert_eq!(summary.scripts, 4);
    assert_eq!(summary.unrunnable_count, 2);
    assert!(summary.unrunnable_scripts.contains(&"Future Shell".to_string()));

    #[cfg(target_os = "windows")]
    {
        assert!(summary.unrunnable_scripts.contains(&"macOS Cleanup".to_string()));
        assert!(summary.unrunnable_types.contains(&"zsh".to_string()));
        assert!(summary.unrunnable_types.contains(&"fish".to_string()));
    }

    #[cfg(target_os = "macos")]
    {
        assert!(summary.unrunnable_scripts.contains(&"Windows Deploy".to_string()));
        assert!(summary.unrunnable_types.contains(&"PowerShell".to_string()));
        assert!(summary.unrunnable_types.contains(&"fish".to_string()));
    }

    // Verify all 4 scripts remain stored verbatim in SQLite (never deleted or translated).
    let stored: Vec<(String, String, String)> = conn
        .prepare("SELECT id, script_type, script_content FROM automation_scripts ORDER BY sort_order ASC")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();

    assert_eq!(
        stored,
        vec![
            ("s-py".to_string(), "python".to_string(), "print('portable')".to_string()),
            ("s-win".to_string(), "powershell".to_string(), "Write-Host 'win'".to_string()),
            ("s-mac".to_string(), "zsh".to_string(), "echo 'mac'".to_string()),
            ("s-future".to_string(), "fish".to_string(), "echo 'future'".to_string()),
        ]
    );
}

#[test]
fn native_path_normalization_converts_local_files_preserves_urls_and_rejects_directories_as_links() {
    // Existing web and file URLs pass through trimmed without mangling.
    assert_eq!(
        normalize_target_path("link", "  https://example.com/docs?q=1  ").unwrap(),
        "https://example.com/docs?q=1"
    );
    assert_eq!(
        normalize_target_path("link", "file:///already/a/url.pdf").unwrap(),
        "file:///already/a/url.pdf"
    );

    // An existing directory passed as a link must be rejected with clear guidance,
    // while the same directory passed as a folder stays a native path.
    let existing_dir = std::env::temp_dir().to_string_lossy().to_string();
    assert!(
        normalize_target_path("link", &existing_dir).is_err(),
        "directories must not be silently turned into file:// links"
    );
    assert_eq!(
        normalize_target_path("folder", &existing_dir).unwrap(),
        existing_dir.trim()
    );

    #[cfg(target_os = "windows")]
    {
        assert!(platform::is_absolute_native_path(r"C:\Users\me\cv.pdf"));
        assert!(platform::is_absolute_native_path(r"\\nas\share\spec.pdf"));
        assert!(!platform::is_absolute_native_path("/Users/me/cv.pdf"));
        assert!(!platform::is_absolute_native_path("relative\\cv.pdf"));

        assert_eq!(
            normalize_target_path("link", r"C:\My Docs\draft #2.pdf").unwrap(),
            "file:///C:/My%20Docs/draft%20%232.pdf"
        );
        assert_eq!(
            normalize_target_path("link", r"\\nas\share\spec.pdf").unwrap(),
            "file://nas/share/spec.pdf"
        );
        // Folder resources stay native paths rather than file:// URLs.
        assert_eq!(
            normalize_target_path("folder", r"C:\Projects\orion").unwrap(),
            r"C:\Projects\orion"
        );
        // A macOS POSIX path is left untouched on Windows rather than turned into a broken file:// URL.
        assert_eq!(
            normalize_target_path("link", "/Users/me/cv.pdf").unwrap(),
            "/Users/me/cv.pdf"
        );
    }

    #[cfg(target_os = "macos")]
    {
        assert!(platform::is_absolute_native_path("/Users/me/cv.pdf"));
        assert!(!platform::is_absolute_native_path(r"C:\Users\me\cv.pdf"));
        assert!(!platform::is_absolute_native_path(r"\\nas\share\spec.pdf"));
        assert!(!platform::is_absolute_native_path("relative/cv.pdf"));

        assert_eq!(
            normalize_target_path("link", "/Users/me/My Docs/draft #2.pdf").unwrap(),
            "file:///Users/me/My%20Docs/draft%20%232.pdf"
        );
        // Folder resources stay native paths rather than file:// URLs.
        assert_eq!(
            normalize_target_path("folder", "/Users/me/projects/orion").unwrap(),
            "/Users/me/projects/orion"
        );
        // A Windows path is left untouched on macOS rather than turned into a broken file:// URL.
        assert_eq!(
            normalize_target_path("link", r"C:\Users\me\cv.pdf").unwrap(),
            r"C:\Users\me\cv.pdf"
        );
    }
}

#[test]
fn unavailable_preferred_browsers_remain_storable_and_fall_back_to_system_default() {
    for app in platform::PREFERRED_APPS {
        assert!(
            platform::ALL_PREFERRED_APPS.contains(app),
            "platform browser '{app}' must be in ALL_PREFERRED_APPS"
        );
        assert_eq!(
            platform::effective_browser(app),
            *app,
            "available browser '{app}' must launch in itself"
        );
    }

    assert_eq!(platform::effective_browser("default"), "default");
    assert_eq!(platform::effective_browser("nonexistent_browser"), "default");

    #[cfg(target_os = "windows")]
    {
        assert!(platform::ALL_PREFERRED_APPS.contains(&"safari"));
        assert!(!platform::PREFERRED_APPS.contains(&"safari"));
        assert_eq!(
            platform::effective_browser("safari"),
            "default",
            "Safari links imported onto Windows must fall back to system default"
        );
    }

    #[cfg(target_os = "macos")]
    {
        assert!(platform::PREFERRED_APPS.contains(&"safari"));
        assert_eq!(platform::effective_browser("safari"), "safari");
    }

    // Verify a resource preferring Safari imports verbatim on either platform so
    // round-tripping back to macOS keeps the original preference intact.
    let backup = serde_json::json!({
        "version": 2,
        "exportedAt": "2026-01-01 00:00:00",
        "workspaces": [
            {
                "id": "w1",
                "name": "Browsers",
                "color": null,
                "icon": null,
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00",
                "timerResetAt": 0
            }
        ],
        "resources": [
            {
                "id": "r-safari",
                "workspaceId": "w1",
                "type": "link",
                "title": "Apple Docs",
                "targetPath": "https://developer.apple.com",
                "preferredApp": "safari",
                "profileName": null,
                "sortOrder": 0,
                "createdAt": "2026-01-01 00:00:00"
            }
        ],
        "automationScripts": [],
        "timerLogs": [],
        "tasks": [],
        "workspaceEnvVars": []
    })
    .to_string();

    let mut conn = db::open_in_memory().unwrap();
    let summary = import_data_into_conn(&mut conn, backup, None)
        .expect("Safari preference must import cleanly on any platform");
    assert_eq!(summary.resources, 1);

    let stored_app: String = conn
        .query_row(
            "SELECT preferred_app FROM resources WHERE id = 'r-safari'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored_app, "safari");
}

#[test]
fn system_browser_is_storable_offered_and_offered_sets_stay_within_storable_set() {
    assert!(
        platform::ALL_PREFERRED_APPS.contains(&"system"),
        "'system' must be in ALL_PREFERRED_APPS"
    );
    assert!(
        platform::PREFERRED_APPS.contains(&"system"),
        "'system' must be in PREFERRED_APPS"
    );
    for app in platform::PREFERRED_APPS {
        assert!(
            platform::ALL_PREFERRED_APPS.contains(app),
            "offered browser '{app}' must be a subset of ALL_PREFERRED_APPS"
        );
    }

    let info = get_platform_info();
    assert!(info.browsers.contains(&"system".to_string()));
    assert!(info.browsers.contains(&"chrome".to_string()));
    assert!(info.browsers.contains(&"edge".to_string()));
    assert!(info.browsers.contains(&"firefox".to_string()));

    #[cfg(target_os = "macos")]
    assert!(info.browsers.contains(&"safari".to_string()));
    #[cfg(target_os = "windows")]
    assert!(!info.browsers.contains(&"safari".to_string()));
}
