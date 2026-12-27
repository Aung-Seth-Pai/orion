import { useCallback, useEffect, useRef, useState } from "react";
import { ListTodo, Loader2, Terminal } from "lucide-react";
import { getSettings, updateSetting } from "../../api/settings";
import {
  MODULES,
  useModules,
  type ModuleId,
  type ModuleState,
} from "../../utils/modules";
import { platform } from "../../utils/platform";
import { DebouncedPathInput, Toggle } from "./SettingsControls";

const DEFAULT_IDE_KEY = "default_ide";
const PYTHON_PATH_KEY = "python_path";
const NODE_PATH_KEY = "node_path";
const DEFAULT_IDE_FALLBACK = "code";

interface ModulesSettingsTabProps {
  onError: (message: string | null) => void;
  /** Controlled module state from MainShell; falls back to internal hydration when omitted. */
  modules?: ModuleState;
  modulesLoaded?: boolean;
  onToggleModule?: (id: ModuleId, enabled: boolean) => Promise<boolean> | void;
}

function ModuleIcon({ id }: { id: ModuleId }) {
  switch (id) {
    case "tasks":
      return <ListTodo size={14} />;
    case "automation":
      return <Terminal size={14} />;
  }
}

export default function ModulesSettingsTab({
  onError,
  modules,
  modulesLoaded,
  onToggleModule,
}: ModulesSettingsTabProps) {
  const controlled = modules !== undefined && onToggleModule !== undefined;
  const fallback = useModules({
    onError,
    hydrateOnMount: false,
  });

  const activeModules = controlled ? modules : fallback.modules;
  const [ideCommand, setIdeCommand] = useState(DEFAULT_IDE_FALLBACK);
  const [pythonPath, setPythonPath] = useState("");
  const [nodePath, setNodePath] = useState("");
  const [settingsLoaded, setSettingsLoaded] = useState(false);

  const controlledRef = useRef(controlled);
  controlledRef.current = controlled;
  const automationEnabledRef = useRef(activeModules.automation);
  const latestPathsRef = useRef({
    ide: DEFAULT_IDE_FALLBACK,
    python: "",
    node: "",
  });

  const loaded = controlled ? (modulesLoaded ?? true) : settingsLoaded;
  const handleToggle = controlled ? onToggleModule : fallback.setModuleEnabled;

  useEffect(() => {
    let cancelled = false;
    getSettings()
      .then((s) => {
        if (cancelled) return;
        if (!controlledRef.current) {
          fallback.hydrateFromSettings(s);
        }
        const ide = s[DEFAULT_IDE_KEY]?.trim() || DEFAULT_IDE_FALLBACK;
        const py = s[PYTHON_PATH_KEY]?.trim() ?? "";
        const node = s[NODE_PATH_KEY]?.trim() ?? "";
        latestPathsRef.current = { ide, python: py, node };
        setIdeCommand(ide);
        setPythonPath(py);
        setNodePath(node);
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

  // Sync saved refs back into state whenever Automation hides so toggling it
  // back ON remounts the inputs with the latest persisted values without
  // clobbering in-progress edits while mounted.
  useEffect(() => {
    automationEnabledRef.current = activeModules.automation;
    if (!activeModules.automation) {
      setIdeCommand(latestPathsRef.current.ide);
      setPythonPath(latestPathsRef.current.python);
      setNodePath(latestPathsRef.current.node);
    }
  }, [activeModules.automation]);

  const persistIde = useCallback(async (value: string) => {
    const next = value || DEFAULT_IDE_FALLBACK;
    await updateSetting(DEFAULT_IDE_KEY, next);
    latestPathsRef.current.ide = next;
    if (!automationEnabledRef.current) {
      setIdeCommand(next);
    }
  }, []);

  const persistPythonPath = useCallback(async (value: string) => {
    await updateSetting(PYTHON_PATH_KEY, value);
    latestPathsRef.current.python = value;
    if (!automationEnabledRef.current) {
      setPythonPath(value);
    }
  }, []);

  const persistNodePath = useCallback(async (value: string) => {
    await updateSetting(NODE_PATH_KEY, value);
    latestPathsRef.current.node = value;
    if (!automationEnabledRef.current) {
      setNodePath(value);
    }
  }, []);

  return (
    <div className="space-y-2.5">
      <p className="px-0.5 text-xs leading-relaxed text-ink-faint">
        Enable optional workspace capabilities. Turning a module off hides it
        across the app without deleting any of your saved data.
      </p>

      {MODULES.map((mod) => (
        <section
          key={mod.id}
          aria-label={mod.name}
          className="rounded-lg border border-rule bg-surface/70 p-4"
        >
          <div className="flex items-start gap-3.5">
            <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded bg-accent/15 text-accent-ink">
              <ModuleIcon id={mod.id} />
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-[13px] font-medium text-ink">{mod.name}</p>
              <p className="mt-0.5 text-xs leading-relaxed text-ink-faint">
                {mod.description}
              </p>
            </div>
            <div className="pt-0.5">
              {!loaded ? (
                <Loader2 size={16} className="animate-spin text-ink-faint" />
              ) : (
                <Toggle
                  checked={activeModules[mod.id]}
                  ariaLabel={mod.name}
                  onChange={(value) => void handleToggle(mod.id, value)}
                />
              )}
            </div>
          </div>

          {mod.hasSettingsPanel &&
            mod.id === "automation" &&
            activeModules.automation && (
              <div className="mt-4 space-y-4 border-t border-rule/80 pt-4">
                <DebouncedPathInput
                  id="default-ide"
                  label="Default IDE Command"
                  description="Used by the folder quick-launch button. Enter a command on your PATH (e.g. code, cursor, subl) or the full path to an executable."
                  initial={ideCommand}
                  persist={persistIde}
                  onPersistError={onError}
                  disabled={!settingsLoaded}
                />

                <div className="border-t border-rule/60 pt-4">
                  <p className="text-[13px] font-medium text-ink">
                    Custom Interpreters
                  </p>
                  <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
                    Point script execution at specific executables — for example
                    a virtual environment's Python. Leave blank to use the
                    system default.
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
              </div>
            )}
        </section>
      ))}
    </div>
  );
}
