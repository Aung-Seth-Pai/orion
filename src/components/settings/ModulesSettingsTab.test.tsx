import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { getSettings, updateSetting, getAiStatus, invoke } = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSetting: vi.fn(),
  getAiStatus: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("../../api/settings", () => ({
  getSettings,
  updateSetting,
  exportBackupToFile: vi.fn(),
  inspectBackup: vi.fn(),
  importData: vi.fn(),
  setSpotlightShortcut: vi.fn(),
}));

vi.mock("../../api/ai", () => ({
  getAiStatus,
  reindexAll: vi.fn(),
  removeAiModel: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-updater", () => ({
  check: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

import SettingsView from "../SettingsView";

beforeEach(() => {
  vi.clearAllMocks();
  getSettings.mockResolvedValue({
    "module.tasks.enabled": "true",
    "module.automation.enabled": "false",
  });
  updateSetting.mockResolvedValue(undefined);
  getAiStatus.mockResolvedValue({
    downloaded: false,
    modelBytes: 0,
    indexedCount: 0,
    indexableCount: 0,
  });
  invoke.mockResolvedValue(undefined);
});

describe("SettingsView Modules tab", () => {
  it("renders four tabs (General, Modules, AI Search, Data) and displays module toggle cards", async () => {
    render(<SettingsView onError={vi.fn()} onDataReplaced={vi.fn()} />);

    // Wait for initial General tab settings hydration before switching tabs.
    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toBeEnabled();
    });

    expect(screen.getByRole("button", { name: "General" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Modules" })).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "AI Search" })
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Data" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Modules" }));

    const tasksSwitch = await screen.findByRole("switch", { name: "Tasks" });
    const automationSwitch = screen.getByRole("switch", {
      name: "Automation & Developer Tools",
    });

    expect(tasksSwitch).toHaveAttribute("aria-checked", "true");
    expect(automationSwitch).toHaveAttribute("aria-checked", "false");
    expect(
      screen.getByText(/Per-workspace checklists/i)
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Workspace and global scripts/i)
    ).toBeInTheDocument();
  });

  it("persists module toggles via updateSetting and rolls back with error on failure", async () => {
    const onError = vi.fn();
    render(<SettingsView onError={onError} onDataReplaced={vi.fn()} />);

    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toBeEnabled();
    });

    fireEvent.click(screen.getByRole("button", { name: "Modules" }));

    const automationSwitch = await screen.findByRole("switch", {
      name: "Automation & Developer Tools",
    });
    expect(automationSwitch).toHaveAttribute("aria-checked", "false");

    // Enabling Automation succeeds and persists.
    fireEvent.click(automationSwitch);
    expect(automationSwitch).toHaveAttribute("aria-checked", "true");
    await waitFor(() => {
      expect(updateSetting).toHaveBeenCalledWith(
        "module.automation.enabled",
        "true"
      );
    });

    // Disabling Tasks fails -> rolls back to true and surfaces error.
    const tasksSwitch = screen.getByRole("switch", { name: "Tasks" });
    updateSetting.mockRejectedValueOnce(new Error("database locked"));
    fireEvent.click(tasksSwitch);
    expect(tasksSwitch).toHaveAttribute("aria-checked", "false");

    await waitFor(() => {
      expect(tasksSwitch).toHaveAttribute("aria-checked", "true");
    });
    expect(onError).toHaveBeenCalledWith("Error: database locked");
  });
});
