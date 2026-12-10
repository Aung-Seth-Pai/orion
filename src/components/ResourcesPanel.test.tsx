import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Resource, TimerController, Workspace } from "../types";
import type { PlatformInfo } from "../utils/platform";

const {
  getResources,
  createResource,
  updateResource,
  deleteResource,
  launchResource,
  reorderResources,
  suggestResources,
  findResourceByTarget,
  getWorkspaceTime,
  resetWorkspaceTime,
  getTasks,
  getScripts,
  invoke,
  confirmDialog,
  writeText,
} = vi.hoisted(() => ({
  getResources: vi.fn(),
  createResource: vi.fn(),
  updateResource: vi.fn(),
  deleteResource: vi.fn(),
  launchResource: vi.fn(),
  reorderResources: vi.fn(),
  suggestResources: vi.fn(),
  findResourceByTarget: vi.fn(),
  getWorkspaceTime: vi.fn(),
  resetWorkspaceTime: vi.fn(),
  getTasks: vi.fn(),
  getScripts: vi.fn(),
  invoke: vi.fn(),
  confirmDialog: vi.fn(),
  writeText: vi.fn(),
}));

vi.mock("../api/resources", () => ({
  getResources,
  createResource,
  updateResource,
  deleteResource,
  launchResource,
  reorderResources,
  suggestResources,
  findResourceByTarget,
}));

vi.mock("../api/timers", () => ({
  getWorkspaceTime,
  resetWorkspaceTime,
}));

vi.mock("../api/tasks", () => ({
  getTasks,
  createTask: vi.fn(),
  updateTaskStatus: vi.fn(),
  deleteTask: vi.fn(),
}));

vi.mock("../api/scripts", () => ({
  getScripts,
  createScript: vi.fn(),
  updateScript: vi.fn(),
  deleteScript: vi.fn(),
  executeScript: vi.fn(),
  reorderScripts: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: confirmDialog,
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText,
}));

import { loadPlatform } from "../utils/platform";
import ResourcesPanel from "./ResourcesPanel";

const WORKSPACE: Workspace = {
  id: "ws-1",
  name: "Docs",
  color: "#6366f1",
  icon: null,
  sortOrder: 0,
  createdAt: "2026-12-01T00:00:00Z",
  timerResetAt: 0,
};

const TIMER: TimerController = {
  states: {},
  pomodoroSeconds: 1500,
  logVersion: 0,
  markChanged: vi.fn(),
  start: vi.fn(),
  stop: vi.fn(),
  reset: vi.fn(),
};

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

beforeEach(async () => {
  vi.clearAllMocks();
  getResources.mockResolvedValue([]);
  getWorkspaceTime.mockResolvedValue(0);
  getTasks.mockResolvedValue([]);
  getScripts.mockResolvedValue([]);
  suggestResources.mockResolvedValue([]);
  findResourceByTarget.mockResolvedValue(null);
  invoke.mockResolvedValueOnce(WINDOWS_PLATFORM);
  await loadPlatform();
});

describe("ResourcesPanel browser dropdown and profile field", () => {
  it("labels default with the current global browser and offers System default then specific browsers", async () => {
    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Add resource/i }));
    await waitFor(() => expect(getResources).toHaveBeenCalled());

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    const optionTexts = Array.from(select.options).map((o) => o.text);
    const optionValues = Array.from(select.options).map((o) => o.value);

    expect(optionValues).toEqual(["default", "system", "chrome", "edge", "firefox"]);
    expect(optionTexts).toEqual([
      "Global default (Chrome)",
      "System default",
      "Chrome",
      "Edge",
      "Firefox",
    ]);
  });

  it("hides the profile field when on default or system without deleting the entered profile value", async () => {
    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Add resource/i }));
    await waitFor(() => expect(getResources).toHaveBeenCalled());
    const select = screen.getByRole("combobox") as HTMLSelectElement;

    // On default, profile input is hidden (not merely disabled).
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    // Selecting Chrome reveals the profile field.
    fireEvent.change(select, { target: { value: "chrome" } });
    const profileInput = screen.getByPlaceholderText(/Profile/i);
    expect(profileInput).toBeInTheDocument();
    fireEvent.change(profileInput, { target: { value: "Profile 2" } });

    // Switching to System default hides the field.
    fireEvent.change(select, { target: { value: "system" } });
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    // Switching to Global default keeps it hidden.
    fireEvent.change(select, { target: { value: "default" } });
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    // Switching back to Chrome restores the entered profile value.
    fireEvent.change(select, { target: { value: "chrome" } });
    expect(screen.getByPlaceholderText(/Profile/i)).toHaveValue("Profile 2");
  });

  it("preserves stored profileName when editing an existing link from Chrome to Global default", async () => {
    const existing: Resource = {
      id: "res-1",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "GitHub",
      targetPath: "https://github.com",
      preferredApp: "chrome",
      profileName: "Work",
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };
    getResources.mockResolvedValue([existing]);
    updateResource.mockResolvedValue({
      ...existing,
      preferredApp: "default",
      profileName: "Work",
    });

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="firefox"
      />
    );

    await screen.findByText("GitHub");
    fireEvent.click(screen.getByTitle("Edit resource"));

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("chrome");
    expect(screen.getByPlaceholderText(/Profile/i)).toHaveValue("Work");

    // Switch to Global default (Firefox) -> profile field hides without wiping stored value.
    fireEvent.change(select, { target: { value: "default" } });
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Save$/i }));

    await waitFor(() => {
      expect(updateResource).toHaveBeenCalledTimes(1);
    });
    const [updatedId, patch] = updateResource.mock.calls[0];
    expect(updatedId).toBe("res-1");
    expect(patch.preferredApp).toBe("default");
    // Must omit profileName so the stored DB value is NOT overwritten or deleted.
    expect(patch).not.toHaveProperty("profileName");
  });
});
