// Public so `commands` and `db` can reach the embedding surface and the vector
// width they build the index around.
pub mod ai;
mod alert;
/// Pure browser resolution hierarchy for link resources, kept free of DB and
/// Tauri types so every cell of the matrix is unit-testable on any host.
pub mod browser_resolver;
pub mod commands;
/// Password-based encryption for the backup file, kept free of database and
/// Tauri types so the whole format is reachable from a unit test.
pub mod crypto;
pub mod db;
pub mod models;
/// Optional workspace module registry, query helpers, and upgrade-safe defaults.
pub mod modules;
/// Pure path portability rules for `.orionpack` export and cross-OS unlinked
/// resource detection.
pub mod path_portability;
/// Workspace pack (`.orionpack`) serialization and safety rules.
pub mod pack_codec;
/// Pure additive import planner and atomic SQLite apply for workspace packs.
pub mod import_planner;
/// Pure pre-export secret scanner for workspace automation scripts.
pub mod secret_scanner;
/// Every OS-specific behaviour in the app. See `platform/mod.rs` for the rule
/// the rest of the crate follows: no other module's production code carries a
/// `cfg(target_os)`.
pub mod platform;
mod tray;


use commands::{
    create_resource, create_script, create_task, create_workspace, delete_env_var, delete_resource,
    delete_script, delete_task, delete_workspace, execute_script, export_all_data,
    export_backup_to_file, export_pack_to_file, find_resource_by_target, get_ai_status,
    get_env_vars, get_resources, get_scripts, get_settings, get_tasks,
    get_all_workspace_times, get_platform_info, get_workspace_time, get_workspaces, import_data,
    import_workspace_pack, inspect_backup, launch_resource, link_resource_local_path,
    log_timer_session,
    notify_timer_complete, open_log_folder, preview_workspace_pack, reindex_all, reorder_resources,
    reorder_scripts,
    remove_ai_model, reorder_workspaces, reset_workspace_time, scan_pack_export, search_all,
    set_spotlight_shortcut,
    suggest_resources,
    set_env_var, toggle_autostart, update_resource, update_script, update_setting,
    update_task_status, update_workspace,
};
use alert::{get_pending_alert, hide_timer_alert, show_timer_alert, PendingAlert};
use db::Db;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};
use tray::{hide_spotlight, show_main};

/// One-time migration: the app used the `com.orion.cockpit` identifier
/// before Milestone 7. Copy the SQLite database into the new identifier's
/// data directory so existing users keep their workspaces.
fn migrate_legacy_database(app: &AppHandle) {
    use std::fs;

    let Ok(new_dir) = app.path().app_data_dir() else {
        return;
    };
    if new_dir.join("data.db").exists() {
        return;
    }

    let Some(legacy_dir) = platform::legacy_data_dir() else {
        return;
    };

    if !legacy_dir.join("data.db").exists() {
        return;
    }

    if fs::create_dir_all(&new_dir).is_err() {
        return;
    }

    for suffix in ["data.db", "data.db-wal", "data.db-shm"] {
        let from = legacy_dir.join(suffix);
        let to = new_dir.join(suffix);
        if from.exists() && fs::copy(&from, &to).is_ok() {
            log::info!("Migrated {} from legacy data directory", suffix);
        }
    }
}

/// Shrinks the main window until it fits the monitor it is actually on.
///
/// The configured 1200x800 is a *logical* size, so on a scaled display it can
/// exceed the usable screen: on a 1280x800-logical panel at 150% the work area
/// is only 1280x752 logical, leaving the window 48px taller than the space it
/// has and — because it is centred — clipped at both top and bottom.
///
/// Everything here is in physical pixels, which is what both `work_area` and
/// `outer_size` report, so no scale-factor arithmetic is needed.
///
/// A window that already fits is left completely alone, position included.
/// That matters now that `tauri-plugin-window-state` restores the size and
/// position from last run: this must correct a saved geometry that no longer
/// fits (a size saved on a large monitor, then opened on the laptop panel)
/// without overriding one the user deliberately chose.
fn fit_main_window_to_screen(app: &AppHandle) {
    use tauri::PhysicalSize;

    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    // `current_monitor` is None when the window sits outside every monitor,
    // which is exactly the stranded case worth rescuing — fall back to the
    // primary screen and re-centre onto it.
    let monitor = match window.current_monitor() {
        Ok(Some(monitor)) => Some(monitor),
        _ => window.primary_monitor().ok().flatten(),
    };
    let Some(monitor) = monitor else {
        log::warn!("No monitor reported; leaving the window size alone");
        return;
    };

    let work = monitor.work_area();
    let Ok(current) = window.outer_size() else {
        return;
    };

    if current.width <= work.size.width && current.height <= work.size.height {
        return;
    }

    // A little breathing room so the window does not sit flush against the
    // taskbar or screen edge when it has to be shrunk.
    const FILL: f64 = 0.94;
    let max_width = (f64::from(work.size.width) * FILL) as u32;
    let max_height = (f64::from(work.size.height) * FILL) as u32;

    let fitted = PhysicalSize::new(
        current.width.min(max_width),
        current.height.min(max_height),
    );

    log::info!(
        "Main window {}x{} did not fit the {}x{} work area; resizing to {}x{}",
        current.width,
        current.height,
        work.size.width,
        work.size.height,
        fitted.width,
        fitted.height
    );

    if let Err(e) = window.set_size(fitted) {
        log::warn!("Failed to resize the main window: {e}");
        return;
    }
    // Only after a resize: a window that fitted keeps its remembered position.
    if let Err(e) = window.center() {
        log::warn!("Failed to centre the main window: {e}");
    }
}

pub fn run() {
    tauri::Builder::default()
        // MUST be the first registered plugin: a second launch is dropped
        // immediately and the primary instance surfaces its main window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log::info!("Second instance launched — focusing primary instead");
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.unminimize();
                let _ = main.show();
                let _ = main.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .rotation_strategy(RotationStrategy::KeepSome(3))
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir {
                        file_name: Some("orion".into()),
                    }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Remembers the main window's size and position between runs.
        //
        // Only the main window. The other two are frameless helpers that
        // position themselves on every show, so saved geometry would fight
        // that — and, worse, the plugin also restores VISIBLE, which overrode
        // `"visible": false` and left the empty alert window sitting on screen
        // at startup with no way for the user to make sense of it.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&["spotlight", "alert"])
                .build(),
        )
        .plugin(tray::init_global_shortcut())
        .setup(|app| {
            migrate_legacy_database(app.handle());
            let database = Db::initialize(app.handle())?;
            // Read before `manage` takes ownership: the shortcut has to be
            // registered from the stored value rather than a compile-time
            // constant, since Settings can change it.
            let shortcut = {
                let guard = database
                    .0
                    .lock()
                    .map_err(|_| "database mutex poisoned".to_string())?;
                commands::stored_spotlight_shortcut(&guard)
            };
            app.manage(database);
            app.manage(PendingAlert::default());
            app.manage(commands::BrowserFallbackTracker::default());

            // Windows are created HERE, by hand, rather than by Tauri before
            // this hook runs.
            //
            // Tauri's own setup builds every window declared in the config and
            // only then calls this closure, so on a fresh install the main
            // window's webview was up and invoking `get_workspaces` while
            // `Db::initialize` was still creating the database, running the
            // migrations and building the vec_items table — and the command
            // failed with "state not managed for field `db`". An existing
            // install never showed it because the migrations are a no-op and
            // Rust won the race. Every window is `"create": false` in the
            // config so that nothing can call a command before the line above.
            let window_configs = app.config().app.windows.clone();
            for window_config in &window_configs {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window_config)?.build()?;
            }
            log::info!(
                "Database ready and state managed; {} windows created",
                window_configs.len()
            );

            tray::setup_tray(app.handle())?;

            // Independently of the denylist above: the alert window must never
            // be on screen until something raises it, and this is cheap
            // insurance against any future plugin restoring it again.
            if let Some(alert_window) = app.get_webview_window("alert") {
                let _ = alert_window.hide();
            }

            // A stored accelerator can become unregistrable between runs if
            // another application claims it, so fall back rather than start with
            // no way to open Spotlight at all.
            if let Err(e) = tray::apply_spotlight_shortcut(app.handle(), &shortcut) {
                // Only worth retrying with something different. When the stored
                // accelerator IS the default, re-registering it is a guaranteed
                // second failure, and logging that as an error made a normal
                // situation — another app owning the combination — look broken.
                if shortcut == tray::DEFAULT_SPOTLIGHT_SHORTCUT {
                    log::warn!("{e} Spotlight has no shortcut; set another in Settings.");
                } else {
                    log::warn!("{e} — falling back to {}", tray::DEFAULT_SPOTLIGHT_SHORTCUT);
                    if let Err(fallback) = tray::apply_spotlight_shortcut(
                        app.handle(),
                        tray::DEFAULT_SPOTLIGHT_SHORTCUT,
                    ) {
                        log::warn!(
                            "{fallback} Spotlight has no shortcut; set another in Settings."
                        );
                    }
                }
            }
            // After the window-state plugin has restored last run's geometry,
            // so a saved size that no longer fits gets corrected.
            fit_main_window_to_screen(app.handle());
            log::info!("Orion started (v{})", app.package_info().version);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window hides it to the tray instead of exiting.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                    log::info!("Main window hidden to tray");
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_workspaces,
            create_workspace,
            update_workspace,
            delete_workspace,
            get_resources,
            create_resource,
            update_resource,
            delete_resource,
            launch_resource,
            link_resource_local_path,
            get_scripts,
            create_script,
            update_script,
            delete_script,
            execute_script,
            log_timer_session,
            get_all_workspace_times,
            get_workspace_time,
            reset_workspace_time,
            notify_timer_complete,
            search_all,
            show_main,
            hide_spotlight,
            get_settings,
            update_setting,
            export_all_data,
            export_backup_to_file,
            export_pack_to_file,
            scan_pack_export,
            preview_workspace_pack,
            import_workspace_pack,
            import_data,
            inspect_backup,
            get_platform_info,
            get_tasks,
            create_task,
            update_task_status,
            delete_task,
            get_env_vars,
            set_env_var,
            delete_env_var,
            toggle_autostart,
            open_log_folder,
            get_ai_status,
            reindex_all,
            show_timer_alert,
            hide_timer_alert,
            get_pending_alert,
            reorder_workspaces,
            reorder_resources,
            reorder_scripts,
            set_spotlight_shortcut,
            suggest_resources,
            find_resource_by_target,
            remove_ai_model
        ])
        .build(tauri::generate_context!())
        .expect("error while building orion")
        // Built and then run, rather than `.run(context)`, so there is a place
        // to handle run-loop events. macOS needs one: a Dock click arrives here
        // and nowhere else.
        .run(|app, event| platform::handle_run_event(app, &event));
}
