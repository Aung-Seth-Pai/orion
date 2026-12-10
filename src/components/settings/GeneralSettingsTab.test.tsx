import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlatformInfo } from "../../utils/platform";

const { getSettings, updateSetting, setSpotlightShortcut, invoke, checkUpdates } =
  vi.hoisted(() => ({
    getSettings: vi.fn(),
    updateSetting: vi.fn(),
    setSpotlightShortcut: vi.fn(),
    invoke: vi.fn(),
    checkUpdates: vi.fn(),
  }));

vi.mock("../../api/settings", () => ({
  getSettings,
  updateSetting,
  setSpotlightShortcut,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

vi.mock("@tauri-apps/plugin-updater", () => ({
  check: checkUpdates,
}));

import { loadPlatform } from "../../utils/platform";
import GeneralSettingsTab from "./GeneralSettingsTab";

const WINDOWS_PLATFORM: PlatformInfo = {
  os: "windows",
  runnableScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node"],
  allScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node", "zsh", "bash"],
  browsers: ["default", "system", "chrome", "edge", "firefox"],
  terminalLabel: "Windows Terminal",
  fileManagerLabel: "Explorer",
  pathSeparator: "\\",
  defaultShortcut: "CmdOrCtrl+Shift+O",
};

const MACOS_PLATFORM: PlatformInfo = {
  os: "macos",
  runnableScriptTypes: ["zsh", "bash", "python", "node"],
  allScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node", "zsh", "bash"],
  browsers: ["default", "system", "safari", "chrome", "edge", "firefox"],
  terminalLabel: "Terminal",
  fileManagerLabel: "Finder",
  pathSeparator: "/",
  defaultShortcut: "CmdOrCtrl+Alt+O",
};

async function setPlatform(info: PlatformInfo) {
  invoke.mockResolvedValueOnce(info);
  await loadPlatform();
}

beforeEach(async () => {
  vi.clearAllMocks();
  getSettings.mockResolvedValue({});
  updateSetting.mockResolvedValue(undefined);
  setSpotlightShortcut.mockResolvedValue(undefined);
  await setPlatform(WINDOWS_PLATFORM);
});

describe("GeneralSettingsTab Default Browser setting", () => {
  it("defaults to System default when unset and offers only Windows browsers on Windows", async () => {
    render(<GeneralSettingsTab onError={vi.fn()} />);

    const select = (await screen.findByLabelText(
      "Default Browser"
    )) as HTMLSelectElement;
    await waitFor(() => expect(select).toBeEnabled());

    expect(select.value).toBe("system");
    const optionTexts = Array.from(select.options).map((o) => o.text);
    expect(optionTexts).toEqual(["System default", "Chrome", "Edge", "Firefox"]);
  });

  it("offers Safari in addition to the other browsers on macOS", async () => {
    await setPlatform(MACOS_PLATFORM);
    render(<GeneralSettingsTab onError={vi.fn()} />);

    const select = (await screen.findByLabelText(
      "Default Browser"
    )) as HTMLSelectElement;
    await waitFor(() => expect(select).toBeEnabled());

    const optionTexts = Array.from(select.options).map((o) => o.text);
    expect(optionTexts).toEqual([
      "System default",
      "Safari",
      "Chrome",
      "Edge",
      "Firefox",
    ]);
  });

  it("hydrates stored default_browser, persists changes, and rolls back on failure", async () => {
    const onError = vi.fn();
    getSettings.mockResolvedValue({ default_browser: "chrome" });

    render(<GeneralSettingsTab onError={onError} />);

    const select = (await screen.findByLabelText(
      "Default Browser"
    )) as HTMLSelectElement;
    await waitFor(() => expect(select).toBeEnabled());
    expect(select.value).toBe("chrome");

    fireEvent.change(select, { target: { value: "firefox" } });
    expect(select.value).toBe("firefox");
    expect(updateSetting).toHaveBeenCalledWith("default_browser", "firefox");

    updateSetting.mockRejectedValueOnce(new Error("db write failed"));
    fireEvent.change(select, { target: { value: "edge" } });
    expect(select.value).toBe("edge");

    await waitFor(() => expect(select.value).toBe("firefox"));
    expect(onError).toHaveBeenCalledWith("Error: db write failed");
  });
});
