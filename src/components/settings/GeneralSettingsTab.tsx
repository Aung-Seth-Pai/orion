import { useCallback, useEffect, useRef, useState } from "react";
import { FolderOpen, Loader2, RefreshCw } from "lucide-react";
import { check } from "@tauri-apps/plugin-updater";
import { invoke } from "@tauri-apps/api/core";
import {
  getSettings,
  setSpotlightShortcut,
  updateSetting,
} from "../../api/settings";
import {
  browserLabel,
  DEFAULT_BROWSER_SETTING_KEY,
  globalBrowserOptions,
  normalizeDefaultBrowser,
  platform,
} from "../../utils/platform";
import ShortcutInput from "../ShortcutInput";
import ThemePicker from "../ThemePicker";
import { DebouncedPathInput, Toggle } from "./SettingsControls";

const LAUNCH_ON_STARTUP_KEY = "launch_on_startup";
const DEFAULT_IDE_KEY = "default_ide";
const PYTHON_PATH_KEY = "python_path";
const NODE_PATH_KEY = "node_path";
const POMODORO_MINUTES_KEY = "pomodoro_minutes";
const SPOTLIGHT_SHORTCUT_KEY = "spotlight_shortcut";
const DEFAULT_IDE_FALLBACK = "code";
const DEFAULT_POMODORO_MINUTES = 25;

interface GeneralSettingsTabProps {
  onError: (message: string | null) => void;
}

export default function GeneralSettingsTab({
  onError,
}: GeneralSettingsTabProps) {
  // Lazily, because module bodies run before `loadPlatform()` resolves.
  const [spotlightShortcut, setSpotlightShortcutState] = useState(
    () => platform().defaultShortcut
  );
  const [startWithWindows, setStartWithWindows] = useState(false);
  const [defaultBrowser, setDefaultBrowser] = useState("system");
  const [ideCommand, setIdeCommand] = useState(DEFAULT_IDE_FALLBACK);
  const [pythonPath, setPythonPath] = useState("");
  const [nodePath, setNodePath] = useState("");
  const [pomodoroDraft, setPomodoroDraft] = useState(
    String(DEFAULT_POMODORO_MINUTES)
  );
  const [settingsLoaded, setSettingsLoaded] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<string | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const savedPomodoroRef = useRef(DEFAULT_POMODORO_MINUTES);

  useEffect(() => {
    let cancelled = false;
    getSettings()
      .then((s) => {
        if (cancelled) return;
        setStartWithWindows(s[LAUNCH_ON_STARTUP_KEY] === "true");
        setDefaultBrowser(
          normalizeDefaultBrowser(s[DEFAULT_BROWSER_SETTING_KEY])
        );

        setIdeCommand(s[DEFAULT_IDE_KEY]?.trim() || DEFAULT_IDE_FALLBACK);
        setPythonPath(s[PYTHON_PATH_KEY]?.trim() ?? "");
        setNodePath(s[NODE_PATH_KEY]?.trim() ?? "");

        const parsed = Number.parseInt(s[POMODORO_MINUTES_KEY] ?? "", 10);
        const minutes =
          Number.isFinite(parsed) && parsed >= 1 && parsed <= 180
            ? parsed
            : DEFAULT_POMODORO_MINUTES;
        savedPomodoroRef.current = minutes;
        setPomodoroDraft(String(minutes));

        setSpotlightShortcutState(
          s[SPOTLIGHT_SHORTCUT_KEY]?.trim() || platform().defaultShortcut
        );
      })
      .catch((e) => {
        if (!cancelled) onError(String(e));
      })
      .finally(() => {
        if (!cancelled) setSettingsLoaded(true);
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleSaveShortcut = useCallback(
    async (accelerator: string) => {
      onError(null);
      // Awaited and deliberately not caught: ShortcutInput surfaces the failure
      // inline, and local state must only advance once the backend confirms the
      // accelerator is actually registered.
      await setSpotlightShortcut(accelerator);
      setSpotlightShortcutState(accelerator);
    },
    [onError]
  );

  const persistIde = useCallback(
    (value: string) =>
      updateSetting(DEFAULT_IDE_KEY, value || DEFAULT_IDE_FALLBACK),
    []
  );
  const persistPythonPath = useCallback(
    (value: string) => updateSetting(PYTHON_PATH_KEY, value),
    []
  );
  const persistNodePath = useCallback(
    (value: string) => updateSetting(NODE_PATH_KEY, value),
    []
  );

  const persistPomodoro = useCallback(
    (raw: string) => {
      const parsed = Number.parseInt(raw, 10);
      onError(null);
      if (!Number.isFinite(parsed)) {
        setPomodoroDraft(String(savedPomodoroRef.current));
        return;
      }
      const clamped = Math.min(Math.max(parsed, 1), 180);
      setPomodoroDraft(String(clamped));
      if (clamped === savedPomodoroRef.current) return;
      const previous = savedPomodoroRef.current;
      savedPomodoroRef.current = clamped;
      updateSetting(POMODORO_MINUTES_KEY, String(clamped)).catch((e) => {
        onError(String(e));
        savedPomodoroRef.current = previous;
        setPomodoroDraft(String(previous));
      });
    },
    [onError]
  );

  const handleToggleStartup = useCallback(
    (value: boolean) => {
      const previous = startWithWindows;
      setStartWithWindows(value);
      onError(null);
      updateSetting(LAUNCH_ON_STARTUP_KEY, value ? "true" : "false").catch(
        (e) => {
          onError(String(e));
          setStartWithWindows(previous);
        }
      );
    },
    [startWithWindows, onError]
  );

  const handleDefaultBrowserChange = useCallback(
    (value: string) => {
      const previous = defaultBrowser;
      setDefaultBrowser(value);
      onError(null);
      updateSetting(DEFAULT_BROWSER_SETTING_KEY, value).catch((e) => {
        onError(String(e));
        setDefaultBrowser(previous);
      });
    },
    [defaultBrowser, onError]
  );

  const handleOpenLogs = useCallback(() => {
    invoke("open_log_folder").catch((e) => onError(String(e)));
  }, [onError]);

  const handleCheckUpdates = useCallback(async () => {
    onError(null);

    // The macOS build is unsigned, so it is deliberately not served by the
    // in-app updater: the download would be quarantined by Gatekeeper and the
    // in-place replacement would fail. Saying so is better than letting the
    // check fail and reporting it as a network problem.
    if (platform().os === "macos") {
      setUpdateStatus(
        "On macOS, update by downloading the latest .dmg from the Releases page — in-app updates need a signed build."
      );
      return;
    }

    setCheckingUpdates(true);
    try {
      const update = await check();
      if (update?.available) {
        setUpdateStatus(`Update ${update.version} is available for download.`);
      } else {
        setUpdateStatus("You are on the latest version.");
      }
    } catch {
      // Expected while the release endpoint is a placeholder.
      setUpdateStatus(
        "Could not reach the update server. You may be on a dev build."
      );
    } finally {
      setCheckingUpdates(false);
    }
  }, [onError]);

  return (
    <div className="space-y-2">
      <ThemePicker onError={onError} />
      <div className="flex items-center gap-4 rounded-lg border border-rule bg-surface/70 p-4">
        <div className="min-w-0 flex-1">
          <p className="text-[13px] font-medium text-ink">
            Launch on System Startup
          </p>
          <p className="mt-0.5 text-xs leading-relaxed text-ink-faint">
            Start Orion automatically in the background when you sign in to your
            computer. Only the tray icon will appear.
          </p>
        </div>
        {!settingsLoaded ? (
          <Loader2 size={16} className="animate-spin text-ink-faint" />
        ) : (
          <Toggle checked={startWithWindows} onChange={handleToggleStartup} />
        )}
      </div>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <label
          htmlFor="default-browser"
          className="block text-[13px] font-medium text-ink"
        >
          Default Browser
        </label>
        <p className="mt-0.5 mb-2 text-xs leading-relaxed text-ink-faint">
          Opens web links set to follow the global default. Local files keep
          opening in your system default app.
        </p>
        <select
          id="default-browser"
          value={defaultBrowser}
          onChange={(e) => handleDefaultBrowserChange(e.target.value)}
          disabled={!settingsLoaded}
          className="w-56 rounded bg-raised px-2.5 py-1.5 text-[13px] text-ink outline-none ring-1 ring-transparent focus:ring-focus/50 disabled:opacity-40"
        >
          {globalBrowserOptions(defaultBrowser).map((browser) => (
            <option key={browser} value={browser}>
              {browserLabel(browser)}
            </option>
          ))}
        </select>
      </div>

      {/* COMPROMISE(038): Default IDE Command and Custom Interpreters remain on
          General temporarily and relocate into the Automation & Developer Tools
          module card in issues/039-relocate-automation-settings-and-update-e5.md. */}
      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <DebouncedPathInput
          id="default-ide"
          label="Default IDE Command"
          description="Used by the folder quick-launch button. Enter a command on your PATH (e.g. code, cursor, subl) or the full path to an executable."
          initial={ideCommand}
          persist={persistIde}
          onPersistError={onError}
          disabled={!settingsLoaded}
        />
      </div>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <p className="text-[13px] font-medium text-ink">Custom Interpreters</p>
        <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
          Point script execution at specific executables — for example a virtual
          environment's Python. Leave blank to use the system default.
        </p>
        <div className="space-y-4">
          <DebouncedPathInput
            id="python-path"
            label="Python Executable Path"
            initial={pythonPath}
            placeholder={
              platform().os === "macos"
                ? "/opt/homebrew/bin/python3"
                : "C:\\venvs\\main\\Scripts\\python.exe"
            }
            persist={persistPythonPath}
            onPersistError={onError}
            disabled={!settingsLoaded}
          />
          <DebouncedPathInput
            id="node-path"
            label="Node.js Executable Path"
            initial={nodePath}
            placeholder={
              platform().os === "macos"
                ? "/opt/homebrew/bin/node"
                : "D:\\tools\\node\\node.exe"
            }
            persist={persistNodePath}
            onPersistError={onError}
            disabled={!settingsLoaded}
          />
        </div>
      </div>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <label
          htmlFor="pomodoro-minutes"
          className="block text-[13px] font-medium text-ink"
        >
          Pomodoro Duration (minutes)
        </label>
        <p className="mt-0.5 mb-2 text-xs leading-relaxed text-ink-faint">
          Countdown length for pomodoro sessions (1–180). Applies to new timers
          immediately.
        </p>
        <input
          id="pomodoro-minutes"
          type="number"
          inputMode="numeric"
          min={1}
          max={180}
          value={pomodoroDraft}
          onChange={(e) => setPomodoroDraft(e.target.value)}
          onBlur={(e) => persistPomodoro(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              persistPomodoro((e.target as HTMLInputElement).value);
            }
          }}
          disabled={!settingsLoaded}
          className="w-24 rounded bg-raised px-2.5 py-1.5 text-center text-[13px] tabular-nums text-ink-strong outline-none ring-1 ring-transparent focus:ring-focus/50 disabled:opacity-40"
        />
      </div>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <p className="text-[13px] font-medium text-ink">
          Global Search Shortcut
        </p>
        <p className="mt-0.5 mb-2.5 text-xs leading-relaxed text-ink-faint">
          Summons the search window from anywhere. If another app already owns
          the combination, Orion keeps the previous one and tells you.
        </p>
        <ShortcutInput
          value={spotlightShortcut}
          onSave={handleSaveShortcut}
          disabled={!settingsLoaded}
        />
      </div>

      <p className="px-1 pt-1 text-[10px] text-ink-faint">
        Autostart is applied immediately, via{" "}
        {platform().os === "macos"
          ? "a macOS login item"
          : "the Windows registry"}
        .
      </p>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <p className="text-[13px] font-medium text-ink">
          Troubleshooting &amp; Updates
        </p>
        <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
          Inspect application logs or check the release server for a newer
          build.
        </p>
        <div className="flex flex-wrap gap-2">
          <button
            onClick={handleOpenLogs}
            className="flex items-center gap-1.5 rounded bg-raised-hover px-3 py-1.5 text-xs font-medium text-ink-strong transition-colors hover:bg-ink-ghost"
          >
            <FolderOpen size={13} />
            Open Log Folder
          </button>
          <button
            onClick={() => void handleCheckUpdates()}
            disabled={checkingUpdates}
            className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
          >
            {checkingUpdates ? (
              <Loader2 size={13} className="animate-spin" />
            ) : (
              <RefreshCw size={13} />
            )}
            Check for Updates
          </button>
        </div>
        {updateStatus && (
          <p className="mt-2.5 text-xs leading-relaxed text-ink-muted">
            {updateStatus}
          </p>
        )}
      </div>
    </div>
  );
}
