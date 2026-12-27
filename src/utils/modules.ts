/**
 * Static declarative registry of Orion's optional workspace modules and React
 * state hook for hydrating and persisting module toggles via `app_settings`.
 *
 * Mirrors `src-tauri/src/modules.rs` so the frontend and Rust backend share
 * the exact same canonical module IDs, `app_settings` keys, and defaults
 * without introducing any dynamic plugin loader or extra runtime dependencies.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import { getSettings, updateSetting } from "../api/settings";

/** Cross-window Tauri event broadcast whenever optional module states change. */
export const MODULES_CHANGED_EVENT = "orion-modules-changed";

export type ModuleId = "tasks" | "automation";

export interface ModuleDescriptor {
  id: ModuleId;
  settingKey: `module.${ModuleId}.enabled`;
  name: string;
  description: string;
  defaultEnabled: boolean;
  /** Workspace panel section controlled by this module. */
  workspaceSection: "tasks" | "scripts";
  /** Whether this module hosts inline module-specific settings inside its card. */
  hasSettingsPanel: boolean;
  /** Share Export options gated by this module. */
  shareExportOptions: readonly string[];
  /** Spotlight filter prefixes gated by this module. */
  spotlightScopes: readonly string[];
  /** Spotlight placeholder noun included when this module is enabled. */
  spotlightPlaceholderNoun: string | null;
}

export const MODULES: readonly ModuleDescriptor[] = [
  {
    id: "tasks",
    settingKey: "module.tasks.enabled",
    name: "Tasks",
    description:
      "Per-workspace checklists for tracking action items alongside your resources.",
    defaultEnabled: true,
    workspaceSection: "tasks",
    hasSettingsPanel: false,
    shareExportOptions: ["tasks"],
    spotlightScopes: [],
    spotlightPlaceholderNoun: null,
  },
  {
    id: "automation",
    settingKey: "module.automation.enabled",
    name: "Automation & Developer Tools",
    description:
      "Workspace and global scripts, environment variables, folder IDE and terminal launchers, and custom interpreter settings.",
    defaultEnabled: false,
    workspaceSection: "scripts",
    hasSettingsPanel: true,
    shareExportOptions: ["scripts", "envKeys"],
    spotlightScopes: ["/script"],
    spotlightPlaceholderNoun: "scripts",
  },
] as const;

export type ModuleState = Record<ModuleId, boolean>;

export const DEFAULT_MODULE_STATE: ModuleState = {
  tasks: true,
  automation: false,
};

export function getModuleDescriptor(id: ModuleId): ModuleDescriptor {
  const found = MODULES.find((m) => m.id === id);
  if (!found) {
    throw new Error(`Unknown module id: ${id}`);
  }
  return found;
}

export function moduleSettingKey(id: ModuleId): `module.${ModuleId}.enabled` {
  return getModuleDescriptor(id).settingKey;
}

function parseBoolSetting(raw: string | undefined): boolean | null {
  if (raw === undefined) return null;
  const trimmed = raw.trim();
  if (trimmed === "true") return true;
  if (trimmed === "false") return false;
  return null;
}

/**
 * Resolves every registered module's enabled state from an `app_settings` map,
 * falling back cleanly to each module's canonical default when unset or
 * malformed.
 */
export function resolveModuleState(
  settings: Record<string, string>
): ModuleState {
  const resolved: ModuleState = { ...DEFAULT_MODULE_STATE };
  for (const mod of MODULES) {
    const parsed = parseBoolSetting(settings[mod.settingKey]);
    resolved[mod.id] = parsed ?? mod.defaultEnabled;
  }
  return resolved;
}

/**
 * Derives Spotlight's search input placeholder from always-on Core surfaces
 * plus any enabled optional modules that declare a Spotlight noun.
 */
export function buildSpotlightPlaceholder(state: ModuleState): string {
  const nouns = ["workspaces", "links", "folders"];
  for (const mod of MODULES) {
    if (state[mod.id] && mod.spotlightPlaceholderNoun) {
      nouns.push(mod.spotlightPlaceholderNoun);
    }
  }
  return `Search ${nouns.join(", ")}…`;
}

/**
 * Derives Spotlight's filter tip line from always-on Core scopes plus any
 * enabled optional modules that declare Spotlight scope prefixes.
 */
export function buildSpotlightFilterTip(state: ModuleState): string {
  const scopes = ["/ws", "/link", "/folder"];
  for (const mod of MODULES) {
    if (state[mod.id]) {
      scopes.push(...mod.spotlightScopes);
    }
  }
  return `Tip: Filter results using ${scopes.join(", ")}, or /ai`;
}

/**
 * Broadcasts the latest optional module states across Tauri windows so
 * Spotlight updates live without restarting Orion. Best-effort: Spotlight also
 * refreshes from `getSettings` on window focus as a fallback.
 */
export async function emitModulesChanged(state: ModuleState): Promise<void> {
  try {
    await emit(MODULES_CHANGED_EVENT, state);
  } catch {
    // Best-effort cross-window sync; ignore when running outside Tauri or in tests.
  }
}

export interface UseModulesOptions {
  /** Called with null on each write attempt and an error message on failure. */
  onError?: (message: string | null) => void;
  /** Set false when the caller already calls `getSettings()` and hydrates via `hydrateFromSettings`. */
  hydrateOnMount?: boolean;
}

export interface HydrateModulesOptions {
  /** Broadcast resolved module state across windows (e.g. after a Personal Backup restore). */
  broadcast?: boolean;
}

export interface UseModulesResult {
  modules: ModuleState;
  loaded: boolean;
  setModuleEnabled: (id: ModuleId, enabled: boolean) => Promise<boolean>;
  hydrateFromSettings: (
    settings: Record<string, string>,
    options?: HydrateModulesOptions
  ) => void;
  reload: () => Promise<void>;
}

/**
 * Hydrates optional module toggles from `app_settings` and applies optimistic
 * updates with automatic rollback if `updateSetting` rejects.
 */
export function useModules(options: UseModulesOptions = {}): UseModulesResult {
  const { onError, hydrateOnMount = true } = options;
  const [modules, setModules] = useState<ModuleState>(DEFAULT_MODULE_STATE);
  const [loaded, setLoaded] = useState(false);

  const modulesRef = useRef(modules);
  modulesRef.current = modules;
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;

  const hydrateFromSettings = useCallback(
    (
      settings: Record<string, string>,
      hydrateOptions?: HydrateModulesOptions
    ) => {
      const next = resolveModuleState(settings);
      modulesRef.current = next;
      setModules(next);
      setLoaded(true);
      if (hydrateOptions?.broadcast) {
        void emitModulesChanged(next);
      }
    },
    []
  );

  const reload = useCallback(async () => {
    try {
      const settings = await getSettings();
      hydrateFromSettings(settings);
    } catch (e) {
      onErrorRef.current?.(String(e));
      setLoaded(true);
    }
  }, [hydrateFromSettings]);

  useEffect(() => {
    if (!hydrateOnMount) return;
    let cancelled = false;
    getSettings()
      .then((settings) => {
        if (!cancelled) hydrateFromSettings(settings);
      })
      .catch((e) => {
        if (!cancelled) {
          onErrorRef.current?.(String(e));
          setLoaded(true);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [hydrateOnMount, hydrateFromSettings]);

  const setModuleEnabled = useCallback(
    async (id: ModuleId, enabled: boolean): Promise<boolean> => {
      const previous = modulesRef.current[id];
      const nextState: ModuleState = { ...modulesRef.current, [id]: enabled };
      modulesRef.current = nextState;
      setModules(nextState);
      onErrorRef.current?.(null);

      try {
        await updateSetting(moduleSettingKey(id), enabled ? "true" : "false");
        void emitModulesChanged(nextState);
        return true;
      } catch (e) {
        const rolledBack: ModuleState = {
          ...modulesRef.current,
          [id]: previous,
        };
        modulesRef.current = rolledBack;
        setModules(rolledBack);
        onErrorRef.current?.(String(e));
        return false;
      }
    },
    []
  );

  return {
    modules,
    loaded,
    setModuleEnabled,
    hydrateFromSettings,
    reload,
  };
}
