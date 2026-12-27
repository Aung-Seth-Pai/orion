import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Resource, Workspace } from "../../types";

const { invokeMock, listenMock, emitMock, getVersionMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
  emitMock: vi.fn(),
  getVersionMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "main" }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
  emit: emitMock,
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: getVersionMock,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-updater", () => ({
  check: vi.fn(),
}));

import App from "../../App";

const WORKSPACE: Workspace = {
  id: "ws-1",
  name: "Daily",
  color: "#6366f1",
  icon: null,
  sortOrder: 0,
  createdAt: "2026-12-01T00:00:00Z",
  timerResetAt: 0,
};

const FOLDER: Resource = {
  id: "res-1",
  workspaceId: "ws-1",
  type: "folder",
  title: "Notes Folder",
  targetPath: "C:\\Users\\alex\\Notes",
  preferredApp: "default",
  profileName: null,
  sortOrder: 0,
  createdAt: "2026-12-01T00:00:00Z",
};

beforeEach(() => {
  vi.clearAllMocks();
  listenMock.mockResolvedValue(() => {});
  emitMock.mockResolvedValue(undefined);
  getVersionMock.mockResolvedValue("0.8.0");
});

describe("App end-to-end Settings → Modules to Workspace UI flow", () => {
  it("starts calm (Tasks ON, Automation OFF) and updates Workspace UI immediately after toggling modules in Settings", async () => {
    const settings: Record<string, string> = {
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
    };

    invokeMock.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_workspaces":
            return [WORKSPACE];
          case "get_settings":
            return { ...settings };
          case "update_setting": {
            const key = String(args?.key ?? "");
            const value = String(args?.value ?? "");
            settings[key] = value;
            return undefined;
          }
          case "get_all_workspace_times":
            return { "ws-1": 0 };
          case "get_workspace_time":
            return 0;
          case "get_resources":
            return [FOLDER];
          case "get_tasks":
            return [
              {
                id: "t-1",
                workspaceId: "ws-1",
                title: "Review notes",
                isCompleted: false,
                createdAt: "2026-12-01T00:00:00Z",
              },
            ];
          case "get_scripts":
            if (args?.workspaceId === "ws-1") {
              return [
                {
                  id: "s-1",
                  workspaceId: "ws-1",
                  title: "Sync Notes",
                  scriptType: "python",
                  scriptContent: "print('sync')",
                  sortOrder: 0,
                  createdAt: "2026-12-01T00:00:00Z",
                },
              ];
            }
            return [
              {
                id: "s-global",
                workspaceId: null,
                title: "Global Tidy",
                scriptType: "node",
                scriptContent: "console.log('tidy')",
                sortOrder: 0,
                createdAt: "2026-12-01T00:00:00Z",
              },
            ];
          default:
            throw new Error(`Unexpected Tauri command: ${cmd}`);
        }
      }
    );

    render(<App />);

    // Fresh calm defaults: folder shows clean Open button, Tasks shown, Scripts hidden.
    const folderRow = (await screen.findByText("Notes Folder")).closest("li")!;
    expect(within(folderRow).getByRole("button", { name: /^Open$/i })).toBeEnabled();
    expect(
      within(folderRow).queryByRole("button", { name: /Open in custom IDE/i })
    ).not.toBeInTheDocument();
    expect(await screen.findByText("Review notes")).toBeInTheDocument();
    expect(screen.queryByText("Sync Notes")).not.toBeInTheDocument();

    // Open Settings → Modules, enable Automation and disable Tasks.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await waitFor(() => {
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
    });
    expect(
      screen.queryByLabelText("Default IDE Command")
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Modules" }));

    const automationSwitch = await screen.findByRole("switch", {
      name: "Automation & Developer Tools",
    });
    const tasksSwitch = screen.getByRole("switch", { name: "Tasks" });

    fireEvent.click(automationSwitch);
    await waitFor(() => {
      expect(settings["module.automation.enabled"]).toBe("true");
    });
    expect(emitMock).toHaveBeenCalledWith("orion-modules-changed", {
      tasks: true,
      automation: true,
    });
    expect(await screen.findByLabelText("Default IDE Command")).toBeEnabled();

    fireEvent.click(tasksSwitch);
    await waitFor(() => {
      expect(settings["module.tasks.enabled"]).toBe("false");
    });
    expect(emitMock).toHaveBeenCalledWith("orion-modules-changed", {
      tasks: false,
      automation: true,
    });

    // Return to workspace: Automation & Scripts appear, folder IDE/Terminal buttons appear, Tasks hidden.
    const sidebar = screen.getByRole("complementary");
    fireEvent.click(within(sidebar).getByText("Daily"));

    const updatedFolderRow = (await screen.findByText("Notes Folder")).closest("li")!;
    expect(
      within(updatedFolderRow).getByRole("button", { name: /Open in custom IDE/i })
    ).toBeEnabled();
    expect(await screen.findByText("Sync Notes")).toBeInTheDocument();
    expect(await screen.findByText("Global Tidy")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Tasks" })).not.toBeInTheDocument();
    // Focus Timer remains always-on Core.
    expect(screen.getByTitle("Start stopwatch")).toBeInTheDocument();
  });

  it("re-hydrates module states in Settings and Workspace immediately after a full Personal Backup restore", async () => {
    const settings: Record<string, string> = {
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
    };
    let workspaces: Workspace[] = [WORKSPACE];
    let resources: Resource[] = [FOLDER];
    let restored = false;

    const restoredWorkspace: Workspace = {
      id: "ws-restored",
      name: "Restored Dev",
      color: "#22c55e",
      icon: null,
      sortOrder: 0,
      createdAt: "2026-12-02T00:00:00Z",
      timerResetAt: 0,
    };
    const restoredFolder: Resource = {
      id: "res-restored",
      workspaceId: "ws-restored",
      type: "folder",
      title: "Backend Repo",
      targetPath: "C:\\Users\\alex\\backend",
      preferredApp: "default",
      profileName: null,
      sortOrder: 0,
      createdAt: "2026-12-02T00:00:00Z",
    };

    invokeMock.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_workspaces":
            return workspaces;
          case "get_settings":
            return { ...settings };
          case "update_setting": {
            const key = String(args?.key ?? "");
            const value = String(args?.value ?? "");
            settings[key] = value;
            return undefined;
          }
          case "inspect_backup":
            return { encrypted: false };
          case "import_data": {
            // Simulate backend replacing tables and running ensure_module_defaults
            // for a v0.7 developer backup containing scripts and custom IDE.
            restored = true;
            workspaces = [restoredWorkspace];
            resources = [restoredFolder];
            settings["module.tasks.enabled"] = "true";
            settings["module.automation.enabled"] = "true";
            settings["default_ide"] = "cursor";
            return {
              workspaces: 1,
              resources: 1,
              scripts: 1,
              timerLogs: 0,
              tasks: 0,
              envVars: 0,
              unrunnableScripts: [],
              unrunnableCount: 0,
              unrunnableTypes: [],
            };
          }
          case "get_all_workspace_times":
            return restored ? { "ws-restored": 0 } : { "ws-1": 0 };
          case "get_workspace_time":
            return 0;
          case "get_resources":
            return resources;
          case "get_tasks":
            return [];
          case "get_scripts":
            if (args?.workspaceId === "ws-restored") {
              return [
                {
                  id: "s-restored",
                  workspaceId: "ws-restored",
                  title: "Deploy API",
                  scriptType: "python",
                  scriptContent: "print('deploy')",
                  sortOrder: 0,
                  createdAt: "2026-12-02T00:00:00Z",
                },
              ];
            }
            return [];
          default:
            throw new Error(`Unexpected Tauri command: ${cmd}`);
        }
      }
    );

    const { container } = render(<App />);

    // Confirm initial calm defaults (Automation OFF).
    await screen.findByText("Notes Folder");

    // Navigate to Settings → Data and restore a Personal Backup.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await waitFor(() => {
      expect(screen.getByLabelText("Pomodoro Duration (minutes)")).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: "Data" }));

    const backupPayload = JSON.stringify({
      version: 2,
      exportedAt: "2026-12-01 00:00:00",
      workspaces: [],
      resources: [],
      automationScripts: [],
      timerLogs: [],
    });
    const file = new File([backupPayload], "v07_backup.json", {
      type: "application/json",
    });
    Object.defineProperty(file, "text", {
      value: () => Promise.resolve(backupPayload),
    });

    const fileInput = container.querySelector(
      'input[type="file"][accept=".json,application/json"]'
    ) as HTMLInputElement;
    expect(fileInput).not.toBeNull();
    fireEvent.change(fileInput, { target: { files: [file] } });

    await screen.findByText("Replace all data?");
    fireEvent.click(screen.getByRole("button", { name: "Replace everything" }));

    // Wait for the restored workspace list to finish reloading while staying in Settings.
    const sidebar = screen.getByRole("complementary");
    await within(sidebar).findByText("Restored Dev");

    // Without closing Settings first, switch directly to the Modules tab:
    // MainShell must have re-hydrated module state so Automation is already ON.
    fireEvent.click(screen.getByRole("button", { name: "Modules" }));
    const automationSwitch = await screen.findByRole("switch", {
      name: "Automation & Developer Tools",
    });
    await waitFor(() => {
      expect(automationSwitch).toHaveAttribute("aria-checked", "true");
    });
    expect(emitMock).toHaveBeenCalledWith("orion-modules-changed", {
      tasks: true,
      automation: true,
    });
    await waitFor(() => {
      expect(screen.getByLabelText("Default IDE Command")).toHaveValue("cursor");
    });

    // Click the restored workspace in the sidebar and confirm Automation UI is active.
    fireEvent.click(within(sidebar).getByText("Restored Dev"));
    const restoredRow = (await screen.findByText("Backend Repo")).closest("li")!;
    expect(
      within(restoredRow).getByRole("button", { name: /Open in custom IDE/i })
    ).toBeEnabled();
    expect(await screen.findByText("Deploy API")).toBeInTheDocument();
  });
});
