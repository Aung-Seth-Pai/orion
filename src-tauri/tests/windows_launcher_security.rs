//! Security regression contract pinning expectation E8 (fix-bug):
//! - Default-browser URL launching on Windows uses Win32 ShellExecuteExW via the
//!   `open` crate (`shellexecute-on-windows`) instead of `cmd /C start`, so
//!   URLs with `&`, `|`, `^`, or `%` never undergo `cmd.exe` shell parsing.
//! - Windows IDE launching resolves `.exe` and `.cmd`/`.bat` shims via `PATH`
//!   and `PATHEXT` without ever falling back to unescaped `cmd /C` parsing of
//!   user commands or folder paths.

use std::fs;
use std::path::PathBuf;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn windows_platform_source_never_uses_cmd_start_or_unescaped_cmd_fallback_for_launchers() {
    let cargo_toml =
        fs::read_to_string(manifest_dir().join("Cargo.toml")).expect("read src-tauri/Cargo.toml");
    assert!(
        cargo_toml.contains("shellexecute-on-windows"),
        "Cargo.toml must declare the `open` crate with `shellexecute-on-windows` for Windows URL launches"
    );
    assert!(
        !cargo_toml.contains("\"insecure\""),
        "Cargo.toml must never enable the `open` crate's `insecure` cmd /c start feature"
    );

    let windows_rs = fs::read_to_string(manifest_dir().join("src/platform/windows.rs"))
        .expect("read src-tauri/src/platform/windows.rs");
    assert!(
        windows_rs.contains("open::that_detached"),
        "windows.rs open_url_default must launch URLs via open::that_detached (ShellExecuteExW)"
    );
    assert!(
        !windows_rs.contains(r#"args(["/C", "start""#),
        "windows.rs must not invoke `cmd /C start` for default-browser URLs"
    );
    assert!(
        !windows_rs.contains(r#"args(["/C", command_str, target_path])"#),
        "windows.rs must not fall back to unescaped `cmd /C <command_str> <target_path>` for IDEs"
    );
}

#[cfg(target_os = "windows")]
mod windows_e8 {
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::Duration;

    use orion_lib::platform::{
        self, build_ide_std_command, resolve_ide_launch_with_env, validate_default_url,
        IdeLaunchPlan, IDE_SHIM_CMD_ENV, IDE_SHIM_TARGET_ENV,
    };

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "orion_e8_{label}_{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn default_url_validation_accepts_query_and_shell_metacharacters_and_rejects_disallowed_schemes()
    {
        for valid in [
            "https://example.com/search?a=1&b=2",
            "https://example.com/search?a=1&b=2|c^d%20e",
            "http://localhost:3000/items?x=1&y=2&z=R&D",
            "file:///C:/Projects/R&D/notes%20(1).pdf",
            "  https://example.com/?a=1&b=2  ",
        ] {
            let validated = validate_default_url(valid)
                .unwrap_or_else(|e| panic!("expected valid URL '{valid}', got err: {e}"));
            assert_eq!(validated, valid.trim());
        }

        for invalid in [
            "",
            "   ",
            "calc.exe",
            r"C:\Windows\System32\calc.exe",
            "javascript:alert(1)",
            "cmd://foo",
            "https://example.com/?a=\"b\"",
            "https://example.com/?a=1\n&calc.exe",
            "https://example.com/?a=1\r&calc.exe",
            "https://example.com/?a=1\0",
        ] {
            assert!(
                validate_default_url(invalid).is_err(),
                "expected invalid URL '{invalid:?}' to be rejected"
            );
            assert!(
                platform::open_url_default(invalid).is_err(),
                "open_url_default must reject invalid URL '{invalid:?}' before calling OS launcher"
            );
        }
    }

    #[test]
    fn direct_exe_ide_launch_never_invokes_cmd_and_preserves_metacharacters_in_target_path() {
        let root = TempDirGuard::new("direct_exe");
        let bin_dir = root.path().join("R&D Tools");
        fs::create_dir_all(&bin_dir).expect("create bin dir");
        let exe_path = bin_dir.join("myide.exe");
        fs::write(&exe_path, b"placeholder").expect("write dummy exe");

        let target = r"C:\Projects\R&D & calc.exe | %TEMP% ^ caret";
        let path_env = std::env::join_paths([&bin_dir]).expect("join PATH");
        let pathext = OsStr::new(".COM;.EXE;.BAT;.CMD");

        // Resolve via PATH + PATHEXT.
        let plan_from_path =
            resolve_ide_launch_with_env("myide", target, Some(&path_env), Some(pathext))
                .expect("resolve .exe from PATH");
        assert_eq!(
            plan_from_path,
            IdeLaunchPlan::Direct {
                program: exe_path.clone(),
                target_path: target.to_string(),
            }
        );

        // Resolve via explicit path (with spaces and `&` in directory).
        let plan_explicit = resolve_ide_launch_with_env(
            exe_path.to_str().expect("utf-8 exe path"),
            target,
            None,
            Some(pathext),
        )
        .expect("resolve explicit .exe");
        assert_eq!(plan_explicit, plan_from_path);

        let cmd = build_ide_std_command(&plan_from_path);
        assert_eq!(cmd.get_program(), exe_path.as_os_str());
        assert!(
            !cmd.get_program()
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("cmd.exe"),
            "direct .exe IDE launch must never invoke cmd.exe"
        );
        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(args, vec![OsStr::new(target)]);
    }

    #[test]
    fn cmd_shim_ide_launch_isolates_shim_and_target_in_env_vars_without_interpolating_into_cmd_line(
    ) {
        let root = TempDirGuard::new("shim_plan");
        let bin_dir = root.path().join("VS Code & Shims");
        fs::create_dir_all(&bin_dir).expect("create shim dir");
        let shim_path = bin_dir.join("code.cmd");
        fs::write(&shim_path, b"@echo off\r\n").expect("write dummy shim");

        let target = r"C:\Projects\R&D & calc.exe | %TEMP% ^ foo";
        let path_env = std::env::join_paths([&bin_dir]).expect("join PATH");
        let pathext = OsStr::new(".COM;.EXE;.BAT;.CMD");

        let plan = resolve_ide_launch_with_env("code", target, Some(&path_env), Some(pathext))
            .expect("resolve code.cmd via PATHEXT");
        assert_eq!(
            plan,
            IdeLaunchPlan::BatchShim {
                shim: shim_path.clone(),
                target_path: target.to_string(),
            }
        );

        let cmd = build_ide_std_command(&plan);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "/D".to_string(),
                "/V:OFF".to_string(),
                "/S".to_string(),
                "/C".to_string(),
                format!("\"\"%{IDE_SHIM_CMD_ENV}%\" \"%{IDE_SHIM_TARGET_ENV}%\"\""),
            ],
            "cmd.exe arguments must disable AutoRun (/D) and delayed expansion (/V:OFF) and use only the fixed quoted env-var template"
        );
        for arg in &args {
            assert!(
                !arg.contains("R&D") && !arg.contains("calc.exe") && !arg.contains("code.cmd"),
                "user shim or folder path must never be interpolated into cmd.exe args: {arg}"
            );
        }

        let env_map: Vec<(OsString, Option<OsString>)> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_os_string(), v.map(OsStr::to_os_string)))
            .collect();
        assert!(
            env_map.iter().any(|(k, v)| {
                k == OsStr::new(IDE_SHIM_CMD_ENV) && v.as_deref() == Some(shim_path.as_os_str())
            }),
            "ORION_IDE_CMD env var must carry the resolved shim path verbatim"
        );
        assert!(
            env_map.iter().any(|(k, v)| {
                k == OsStr::new(IDE_SHIM_TARGET_ENV) && v.as_deref() == Some(OsStr::new(target))
            }),
            "ORION_IDE_TARGET env var must carry the target folder path verbatim"
        );
    }

    #[test]
    fn cmd_shim_execution_handles_ampersand_pipe_caret_percent_and_spaces_without_command_injection(
    ) {
        let root = TempDirGuard::new("R&D shim exec");
        let bin_dir = root.path().join("bin & tools");
        fs::create_dir_all(&bin_dir).expect("create bin dir");

        let helper_ps1 = bin_dir.join("capture.ps1");
        fs::write(
            &helper_ps1,
            "[System.IO.File]::WriteAllText($env:ORION_E8_OUT, $args[0])\r\n",
        )
        .expect("write capture.ps1");

        // Modeled on VS Code's real `code.cmd`, which forwards `%*` to a child binary.
        let shim_path = bin_dir.join("fake_code.cmd");
        fs::write(
            &shim_path,
            "@echo off\r\npowershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"%~dp0capture.ps1\" %*\r\n",
        )
        .expect("write fake_code.cmd");

        let out_file = root.path().join("captured_arg.txt");
        let sentinel = root.path().join("pwned.txt");
        let hostile_target = format!(
            r"{}\R&D Folder & echo PWNED > {} | %TEMP% !TEMP! ^ caret",
            root.path().display(),
            sentinel.display()
        );

        let path_env = std::env::join_paths([&bin_dir]).expect("join PATH");
        let plan = resolve_ide_launch_with_env(
            "fake_code",
            &hostile_target,
            Some(&path_env),
            Some(OsStr::new(".COM;.EXE;.BAT;.CMD")),
        )
        .expect("resolve fake_code.cmd");

        let mut cmd = build_ide_std_command(&plan);
        cmd.env("ORION_E8_OUT", &out_file);

        let output = cmd.output().expect("execute fake_code.cmd via safe launcher");
        assert!(
            output.status.success(),
            "fake_code.cmd failed: status={:?}, stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !sentinel.exists(),
            "shell metacharacters (`&`, `>`, `|`, `^`, `%`) must never execute injected commands"
        );

        let captured = fs::read_to_string(&out_file).expect("read captured argument");
        assert_eq!(
            captured, hostile_target,
            "the .cmd shim must receive the exact target path verbatim without truncation or %VAR% expansion"
        );
    }

    #[test]
    fn spawn_ide_rejects_shell_injected_command_without_executing_cmd_fallback() {
        let root = TempDirGuard::new("red_inject");
        let sentinel = root.path().join("pwned.txt");
        let injected_cmd = format!(
            "nonexistent_orion_ide_cmd & echo PWNED > \"{}\"",
            sentinel.display()
        );

        let result = platform::spawn_ide(&injected_cmd, r"C:\Projects\R&D");

        // Give any asynchronously spawned cmd.exe child a moment so a vulnerable
        // fallback would be caught reliably.
        thread::sleep(Duration::from_millis(250));

        assert!(
            result.is_err(),
            "shell-injected IDE command must be rejected instead of falling back to cmd /C"
        );
        assert!(
            !sentinel.exists(),
            "cmd.exe fallback must never execute injected commands after `&`"
        );
    }

    #[test]
    fn ide_launch_rejects_missing_commands_and_invalid_control_or_quote_characters() {
        let root = TempDirGuard::new("invalid_inputs");
        let exe_path = root.path().join("code.exe");
        fs::write(&exe_path, b"placeholder").expect("write dummy exe");
        let path_env = std::env::join_paths([root.path()]).expect("join PATH");
        let pathext = OsStr::new(".EXE;.CMD");

        for bad_cmd in [
            "",
            "   ",
            "code\" & calc.exe",
            "code\ncalc.exe",
            "code\rcalc.exe",
            "code\0calc",
            "code & calc.exe",
            "missing_ide_binary_xyz",
        ] {
            assert!(
                resolve_ide_launch_with_env(
                    bad_cmd,
                    r"C:\Projects\R&D",
                    Some(&path_env),
                    Some(pathext),
                )
                .is_err(),
                "expected invalid/missing IDE command '{bad_cmd:?}' to be rejected"
            );
        }

        for bad_target in [
            "",
            "   ",
            "C:\\Projects\\R&D\" & calc.exe",
            "C:\\Projects\\R&D\ncalc.exe",
            "C:\\Projects\\R&D\rcalc.exe",
            "C:\\Projects\\R&D\0",
        ] {
            assert!(
                resolve_ide_launch_with_env("code", bad_target, Some(&path_env), Some(pathext))
                    .is_err(),
                "expected invalid target path '{bad_target:?}' to be rejected"
            );
        }
    }

    #[test]
    fn pathext_resolution_respects_path_and_pathext_precedence_and_skips_directories() {
        let root = TempDirGuard::new("pathext_order");
        let dir1 = root.path().join("dir1");
        let dir2 = root.path().join("dir2");
        fs::create_dir_all(&dir1).expect("create dir1");
        fs::create_dir_all(&dir2).expect("create dir2");

        // 1. Directory matching `tool.exe` in dir1 must be skipped in favor of file in dir2.
        fs::create_dir_all(dir1.join("tool.exe")).expect("create decoy dir tool.exe");
        let dir2_cmd = dir2.join("tool.cmd");
        fs::write(&dir2_cmd, b"@echo off\r\n").expect("write tool.cmd");

        let path_env = std::env::join_paths([&dir1, &dir2]).expect("join PATH");
        let pathext = OsStr::new(".COM;.EXE;.BAT;.CMD");

        let plan = resolve_ide_launch_with_env("tool", r"C:\Projects\R&D", Some(&path_env), Some(pathext))
            .expect("skip decoy dir and resolve tool.cmd");
        assert_eq!(
            plan,
            IdeLaunchPlan::BatchShim {
                shim: dir2_cmd,
                target_path: r"C:\Projects\R&D".to_string(),
            }
        );

        // 2. When the same dir has both `.exe` and `.cmd`, PATHEXT order picks `.exe`.
        let dir1_exe = dir1.join("dual.exe");
        let dir1_cmd = dir1.join("dual.cmd");
        fs::write(&dir1_exe, b"exe").expect("write dual.exe");
        fs::write(&dir1_cmd, b"@echo off\r\n").expect("write dual.cmd");

        let plan_dual =
            resolve_ide_launch_with_env("dual", r"C:\Projects\R&D", Some(&path_env), Some(pathext))
                .expect("resolve dual.exe");
        assert_eq!(
            plan_dual,
            IdeLaunchPlan::Direct {
                program: dir1_exe,
                target_path: r"C:\Projects\R&D".to_string(),
            }
        );

        // 3. Explicit `.bat` extension resolves as BatchShim.
        let dir1_bat = dir1.join("legacy.bat");
        fs::write(&dir1_bat, b"@echo off\r\n").expect("write legacy.bat");
        let plan_bat = resolve_ide_launch_with_env(
            "legacy.bat",
            r"C:\Projects\R&D",
            Some(&path_env),
            Some(pathext),
        )
        .expect("resolve legacy.bat");
        assert_eq!(
            plan_bat,
            IdeLaunchPlan::BatchShim {
                shim: dir1_bat,
                target_path: r"C:\Projects\R&D".to_string(),
            }
        );

        // 4. Explicit path without extension (`...\bin\code`) alongside an
        //    extensionless POSIX `code` shim (like VS Code's real bin/ layout)
        //    must resolve `code.cmd` via PATHEXT rather than the POSIX script.
        let vscode_bin = root.path().join("VS Code").join("bin");
        fs::create_dir_all(&vscode_bin).expect("create vscode bin dir");
        let posix_shim = vscode_bin.join("code");
        let win_shim = vscode_bin.join("code.cmd");
        fs::write(&posix_shim, b"#!/usr/bin/env sh\n").expect("write extensionless posix shim");
        fs::write(&win_shim, b"@echo off\r\n").expect("write code.cmd");

        let plan_explicit_shim = resolve_ide_launch_with_env(
            posix_shim.to_str().expect("utf-8 explicit shim path"),
            r"C:\Projects\R&D",
            None,
            Some(pathext),
        )
        .expect("resolve explicit extensionless path to code.cmd");
        assert_eq!(
            plan_explicit_shim,
            IdeLaunchPlan::BatchShim {
                shim: win_shim,
                target_path: r"C:\Projects\R&D".to_string(),
            }
        );
    }
}
