import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
    });
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Custom Interpreters")).not.toBeInTheDocument();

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
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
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

  it("renders inline Automation settings inside the Automation module card and preserves edited values across toggle cycles", async () => {
    getSettings.mockResolvedValue({
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
      default_ide: "code",
      python_path: "/opt/venv/bin/python",
      node_path: "",
    });
    render(<SettingsView onError={vi.fn()} onDataReplaced={vi.fn()} />);

    await waitFor(() => {
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
    });

    fireEvent.click(screen.getByRole("button", { name: "Modules" }));
    const automationSwitch = await screen.findByRole("switch", {
      name: "Automation & Developer Tools",
    });

    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();

    // Turn ON -> inputs appear inside the Automation card.
    fireEvent.click(automationSwitch);
    const automationCard = screen.getByRole("region", {
      name: "Automation & Developer Tools",
    });
    const ideInput = await within(automationCard).findByLabelText(
      "Default IDE Command"
    );
    expect(ideInput).toHaveValue("code");
    expect(
      within(automationCard).getByText("Custom Interpreters")
    ).toBeInTheDocument();
    expect(
      within(automationCard).getByLabelText("Python Executable Path")
    ).toHaveValue("/opt/venv/bin/python");
    expect(
      within(automationCard).getByLabelText("Node.js Executable Path")
    ).toHaveValue("");

    // Edit and flush on Enter, then toggle OFF and ON again -> latest value stays intact.
    fireEvent.change(ideInput, { target: { value: "cursor" } });
    fireEvent.keyDown(ideInput, { key: "Enter" });
    await waitFor(() => {
      expect(updateSetting).toHaveBeenCalledWith("default_ide", "cursor");
    });

    fireEvent.click(automationSwitch);
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();

    fireEvent.click(automationSwitch);
    expect(await screen.findByLabelText("Default IDE Command")).toHaveValue(
      "cursor"
    );
  });
});
