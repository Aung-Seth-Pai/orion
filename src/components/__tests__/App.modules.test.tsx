import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Resource, Workspace } from "../../types";

const { invokeMock, listenMock, getVersionMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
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
    expect(await screen.findByLabelText("Default IDE Command")).toBeEnabled();

    fireEvent.click(tasksSwitch);
    await waitFor(() => {
      expect(settings["module.tasks.enabled"]).toBe("false");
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
});
