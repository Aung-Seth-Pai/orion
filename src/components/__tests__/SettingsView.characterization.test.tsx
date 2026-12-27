import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ImportSummary } from "../../api/settings";
import type { AiStatus } from "../../types";

// Mock at the API module boundaries (not @tauri-apps/plugin-fs or dialog save)
// so later hardening that moves backup file writing to Rust preserves E5
// without touching this characterization suite.
const {
  getSettings,
  updateSetting,
  exportBackupToFile,
  inspectBackup,
  importData,
  setSpotlightShortcut,
  getAiStatus,
  reindexAll,
  removeAiModel,
  confirmDialog,
  checkUpdates,
  invoke,
} = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSetting: vi.fn(),
  exportBackupToFile: vi.fn(),
  inspectBackup: vi.fn(),
  importData: vi.fn(),
  setSpotlightShortcut: vi.fn(),
  getAiStatus: vi.fn(),
  reindexAll: vi.fn(),
  removeAiModel: vi.fn(),
  confirmDialog: vi.fn(),
  checkUpdates: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("../../api/settings", () => ({
  getSettings,
  updateSetting,
  exportBackupToFile,
  inspectBackup,
  importData,
  setSpotlightShortcut,
}));

vi.mock("../../api/ai", () => ({
  getAiStatus,
  reindexAll,
  removeAiModel,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: confirmDialog,
}));

vi.mock("@tauri-apps/plugin-updater", () => ({
  check: checkUpdates,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

import SettingsView from "../SettingsView";

const DEFAULT_SETTINGS: Record<string, string> = {
  launch_on_startup: "false",
  default_ide: "code",
  python_path: "",
  node_path: "",
  pomodoro_minutes: "25",
  spotlight_shortcut: "CmdOrCtrl+Shift+O",
  "module.tasks.enabled": "true",
  "module.automation.enabled": "false",
};

const EMPTY_AI_STATUS: AiStatus = {
  downloaded: false,
  modelBytes: 0,
  indexedCount: 0,
  indexableCount: 4,
};

const READY_AI_STATUS: AiStatus = {
  downloaded: true,
  modelBytes: 90 * 1024 * 1024,
  indexedCount: 2,
  indexableCount: 5,
};

const CLEAN_IMPORT_SUMMARY: ImportSummary = {
  workspaces: 2,
  resources: 4,
  scripts: 1,
  timerLogs: 3,
  tasks: 2,
  envVars: 1,
  unrunnableScripts: [],
  unrunnableCount: 0,
  unrunnableTypes: [],
};

function makeJsonFile(name: string, body: string): File {
  const file = new File([body], name, { type: "application/json" });
  // Ensure `.text()` is always available consistently across jsdom versions.
  if (typeof file.text !== "function") {
    Object.defineProperty(file, "text", {
      value: () => Promise.resolve(body),
    });
  }
  return file;
}

async function renderSettings(settingsOverrides: Record<string, string> = {}) {
  getSettings.mockResolvedValue({ ...DEFAULT_SETTINGS, ...settingsOverrides });
  const onError = vi.fn();
  const onDataReplaced = vi.fn();
  const rendered = render(
    <SettingsView onError={onError} onDataReplaced={onDataReplaced} />
  );

  // Wait until initial getSettings() hydration finishes and inputs unlock.
  await waitFor(() => {
    expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
  });

  return { ...rendered, onError, onDataReplaced };
}

async function openModulesTab(settingsOverrides: Record<string, string> = {}) {
  const ctx = await renderSettings(settingsOverrides);
  fireEvent.click(screen.getByRole("button", { name: "Modules" }));
  await screen.findByRole("switch", { name: "Automation & Developer Tools" });
  if (settingsOverrides["module.automation.enabled"] === "true") {
    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toBeEnabled();
    });
  }
  return ctx;
}

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  delete document.documentElement.dataset.theme;

  getSettings.mockResolvedValue({ ...DEFAULT_SETTINGS });
  updateSetting.mockResolvedValue(undefined);
  exportBackupToFile.mockResolvedValue("C:\\backups\\orion_backup.json");
  inspectBackup.mockResolvedValue({ encrypted: false });
  importData.mockResolvedValue({ ...CLEAN_IMPORT_SUMMARY });
  setSpotlightShortcut.mockResolvedValue(undefined);
  getAiStatus.mockResolvedValue({ ...EMPTY_AI_STATUS });
  reindexAll.mockResolvedValue(undefined);
  removeAiModel.mockResolvedValue(undefined);
  confirmDialog.mockResolvedValue(true);
  checkUpdates.mockResolvedValue({ available: false });
  invoke.mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("SettingsView tabs and General preferences (E5)", () => {
  it("switches cleanly across General, Modules, AI Search, and Data tabs and keeps General calm", async () => {
    await renderSettings({ "module.automation.enabled": "true" });

    expect(screen.getByText("Launch on System Startup")).toBeInTheDocument();
    expect(screen.getByLabelText("Default Browser")).toBeInTheDocument();
    expect(
      screen.getByLabelText("Pomodoro Duration (minutes)")
    ).toBeInTheDocument();
    expect(screen.getByText("Global Search Shortcut")).toBeInTheDocument();
    expect(screen.getByText("Troubleshooting & Updates")).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Custom Interpreters")).not.toBeInTheDocument();
    expect(screen.queryByText("Semantic Search")).not.toBeInTheDocument();
    expect(screen.queryByText("Export data backup")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Modules" }));
    expect(
      await screen.findByRole("switch", { name: "Tasks" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("switch", { name: "Automation & Developer Tools" })
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Launch on System Startup")
    ).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "AI Search" }));
    await waitFor(() => {
      expect(screen.getByText("Not downloaded")).toBeInTheDocument();
    });
    expect(getAiStatus).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Launch on System Startup")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Data" }));
    expect(
      screen.getByRole("button", { name: "Export data backup" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Restore backup…" })
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Import data…" })
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Semantic Search")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "General" }));
    await waitFor(() => {
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
    });
    expect(screen.getByText("Launch on System Startup")).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
  });

  it("hydrates settings and persists startup toggle with rollback on error", async () => {
    const { onError } = await renderSettings({
      launch_on_startup: "true",
      pomodoro_minutes: "40",
    });

    const startupSwitch = screen.getByRole("switch");
    expect(startupSwitch).toHaveAttribute("aria-checked", "true");
    expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toHaveValue(40);
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText("Python Executable Path")
    ).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText("Node.js Executable Path")
    ).not.toBeInTheDocument();

    // Toggle off succeeds.
    fireEvent.click(startupSwitch);
    expect(startupSwitch).toHaveAttribute("aria-checked", "false");
    expect(updateSetting).toHaveBeenCalledWith("launch_on_startup", "false");

    // Toggle back on fails -> rolls back to false and surfaces error.
    updateSetting.mockRejectedValueOnce(new Error("registry denied"));
    fireEvent.click(startupSwitch);
    expect(startupSwitch).toHaveAttribute("aria-checked", "true");
    await waitFor(() => {
      expect(startupSwitch).toHaveAttribute("aria-checked", "false");
    });
    expect(onError).toHaveBeenCalledWith("Error: registry denied");
  });

  it("clamps pomodoro duration on blur and Enter and exposes log/update actions", async () => {
    await renderSettings({ pomodoro_minutes: "25" });

    const pomodoro = screen.getByLabelText("Pomodoro Duration (minutes)");
    fireEvent.change(pomodoro, { target: { value: "999" } });
    fireEvent.blur(pomodoro);
    expect(pomodoro).toHaveValue(180);
    expect(updateSetting).toHaveBeenCalledWith("pomodoro_minutes", "180");

    fireEvent.change(pomodoro, { target: { value: "0" } });
    fireEvent.keyDown(pomodoro, { key: "Enter" });
    expect(pomodoro).toHaveValue(1);
    expect(updateSetting).toHaveBeenCalledWith("pomodoro_minutes", "1");

    fireEvent.click(screen.getByRole("button", { name: "Open Log Folder" }));
    expect(invoke).toHaveBeenCalledWith("open_log_folder");

    checkUpdates.mockResolvedValueOnce({ available: true, version: "0.6.0" });
    fireEvent.click(screen.getByRole("button", { name: "Check for Updates" }));
    await waitFor(() => {
      expect(
        screen.getByText("Update 0.6.0 is available for download.")
      ).toBeInTheDocument();
    });
  });

  it("updates the Spotlight shortcut and rolls back when backend rejects a conflict", async () => {
    await renderSettings({ spotlight_shortcut: "CmdOrCtrl+Shift+O" });

    const shortcutButton = screen.getByRole("button", {
      name: "Ctrl + Shift + O",
    });

    // Rejecting a bare key without a modifier never calls the backend.
    fireEvent.click(shortcutButton);
    expect(shortcutButton).toHaveTextContent("Press keys…");
    fireEvent.keyDown(shortcutButton, { key: "k", code: "KeyK" });
    expect(
      screen.getByText(/Use at least one modifier/i)
    ).toBeInTheDocument();
    expect(setSpotlightShortcut).not.toHaveBeenCalled();

    // Backend conflict rejects: error appears inline and stored shortcut stays rolled back.
    setSpotlightShortcut.mockRejectedValueOnce(
      "Shortcut CmdOrCtrl+Alt+K is already in use"
    );
    fireEvent.keyDown(shortcutButton, {
      key: "k",
      code: "KeyK",
      ctrlKey: true,
      altKey: true,
    });

    await waitFor(() => {
      expect(
        screen.getByText("Shortcut CmdOrCtrl+Alt+K is already in use")
      ).toBeInTheDocument();
    });
    expect(setSpotlightShortcut).toHaveBeenCalledWith("CmdOrCtrl+Alt+K");

    // Exiting recording shows the previous shortcut is still intact.
    fireEvent.keyDown(shortcutButton, { key: "Escape" });
    expect(shortcutButton).toHaveTextContent("Ctrl + Shift + O");

    // A non-conflicting shortcut succeeds and updates displayed value.
    setSpotlightShortcut.mockResolvedValueOnce(undefined);
    fireEvent.click(shortcutButton);
    fireEvent.keyDown(shortcutButton, {
      key: "p",
      code: "KeyP",
      ctrlKey: true,
      shiftKey: true,
    });

    await waitFor(() => {
      expect(shortcutButton).toHaveTextContent("Ctrl + Shift + P");
    });
    expect(screen.getByText("Saved")).toBeInTheDocument();
  });

  it("switches themes immediately, persists to settings, and rolls back on failure", async () => {
    const { onError } = await renderSettings();

    const graphiteBtn = screen.getByRole("button", { name: /Graphite/i });
    const emberBtn = screen.getByRole("button", { name: /Ember/i });
    const almanacBtn = screen.getByRole("button", { name: /Almanac/i });

    expect(graphiteBtn).toHaveAttribute("aria-pressed", "true");
    expect(emberBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(emberBtn);
    expect(emberBtn).toHaveAttribute("aria-pressed", "true");
    expect(document.documentElement.dataset.theme).toBe("ember");
    expect(localStorage.getItem("orion.theme")).toBe("ember");
    expect(updateSetting).toHaveBeenCalledWith("theme", "ember");

    // Backend rejection rolls theme and DOM attribute back to Ember.
    updateSetting.mockRejectedValueOnce(new Error("disk full"));
    fireEvent.click(almanacBtn);
    expect(document.documentElement.dataset.theme).toBe("almanac");

    await waitFor(() => {
      expect(emberBtn).toHaveAttribute("aria-pressed", "true");
    });
    expect(document.documentElement.dataset.theme).toBe("ember");
    expect(localStorage.getItem("orion.theme")).toBe("ember");
    expect(onError).toHaveBeenCalledWith(
      "Could not save the theme: Error: disk full"
    );
  });
});

describe("SettingsView Modules tab and inline Automation settings (E5)", () => {
  it("hides IDE and Custom Interpreter settings when Automation is OFF and reveals them inline inside the Automation card when enabled without clearing stored values on disable", async () => {
    await openModulesTab({
      "module.automation.enabled": "false",
      default_ide: "cursor",
      python_path: "C:\\venv\\python.exe",
      node_path: "C:\\node\\node.exe",
    });

    const automationSwitch = screen.getByRole("switch", {
      name: "Automation & Developer Tools",
    });
    expect(automationSwitch).toHaveAttribute("aria-checked", "false");
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Custom Interpreters")).not.toBeInTheDocument();

    // Enabling Automation reveals the inline settings with stored values intact.
    fireEvent.click(automationSwitch);
    expect(automationSwitch).toHaveAttribute("aria-checked", "true");
    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toHaveValue("cursor");
    });
    expect(screen.getByLabelText("Python Executable Path")).toHaveValue(
      "C:\\venv\\python.exe"
    );
    expect(screen.getByLabelText("Node.js Executable Path")).toHaveValue(
      "C:\\node\\node.exe"
    );
    expect(updateSetting).toHaveBeenCalledWith(
      "module.automation.enabled",
      "true"
    );

    // Disabling Automation hides the inputs without clearing stored path keys.
    updateSetting.mockClear();
    fireEvent.click(automationSwitch);
    expect(automationSwitch).toHaveAttribute("aria-checked", "false");
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Custom Interpreters")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(updateSetting).toHaveBeenCalledWith(
        "module.automation.enabled",
        "false"
      );
    });
    expect(updateSetting).toHaveBeenCalledTimes(1);

    // Re-enabling shows the same stored values again.
    fireEvent.click(automationSwitch);
    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toHaveValue("cursor");
    });
  });

  it("debounces path saves by 500ms, trims values, and rolls back on save failure", async () => {
    const { onError } = await openModulesTab({
      "module.automation.enabled": "true",
      python_path: "",
    });
    const pythonInput = screen.getByLabelText("Python Executable Path");

    vi.useFakeTimers();
    fireEvent.change(pythonInput, {
      target: { value: "  C:\\venvs\\dev\\python.exe  " },
    });

    await act(async () => {
      vi.advanceTimersByTime(499);
    });
    expect(updateSetting).not.toHaveBeenCalled();

    await act(async () => {
      vi.advanceTimersByTime(1);
    });
    expect(updateSetting).toHaveBeenCalledTimes(1);
    expect(updateSetting).toHaveBeenCalledWith(
      "python_path",
      "C:\\venvs\\dev\\python.exe"
    );

    // A failing save reverts the input back to the last persisted path.
    updateSetting.mockRejectedValueOnce(new Error("db locked"));
    fireEvent.change(pythonInput, {
      target: { value: "C:\\broken\\python.exe" },
    });
    await act(async () => {
      vi.advanceTimersByTime(500);
      await Promise.resolve();
    });

    expect(onError).toHaveBeenCalledWith("Error: db locked");
    expect(pythonInput).toHaveValue("C:\\venvs\\dev\\python.exe");
  });

  it("flushes debounced path edits immediately on Enter without double-saving", async () => {
    await openModulesTab({
      "module.automation.enabled": "true",
      default_ide: "code",
    });
    const ideInput = screen.getByLabelText("Default IDE Command");

    vi.useFakeTimers();
    fireEvent.change(ideInput, { target: { value: "  cursor  " } });
    expect(updateSetting).not.toHaveBeenCalled();

    fireEvent.keyDown(ideInput, { key: "Enter" });
    expect(updateSetting).toHaveBeenCalledTimes(1);
    expect(updateSetting).toHaveBeenCalledWith("default_ide", "cursor");

    // Advancing past the original debounce window must not re-fire.
    await act(async () => {
      vi.advanceTimersByTime(600);
    });
    expect(updateSetting).toHaveBeenCalledTimes(1);

    // Clearing Default IDE falls back to "code".
    fireEvent.change(ideInput, { target: { value: "   " } });
    fireEvent.keyDown(ideInput, { key: "Enter" });
    expect(updateSetting).toHaveBeenLastCalledWith("default_ide", "code");
  });

  it("flushes pending debounced path edits on unmount", async () => {
    const { unmount } = await openModulesTab({
      "module.automation.enabled": "true",
      node_path: "",
    });
    const nodeInput = screen.getByLabelText("Node.js Executable Path");

    vi.useFakeTimers();
    fireEvent.change(nodeInput, {
      target: { value: "  D:\\tools\\node\\node.exe  " },
    });
    expect(updateSetting).not.toHaveBeenCalled();

    unmount();

    expect(updateSetting).toHaveBeenCalledTimes(1);
    expect(updateSetting).toHaveBeenCalledWith(
      "node_path",
      "D:\\tools\\node\\node.exe"
    );
  });
});

describe("SettingsView AI Search tab (E5)", () => {
  it("downloads and builds the semantic index and reports resumable errors", async () => {
    const { onError } = await renderSettings();

    fireEvent.click(screen.getByRole("button", { name: "AI Search" }));
    await waitFor(() => {
      expect(screen.getByText("Not downloaded")).toBeInTheDocument();
    });
    expect(screen.getByText("Nothing cached")).toBeInTheDocument();
    expect(screen.getByText("0 of 4")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Remove model" })
    ).not.toBeInTheDocument();

    // Download failure reports resumable guidance and refreshes status.
    reindexAll.mockRejectedValueOnce("network interrupted");
    fireEvent.click(
      screen.getByRole("button", { name: "Download Model & Build Index (~90MB)" })
    );

    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith(
        "network interrupted. You can safely press the button again to resume."
      );
    });
    expect(getAiStatus).toHaveBeenCalledTimes(2);

    // Retry succeeds and shows ready message + refreshes status.
    reindexAll.mockResolvedValueOnce(undefined);
    getAiStatus.mockResolvedValueOnce({
      downloaded: true,
      modelBytes: 90 * 1024 * 1024,
      indexedCount: 4,
      indexableCount: 4,
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Download Model & Build Index (~90MB)" })
    );

    await waitFor(() => {
      expect(
        screen.getByText(
          "Semantic search is ready. Type /ai in the search bar to use it."
        )
      ).toBeInTheDocument();
    });
    await waitFor(() => {
      expect(screen.getByText("Ready")).toBeInTheDocument();
    });
    expect(screen.getByText("90 MB")).toBeInTheDocument();
    expect(screen.getByText("4 of 4")).toBeInTheDocument();
  });

  it("warns on unindexed items and confirms before removing the AI model", async () => {
    getAiStatus.mockResolvedValue({ ...READY_AI_STATUS });
    await renderSettings();

    fireEvent.click(screen.getByRole("button", { name: "AI Search" }));
    await waitFor(() => {
      expect(screen.getByText("Ready")).toBeInTheDocument();
    });
    expect(screen.getByText("2 of 5")).toBeInTheDocument();
    expect(
      screen.getByText(/3 item\(s\) are not in the index yet/i)
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Rebuild Index" })
    ).toBeInTheDocument();

    const removeButton = screen.getByRole("button", { name: "Remove model" });

    // Cancelling confirmation leaves the model untouched.
    confirmDialog.mockResolvedValueOnce(false);
    fireEvent.click(removeButton);
    await waitFor(() => {
      expect(confirmDialog).toHaveBeenCalledTimes(1);
    });
    expect(removeAiModel).not.toHaveBeenCalled();

    // Approving confirmation deletes the model and refreshes status.
    confirmDialog.mockResolvedValueOnce(true);
    getAiStatus.mockResolvedValueOnce({ ...EMPTY_AI_STATUS });
    fireEvent.click(removeButton);

    await waitFor(() => {
      expect(removeAiModel).toHaveBeenCalledTimes(1);
    });
    await waitFor(() => {
      expect(
        screen.getByText(/Model removed and index cleared/i)
      ).toBeInTheDocument();
    });
    expect(screen.getByText("Not downloaded")).toBeInTheDocument();
  });
});

describe("SettingsView Data tab backup export and import (E5)", () => {
  async function openDataTab() {
    const ctx = await renderSettings();
    fireEvent.click(screen.getByRole("button", { name: "Data" }));
    return ctx;
  }

  it("exports encrypted and plaintext backups via exportBackupToFile and handles cancel/errors", async () => {
    const { onError } = await openDataTab();

    // Encrypted export (default in ExportPasswordDialog).
    exportBackupToFile.mockResolvedValueOnce("C:\\backups\\encrypted.json");
    fireEvent.click(screen.getByRole("button", { name: "Export data backup" }));
    fireEvent.change(screen.getByLabelText("Password"), {
      target: { value: "correct-horse" },
    });
    fireEvent.change(screen.getByLabelText("Confirm password"), {
      target: { value: "correct-horse" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Encrypt and export" })
    );

    await waitFor(() => {
      expect(
        screen.getByText("Encrypted backup saved to C:\\backups\\encrypted.json")
      ).toBeInTheDocument();
    });
    expect(exportBackupToFile).toHaveBeenCalledWith("correct-horse");

    // Plaintext export when encryption toggle is turned off.
    exportBackupToFile.mockResolvedValueOnce("C:\\backups\\plain.json");
    fireEvent.click(screen.getByRole("button", { name: "Export data backup" }));
    fireEvent.click(screen.getByLabelText("Encrypt with a password"));
    fireEvent.click(
      screen.getByRole("button", { name: "Export unprotected" })
    );

    await waitFor(() => {
      expect(
        screen.getByText("Backup saved to C:\\backups\\plain.json")
      ).toBeInTheDocument();
    });
    expect(exportBackupToFile).toHaveBeenLastCalledWith(null);

    // Cancelled save dialog (null return) closes dialog quietly without error.
    onError.mockClear();
    exportBackupToFile.mockResolvedValueOnce(null);
    fireEvent.click(screen.getByRole("button", { name: "Export data backup" }));
    fireEvent.click(screen.getByLabelText("Encrypt with a password"));
    fireEvent.click(
      screen.getByRole("button", { name: "Export unprotected" })
    );

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(screen.queryByText(/Backup saved to/i)).not.toBeInTheDocument();
    expect(onError).not.toHaveBeenCalledWith(expect.any(String));

    // Export failure closes dialog and forwards error to onError.
    exportBackupToFile.mockRejectedValueOnce(new Error("permission denied"));
    fireEvent.click(screen.getByRole("button", { name: "Export data backup" }));
    fireEvent.click(screen.getByLabelText("Encrypt with a password"));
    fireEvent.click(
      screen.getByRole("button", { name: "Export unprotected" })
    );

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(onError).toHaveBeenCalledWith("Error: permission denied");
  });

  it("imports a plaintext backup after confirmation and reports cross-platform unrunnable scripts", async () => {
    const { container, onDataReplaced } = await openDataTab();
    const payload = JSON.stringify({ version: 2, workspaces: [] });
    const file = makeJsonFile("mac_backup.json", payload);

    inspectBackup.mockResolvedValueOnce({ encrypted: false });
    importData.mockResolvedValueOnce({
      ...CLEAN_IMPORT_SUMMARY,
      unrunnableCount: 2,
      unrunnableTypes: ["zsh", "bash"],
      unrunnableScripts: ["Deploy", "Clean"],
    });

    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    expect(fileInput).not.toBeNull();
    fireEvent.change(fileInput, { target: { files: [file] } });

    await waitFor(() => {
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });
    expect(inspectBackup).toHaveBeenCalledWith(payload);
    expect(screen.getByText("Replace all data?")).toBeInTheDocument();
    expect(screen.getByText("mac_backup.json")).toBeInTheDocument();
    expect(screen.queryByLabelText("Password")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Replace everything" }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(importData).toHaveBeenCalledWith(payload, null);
    expect(onDataReplaced).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText(
        /Backup imported successfully\. 2 zsh and bash scripts \(Deploy, Clean\) came across unchanged but cannot run on Windows/i
      )
    ).toBeInTheDocument();
    expect(screen.getByText(/rebuild the index/i)).toBeInTheDocument();
  });

  it("imports an encrypted backup and lets the user retry a wrong password without re-picking the file", async () => {
    const { container, onDataReplaced, onError } = await openDataTab();
    const payload = JSON.stringify({
      orionBackup: "encrypted",
      formatVersion: 1,
    });
    const file = makeJsonFile("secret_backup.json", payload);

    inspectBackup.mockResolvedValueOnce({ encrypted: true });

    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(fileInput, { target: { files: [file] } });

    await waitFor(() => {
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });
    expect(
      screen.getByText(/This backup is encrypted/i)
    ).toBeInTheDocument();

    const passwordInput = screen.getByLabelText("Password");
    const confirmButton = screen.getByRole("button", {
      name: "Replace everything",
    });

    // Empty password keeps Replace everything disabled.
    expect(passwordInput).toHaveAttribute("type", "password");
    expect(confirmButton).toBeDisabled();

    // Eye toggle reveals and hides the import password.
    fireEvent.click(screen.getByLabelText("Show password"));
    expect(passwordInput).toHaveAttribute("type", "text");
    fireEvent.click(screen.getByLabelText("Hide password"));
    expect(passwordInput).toHaveAttribute("type", "password");

    // Wrong password keeps the dialog open with inline error (no need to re-pick file).
    importData.mockRejectedValueOnce("Wrong password or damaged backup.");
    fireEvent.change(passwordInput, { target: { value: "wrong-password" } });
    expect(confirmButton).toBeEnabled();
    fireEvent.click(confirmButton);

    await waitFor(() => {
      expect(
        screen.getByText("Wrong password or damaged backup.")
      ).toBeInTheDocument();
    });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(onError).not.toHaveBeenCalledWith(expect.any(String));
    expect(onDataReplaced).not.toHaveBeenCalled();

    // Retrying with the right password succeeds immediately without re-picking the file.
    importData.mockResolvedValueOnce({ ...CLEAN_IMPORT_SUMMARY });
    fireEvent.change(passwordInput, { target: { value: "right-password" } });
    fireEvent.keyDown(passwordInput, { key: "Enter" });

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(importData).toHaveBeenNthCalledWith(1, payload, "wrong-password");
    expect(importData).toHaveBeenNthCalledWith(2, payload, "right-password");
    expect(onDataReplaced).toHaveBeenCalledTimes(1);
    expect(
      screen.getByText(/Backup imported successfully\./i)
    ).toBeInTheDocument();
  });

  it("dismisses the import confirmation dialog on Cancel or Escape without importing", async () => {
    const { container, onDataReplaced } = await openDataTab();
    const file = makeJsonFile("cancel_me.json", "{}");
    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;

    inspectBackup.mockResolvedValueOnce({ encrypted: false });
    fireEvent.change(fileInput, { target: { files: [file] } });
    await waitFor(() => {
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    inspectBackup.mockResolvedValueOnce({ encrypted: false });
    fireEvent.change(fileInput, { target: { files: [file] } });
    await waitFor(() => {
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });

    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(importData).not.toHaveBeenCalled();
    expect(onDataReplaced).not.toHaveBeenCalled();
  });
});
