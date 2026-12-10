//! Windows implementation of the platform surface.

use std::ffi::OsStr;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};

use tokio::process::Command;

use super::{percent_encode_path, resolve_browser_exe, BrowserLaunchError};

pub const OS: &str = "windows";

/// Hides the console window a spawned interpreter would otherwise flash up.
/// Without it every script run blinks a black rectangle on screen.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const RUNNABLE_SCRIPT_TYPES: &[&str] = &["powershell", "cmd", "wsl_bash", "python", "node"];

pub const PREFERRED_APPS: &[&str] = &["default", "system", "chrome", "edge", "firefox"];

pub const TERMINAL_LABEL: &str = "Windows Terminal";
pub const FILE_MANAGER_LABEL: &str = "Explorer";
pub const PATH_SEPARATOR: &str = "\\";

/// Windows parks its own notifications in the bottom-right, above the taskbar.
pub const ALERT_AT_TOP: bool = false;

/// Nothing in Windows claims Ctrl+Shift+O, so the mnemonic default stands.
/// macOS cannot use it -- see the note on the macOS constant.
pub const DEFAULT_SPOTLIGHT_SHORTCUT: &str = "CmdOrCtrl+Shift+O";

/// Applied to every child process Orion spawns.
///
/// One hook rather than a flag at each call site, because the two platforms
/// need different things here and the call sites should not have to know which:
/// Windows needs the console window suppressed, macOS needs the PATH repaired.
pub fn prepare_child(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    // explorer.exe deliberately gets no prepare_child: it is a GUI process with
    // no console to hide, and it returns a non-zero exit code even on success.
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to launch Explorer: {e}"))
}

pub fn open_terminal_at(path: &str) -> Result<(), String> {
    Command::new("wt")
        .args(["-d", path])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to open terminal here (is Windows Terminal installed?): {e}"))
}

/// Validates a URL before passing it to the Windows default handler.
///
/// Restricting to `http://`, `https://`, and `file://` ensures Win32
/// `ShellExecuteExW` only launches web links or local file URLs and can never
/// be tricked into running a local binary or script if called directly. Shell
/// metacharacters (`&`, `|`, `^`, `%`) are allowed because `cmd.exe` is never
/// invoked.
pub fn validate_default_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Refusing to open an empty URL".into());
    }
    if trimmed.contains(['"', '\0', '\r', '\n']) {
        return Err("Refusing to open URL containing invalid characters".into());
    }
    if !(trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://"))
    {
        return Err(
            "Refusing to open URL: only http://, https://, and file:// URLs are allowed".into(),
        );
    }
    Ok(trimmed)
}

pub fn open_url_default(url: &str) -> Result<(), String> {
    let url = validate_default_url(url)?;
    // `open::that_detached` with the `shellexecute-on-windows` feature calls
    // Win32 `ShellExecuteExW` directly, bypassing `cmd.exe` completely so `&`,
    // `|`, `^`, and `%` in query strings or paths are never parsed as shell
    // operators.
    open::that_detached(url)
        .map_err(|e| format!("failed to open URL in default browser: {e}"))
}

fn chrome_exe() -> Result<PathBuf, BrowserLaunchError> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    resolve_browser_exe(
        &[
            PathBuf::from("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
            PathBuf::from("C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe"),
            PathBuf::from(local).join("Google\\Chrome\\Application\\chrome.exe"),
        ],
        "Chrome",
    )
}

fn edge_exe() -> Result<PathBuf, BrowserLaunchError> {
    resolve_browser_exe(
        &[
            PathBuf::from("C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"),
            PathBuf::from("C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe"),
        ],
        "Microsoft Edge",
    )
}

fn firefox_exe() -> Result<PathBuf, BrowserLaunchError> {
    resolve_browser_exe(
        &[
            PathBuf::from("C:\\Program Files\\Mozilla Firefox\\firefox.exe"),
            PathBuf::from("C:\\Program Files (x86)\\Mozilla Firefox\\firefox.exe"),
        ],
        "Firefox",
    )
}

/// Opens `url` in a specific browser, honouring `profile` where the browser
/// supports it. `app` has already been validated against [`PREFERRED_APPS`].
pub fn open_url_in(
    app: &str,
    url: &str,
    profile: Option<&str>,
) -> Result<(), BrowserLaunchError> {
    let (exe, display) = match app {
        "chrome" => (chrome_exe()?, "Chrome"),
        "edge" => (edge_exe()?, "Edge"),
        "firefox" => (firefox_exe()?, "Firefox"),
        other => {
            return Err(BrowserLaunchError::Failed(format!(
                "Unknown preferred app '{other}'"
            )))
        }
    };

    let mut command = Command::new(exe);
    if let Some(profile) = profile {
        if app == "firefox" {
            command.args(["-P", profile]);
        } else {
            command.arg(format!("--profile-directory={profile}"));
        }
    }
    command.arg(url).spawn().map(|_| ()).map_err(|e| {
        let msg = format!("failed to launch {display}: {e}");
        if e.kind() == std::io::ErrorKind::NotFound {
            BrowserLaunchError::NotFound(msg)
        } else {
            BrowserLaunchError::Failed(msg)
        }
    })
}

/// Environment variables used to pass a resolved `.cmd`/`.bat` IDE shim and its
/// target folder path into `cmd.exe` without ever interpolating untrusted paths
/// into the `cmd.exe` command line.
pub const IDE_SHIM_CMD_ENV: &str = "ORION_IDE_CMD";
pub const IDE_SHIM_TARGET_ENV: &str = "ORION_IDE_TARGET";

const DEFAULT_PATHEXT: &[&str] = &[".com", ".exe", ".bat", ".cmd"];
const SUPPORTED_IDE_EXTS: &[&str] = &[".com", ".exe", ".bat", ".cmd"];

/// Resolved launch plan for a Windows IDE command.
///
/// Exposed so security regression tests can verify the resolved executable and
/// constructed [`std::process::Command`] without spawning an interactive IDE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdeLaunchPlan {
    /// Direct `CreateProcessW` launch of a native binary (`.exe`/`.com`) with
    /// no shell interpreter involved.
    Direct {
        program: PathBuf,
        target_path: String,
    },
    /// `.cmd`/`.bat` shim launch via `cmd.exe /D /V:OFF /S /C` using
    /// environment variables inside double quotes so `&`, `|`, `^`, `%`, `!`,
    /// and spaces in the shim path or folder path are never parsed as shell
    /// operators or expanded variables.
    BatchShim {
        shim: PathBuf,
        target_path: String,
    },
}

fn parse_pathext(pathext_env: Option<&OsStr>) -> Vec<String> {
    let mut exts = Vec::new();
    if let Some(raw) = pathext_env.and_then(OsStr::to_str) {
        for part in raw.split(';') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let normalized = if trimmed.starts_with('.') {
                trimmed.to_ascii_lowercase()
            } else {
                format!(".{}", trimmed.to_ascii_lowercase())
            };
            if SUPPORTED_IDE_EXTS
                .iter()
                .any(|allowed| normalized.eq_ignore_ascii_case(allowed))
                && !exts
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(&normalized))
            {
                exts.push(normalized);
            }
        }
    }
    if exts.is_empty() {
        DEFAULT_PATHEXT.iter().map(|s| (*s).to_string()).collect()
    } else {
        exts
    }
}

fn is_batch_script(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    // Windows strips trailing dots and spaces when matching batch extensions,
    // so trim them before inspecting the extension.
    let trimmed = file_name.trim_end_matches(['.', ' ']);
    Path::new(trimmed)
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

fn has_explicit_path_prefix(command_str: &str) -> bool {
    let bytes = command_str.as_bytes();
    let has_drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    has_drive || command_str.contains('\\') || command_str.contains('/')
}

fn resolve_in_dir(dir: &Path, command_str: &str, exts: &[String]) -> Option<PathBuf> {
    if Path::new(command_str).extension().is_some() {
        let exact = dir.join(command_str);
        if exact.is_file() {
            return Some(exact);
        }
    }
    for ext in exts {
        let candidate = dir.join(format!("{command_str}{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn resolve_explicit_path(command_str: &str, exts: &[String]) -> Option<PathBuf> {
    if Path::new(command_str).extension().is_some() {
        let exact = PathBuf::from(command_str);
        if exact.is_file() {
            return Some(exact);
        }
    }
    for ext in exts {
        let candidate = PathBuf::from(format!("{command_str}{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn system_cmd_exe() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = PathBuf::from(root).join("System32").join("cmd.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("cmd.exe")
}

/// Resolves a configured Windows IDE command against an explicit path or the
/// provided `PATH` / `PATHEXT` values without ever falling back to `cmd /C`.
pub fn resolve_ide_launch_with_env(
    command_str: &str,
    target_path: &str,
    path_env: Option<&OsStr>,
    pathext_env: Option<&OsStr>,
) -> Result<IdeLaunchPlan, String> {
    let trimmed_cmd = command_str.trim();
    if trimmed_cmd.is_empty() {
        return Err("IDE command cannot be empty".into());
    }
    if trimmed_cmd.contains(['"', '\0', '\r', '\n']) {
        return Err("IDE command contains invalid characters".into());
    }
    if target_path.trim().is_empty() {
        return Err("Target path cannot be empty".into());
    }
    if target_path.contains(['"', '\0', '\r', '\n']) {
        return Err("Target path contains invalid characters".into());
    }

    let exts = parse_pathext(pathext_env);
    let resolved = if has_explicit_path_prefix(trimmed_cmd) {
        resolve_explicit_path(trimmed_cmd, &exts)
    } else {
        path_env.and_then(|paths| {
            std::env::split_paths(paths).find_map(|dir| resolve_in_dir(&dir, trimmed_cmd, &exts))
        })
    };

    let Some(program) = resolved else {
        return Err(format!(
            "IDE command '{trimmed_cmd}' was not found on PATH or at the configured path"
        ));
    };

    if is_batch_script(&program) {
        Ok(IdeLaunchPlan::BatchShim {
            shim: program,
            target_path: target_path.to_string(),
        })
    } else {
        Ok(IdeLaunchPlan::Direct {
            program,
            target_path: target_path.to_string(),
        })
    }
}

/// Builds the [`std::process::Command`] corresponding to a resolved Windows
/// [`IdeLaunchPlan`].
pub fn build_ide_std_command(plan: &IdeLaunchPlan) -> std::process::Command {
    match plan {
        IdeLaunchPlan::Direct {
            program,
            target_path,
        } => {
            let mut command = std::process::Command::new(program);
            command.arg(target_path);
            command
        }
        IdeLaunchPlan::BatchShim { shim, target_path } => {
            // `/D` disables AutoRun registry commands, `/V:OFF` disables
            // delayed `!VAR!` expansion (even if enabled in the registry), and
            // `/S` unconditionally strips only the outermost quotes around the
            // fixed template `"%ORION_IDE_CMD%" "%ORION_IDE_TARGET%"`. Because
            // `cmd.exe` expands each `%VAR%` once inside double quotes and both
            // inputs forbid `"`, `\r`, `\n`, and `\0`, metacharacters (`&`,
            // `|`, `^`, `%`, `!`, spaces) are never interpreted as command
            // separators or nested variable expansions.
            let cmd_line = format!("\"\"%{IDE_SHIM_CMD_ENV}%\" \"%{IDE_SHIM_TARGET_ENV}%\"\"");
            let mut command = std::process::Command::new(system_cmd_exe());
            command
                .arg("/D")
                .arg("/V:OFF")
                .arg("/S")
                .arg("/C")
                .raw_arg(cmd_line)
                .env(IDE_SHIM_CMD_ENV, shim)
                .env(IDE_SHIM_TARGET_ENV, target_path)
                .creation_flags(CREATE_NO_WINDOW);
            command
        }
    }
}

/// Spawns the user-configured IDE command against a path.
///
/// Resolves `.exe` binaries and `PATHEXT`/`.cmd` shims (such as VS Code's
/// `code.cmd`) upfront instead of falling back to unescaped `cmd /C`, keeping
/// folder paths containing `&`, `|`, `^`, `%`, and spaces immune to shell
/// parsing.
pub fn spawn_ide(command_str: &str, target_path: &str) -> Result<(), String> {
    let path_env = std::env::var_os("PATH");
    let pathext_env = std::env::var_os("PATHEXT");
    let plan = resolve_ide_launch_with_env(
        command_str,
        target_path,
        path_env.as_deref(),
        pathext_env.as_deref(),
    )?;
    build_ide_std_command(&plan)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to launch IDE '{command_str}': {e}"))
}

/// The extension the temporary script file needs for its interpreter to accept
/// it. `cmd.exe` in particular refuses anything that is not `.bat` or `.cmd`.
pub fn script_extension(script_type: &str) -> &'static str {
    match script_type {
        "powershell" => "ps1",
        "cmd" => "bat",
        "python" => "py",
        "node" => "js",
        _ => "sh",
    }
}

fn windows_to_wsl_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        format!("/mnt/{drive}{}", &text[2..])
    } else {
        text
    }
}

/// Builds the interpreter invocation for a script Orion has already confirmed
/// it can run on this platform.
pub fn interpreter(
    script_type: &str,
    temp_path: &Path,
    custom_python: Option<&str>,
    custom_node: Option<&str>,
) -> Command {
    let mut command = match script_type {
        "powershell" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-ExecutionPolicy", "Bypass", "-File"])
                .arg(temp_path);
            c
        }
        "cmd" => {
            let mut c = Command::new("cmd.exe");
            c.arg("/C").arg(temp_path);
            c
        }
        "python" => {
            let python_exe = custom_python.unwrap_or("python.exe");
            log::info!("Using Python interpreter: {python_exe}");
            let mut c = Command::new(python_exe);
            c.arg(temp_path);
            c
        }
        "node" => {
            let node_exe = custom_node.unwrap_or("node.exe");
            log::info!("Using Node.js interpreter: {node_exe}");
            let mut c = Command::new(node_exe);
            c.arg(temp_path);
            c
        }
        "wsl_bash" => {
            let wsl_path = windows_to_wsl_path(temp_path);
            let mut c = Command::new("wsl.exe");
            c.args(["--exec", "bash", &wsl_path]);
            c
        }
        other => unreachable!("script type '{other}' should have been validated"),
    };
    prepare_child(&mut command);
    command
}

/// Extra environment a script's interpreter needs on this platform.
///
/// `wsl.exe` does not forward custom environment variables into the Linux guest
/// unless they are listed in WSLENV. The `/u` flag marks each variable as "pass
/// from Windows into WSL only".
pub fn extra_script_env(script_type: &str, names: &[&str]) -> Vec<(String, String)> {
    if script_type != "wsl_bash" || names.is_empty() {
        return Vec::new();
    }
    let ours = names
        .iter()
        .map(|key| format!("{key}/u"))
        .collect::<Vec<_>>()
        .join(":");
    let value = match std::env::var("WSLENV") {
        // Never clobber a pre-existing WSLENV the user relies on.
        Ok(existing) if !existing.trim().is_empty() => format!("{ours}:{existing}"),
        _ => ours,
    };
    vec![("WSLENV".to_string(), value)]
}

/// True for an absolute native path: a drive-letter path (`C:\...` or `C:/...`)
/// or a UNC share (`\\server\share`). Relative paths are deliberately excluded —
/// they have no meaning without a working directory, and accepting them would
/// turn a typo into a silently broken resource.
pub fn is_absolute_native_path(target: &str) -> bool {
    let bytes = target.as_bytes();
    let drive_letter = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let unc = target.starts_with(r"\\") || target.starts_with("//");
    drive_letter || unc
}

/// Turns an absolute native path into the `file://` URL the launcher expects.
/// Only called for a path [`is_absolute_native_path`] has already accepted.
pub fn file_url_from_native_path(path: &str) -> String {
    // Backslashes are not legal in a URL path; the drive colon and the
    // separators both survive percent_encode_path untouched.
    let encoded = percent_encode_path(&path.replace('\\', "/"));

    // A UNC path already starts with two slashes, giving file://<host>/<share>.
    // A drive path needs the empty authority, giving file:///C:/...
    if encoded.starts_with("//") {
        format!("file:{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

/// Where the pre-Milestone-7 identifier kept its database, so an existing
/// install can be carried forward. `None` on a platform that never shipped
/// under the old identifier.
pub fn legacy_data_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|appdata| PathBuf::from(appdata).join("com.orion.cockpit"))
}

/// Current user's home directory, if set in the process environment.
pub fn current_user_home_dir() -> Option<String> {
    std::env::var("USERPROFILE")
        .ok()
        .or_else(|| std::env::var("HOME").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Current OS username, if set in the process environment.
pub fn current_username() -> Option<String> {
    std::env::var("USERNAME")
        .ok()
        .or_else(|| std::env::var("USER").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Last chance to adjust the tray icon once it exists. Nothing to do here; the
/// macOS build uses it to mark the icon as a template.
/// Nothing to do: Windows has no Dock, and the tray already owns restoring
/// the window.
pub fn handle_run_event(_app: &tauri::AppHandle, _event: &tauri::RunEvent) {}

pub fn finish_tray(_tray: &tauri::tray::TrayIcon) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_and_unc_paths_are_absolute() {
        for path in [
            "C:\\Users\\me\\cv.pdf",
            "c:/Users/me/cv.pdf",
            "\\\\server\\share\\file.txt",
            "//server/share/file.txt",
        ] {
            assert!(is_absolute_native_path(path), "{path}");
        }
    }

    #[test]
    fn relative_and_posix_paths_are_not() {
        // A bare POSIX path is not absolute HERE even though it is on macOS:
        // treating it as one would mint a file:// URL pointing at nothing.
        for path in [
            "cv.pdf",
            ".\\cv.pdf",
            "Users/me/cv.pdf",
            "/Users/me/cv.pdf",
            "C:",
            "",
            "https://example.com",
        ] {
            assert!(!is_absolute_native_path(path), "{path}");
        }
    }

    #[test]
    fn wsl_paths_are_translated_to_mnt() {
        assert_eq!(
            windows_to_wsl_path(Path::new("C:\\Temp\\orion-cmd-1.sh")),
            "/mnt/c/Temp/orion-cmd-1.sh"
        );
    }

    #[test]
    fn a_path_without_a_drive_letter_passes_through_unchanged() {
        assert_eq!(
            windows_to_wsl_path(Path::new("/already/posix")),
            "/already/posix"
        );
    }

    #[test]
    fn cmd_scripts_get_an_extension_cmd_exe_will_accept() {
        // cmd.exe refuses to run a file that is not .bat or .cmd, so this is
        // load-bearing rather than cosmetic.
        assert_eq!(script_extension("cmd"), "bat");
    }

    #[test]
    fn every_runnable_type_has_an_extension() {
        for t in RUNNABLE_SCRIPT_TYPES {
            assert!(!script_extension(t).is_empty(), "{t}");
        }
    }

    #[test]
    fn a_drive_path_becomes_a_file_url_with_an_empty_authority() {
        assert_eq!(
            file_url_from_native_path(r"C:\Users\me\Resume.pdf"),
            "file:///C:/Users/me/Resume.pdf"
        );
    }

    #[test]
    fn a_unc_path_keeps_its_host_as_the_authority() {
        assert_eq!(
            file_url_from_native_path(r"\\nas\share\spec.pdf"),
            "file://nas/share/spec.pdf"
        );
    }

    #[test]
    fn spaces_and_hashes_are_encoded() {
        // An unencoded # truncates the path into a fragment, which fails as a
        // silently wrong target rather than as an error.
        assert_eq!(
            file_url_from_native_path(r"C:\My Docs\draft #2.pdf"),
            "file:///C:/My%20Docs/draft%20%232.pdf"
        );
    }

    #[test]
    fn wslenv_is_only_built_for_wsl_scripts_with_vars() {
        assert!(extra_script_env("python", &["API_KEY"]).is_empty());
        assert!(extra_script_env("wsl_bash", &[]).is_empty());

        let env = extra_script_env("wsl_bash", &["API_KEY", "TOKEN"]);
        assert_eq!(env.len(), 1);
        assert_eq!(env[0].0, "WSLENV");
        assert!(env[0].1.starts_with("API_KEY/u:TOKEN/u"));
    }

    #[test]
    fn pathext_filters_to_executable_and_batch_extensions_preserving_order() {
        assert_eq!(
            parse_pathext(Some(OsStr::new(".JS;.CMD;.VBS;.EXE;.cmd;"))),
            vec![".cmd", ".exe"]
        );
        assert_eq!(
            parse_pathext(Some(OsStr::new("  ; .JS ; .MSC "))),
            vec![".com", ".exe", ".bat", ".cmd"]
        );
        assert_eq!(parse_pathext(None), vec![".com", ".exe", ".bat", ".cmd"]);
    }

    #[test]
    fn batch_script_detection_handles_case_and_windows_trailing_dots_or_spaces() {
        assert!(is_batch_script(Path::new(r"C:\bin\code.cmd")));
        assert!(is_batch_script(Path::new(r"C:\bin\CODE.BAT")));
        assert!(is_batch_script(Path::new(r"C:\bin\code.cmd.")));
        assert!(is_batch_script(Path::new(r"C:\bin\code.cmd ")));
        assert!(!is_batch_script(Path::new(r"C:\bin\Code.exe")));
        assert!(!is_batch_script(Path::new(r"C:\bin\code")));
    }
}
