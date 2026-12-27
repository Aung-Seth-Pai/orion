import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { getSettings, updateSetting } = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSetting: vi.fn(),
}));

vi.mock("../api/settings", () => ({
  getSettings,
  updateSetting,
}));

import {
  DEFAULT_MODULE_STATE,
  MODULES,
  getModuleDescriptor,
  moduleSettingKey,
  resolveModuleState,
  useModules,
} from "./modules";

beforeEach(() => {
  vi.clearAllMocks();
  getSettings.mockResolvedValue({});
  updateSetting.mockResolvedValue(undefined);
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
    expect(onError).toHaveBeenCalledWith("Error: sqlite busy");
  });

  it("supports external hydration without issuing a duplicate getSettings call", () => {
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
  });
});
