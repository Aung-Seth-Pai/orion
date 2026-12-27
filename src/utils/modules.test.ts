import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { getSettings, updateSetting, emit } = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSetting: vi.fn(),
  emit: vi.fn(),
}));

vi.mock("../api/settings", () => ({
  getSettings,
  updateSetting,
}));

vi.mock("@tauri-apps/api/event", () => ({
  emit,
}));

import {
  DEFAULT_MODULE_STATE,
  MODULES,
  MODULES_CHANGED_EVENT,
  buildSpotlightFilterTip,
  buildSpotlightPlaceholder,
  getModuleDescriptor,
  moduleSettingKey,
  resolveModuleState,
  useModules,
} from "./modules";

beforeEach(() => {
  vi.clearAllMocks();
  getSettings.mockResolvedValue({});
  updateSetting.mockResolvedValue(undefined);
  emit.mockResolvedValue(undefined);
});

describe("frontend module registry", () => {
  it("declares Tasks (default ON) and Automation & Developer Tools (default OFF) with surface descriptors", () => {
    expect(MODULES.map((m) => m.id)).toEqual(["tasks", "automation"]);

    const tasks = getModuleDescriptor("tasks");
    expect(tasks.settingKey).toBe("module.tasks.enabled");
    expect(tasks.defaultEnabled).toBe(true);
    expect(tasks.name).toBe("Tasks");
    expect(tasks.description.length).toBeGreaterThan(10);
    expect(tasks.workspaceSection).toBe("tasks");
    expect(tasks.shareExportOptions).toEqual(["tasks"]);

    const automation = getModuleDescriptor("automation");
    expect(automation.settingKey).toBe("module.automation.enabled");
    expect(automation.defaultEnabled).toBe(false);
    expect(automation.name).toBe("Automation & Developer Tools");
    expect(automation.description.length).toBeGreaterThan(10);
    expect(automation.workspaceSection).toBe("scripts");
    expect(automation.shareExportOptions).toEqual(["scripts", "envKeys"]);
    expect(automation.spotlightScopes).toEqual(["/script"]);
    expect(automation.spotlightPlaceholderNoun).toBe("scripts");

    expect(moduleSettingKey("tasks")).toBe("module.tasks.enabled");
    expect(moduleSettingKey("automation")).toBe("module.automation.enabled");
    expect(DEFAULT_MODULE_STATE).toEqual({ tasks: true, automation: false });
  });

  it("resolves defaults from empty settings, parses explicit booleans, and falls back safely on malformed values", () => {
    expect(resolveModuleState({})).toEqual({ tasks: true, automation: false });

    expect(
      resolveModuleState({
        "module.tasks.enabled": "false",
        "module.automation.enabled": "true",
      })
    ).toEqual({ tasks: false, automation: true });

    expect(
      resolveModuleState({
        "module.tasks.enabled": "  false  ",
        "module.automation.enabled": " true ",
      })
    ).toEqual({ tasks: false, automation: true });

    // Malformed or empty values fall back to canonical defaults.
    expect(
      resolveModuleState({
        "module.tasks.enabled": "not-a-bool",
        "module.automation.enabled": "1",
      })
    ).toEqual({ tasks: true, automation: false });
  });
});

describe("useModules hook", () => {
  it("hydrates module state from getSettings and persists toggles via updateSetting", async () => {
    getSettings.mockResolvedValueOnce({
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
    });

    const onError = vi.fn();
    const { result } = renderHook(() => useModules({ onError }));

    await waitFor(() => {
      expect(result.current.loaded).toBe(true);
    });
    expect(result.current.modules).toEqual({ tasks: true, automation: false });

    let ok = false;
    await act(async () => {
      ok = await result.current.setModuleEnabled("automation", true);
    });

    expect(ok).toBe(true);
    expect(result.current.modules).toEqual({ tasks: true, automation: true });
    expect(updateSetting).toHaveBeenCalledWith(
      "module.automation.enabled",
      "true"
    );
    expect(emit).toHaveBeenCalledWith(MODULES_CHANGED_EVENT, {
      tasks: true,
      automation: true,
    });
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("rolls back optimistic toggle state and reports error when persistence fails", async () => {
    getSettings.mockResolvedValueOnce({
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
    });
    updateSetting.mockRejectedValueOnce(new Error("sqlite busy"));

    const onError = vi.fn();
    const { result } = renderHook(() => useModules({ onError }));

    await waitFor(() => {
      expect(result.current.loaded).toBe(true);
    });

    let ok = true;
    await act(async () => {
      ok = await result.current.setModuleEnabled("tasks", false);
    });

    expect(ok).toBe(false);
    expect(result.current.modules).toEqual({ tasks: true, automation: false });
    expect(emit).not.toHaveBeenCalled();
    expect(onError).toHaveBeenCalledWith("Error: sqlite busy");
  });

  it("supports external hydration without issuing a duplicate getSettings call and optional cross-window broadcast", () => {
    const { result } = renderHook(() =>
      useModules({ hydrateOnMount: false })
    );

    expect(getSettings).not.toHaveBeenCalled();
    expect(result.current.loaded).toBe(false);

    act(() => {
      result.current.hydrateFromSettings({
        "module.tasks.enabled": "false",
        "module.automation.enabled": "true",
      });
    });

    expect(result.current.loaded).toBe(true);
    expect(result.current.modules).toEqual({ tasks: false, automation: true });
    expect(emit).not.toHaveBeenCalled();

    act(() => {
      result.current.hydrateFromSettings(
        {
          "module.tasks.enabled": "true",
          "module.automation.enabled": "true",
        },
        { broadcast: true }
      );
    });
    expect(emit).toHaveBeenCalledWith(MODULES_CHANGED_EVENT, {
      tasks: true,
      automation: true,
    });
  });
});

describe("Spotlight registry helpers", () => {
  it("derives Spotlight placeholder and filter tip dynamically from enabled modules", () => {
    expect(buildSpotlightPlaceholder({ tasks: true, automation: false })).toBe(
      "Search workspaces, links, folders…"
    );
    expect(buildSpotlightPlaceholder({ tasks: false, automation: false })).toBe(
      "Search workspaces, links, folders…"
    );
    expect(buildSpotlightPlaceholder({ tasks: true, automation: true })).toBe(
      "Search workspaces, links, folders, scripts…"
    );

    expect(buildSpotlightFilterTip({ tasks: true, automation: false })).toBe(
      "Tip: Filter results using /ws, /link, /folder, or /ai"
    );
    expect(buildSpotlightFilterTip({ tasks: false, automation: false })).toBe(
      "Tip: Filter results using /ws, /link, /folder, or /ai"
    );
    expect(buildSpotlightFilterTip({ tasks: true, automation: true })).toBe(
      "Tip: Filter results using /ws, /link, /folder, /script, or /ai"
    );
  });
});
