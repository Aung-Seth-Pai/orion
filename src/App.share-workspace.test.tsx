import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "./types";

const {
  getWorkspaces,
  getAllWorkspaceTimes,
  getSettings,
  getResources,
  getWorkspaceTime,
  getTasks,
  getScripts,
  exportPackToFile,
  scanPackExport,
  previewWorkspacePack,
  importWorkspacePack,
  listen,
} = vi.hoisted(() => ({
  getWorkspaces: vi.fn(),
  getAllWorkspaceTimes: vi.fn(),
  getSettings: vi.fn(),
  getResources: vi.fn(),
  getWorkspaceTime: vi.fn(),
  getTasks: vi.fn(),
  getScripts: vi.fn(),
  exportPackToFile: vi.fn(),
  scanPackExport: vi.fn(),
  previewWorkspacePack: vi.fn(),
  importWorkspacePack: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "main" }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen,
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: vi.fn().mockResolvedValue("0.7.0"),
}));

vi.mock("./api/workspaces", () => ({
  getWorkspaces,
  createWorkspace: vi.fn(),
  updateWorkspace: vi.fn(),
  deleteWorkspace: vi.fn(),
  reorderWorkspaces: vi.fn(),
}));

vi.mock("./api/timers", () => ({
  getAllWorkspaceTimes,
  getWorkspaceTime,
  logTimerSession: vi.fn(),
  resetWorkspaceTime: vi.fn(),
}));

vi.mock("./api/settings", () => ({
  getSettings,
  updateSetting: vi.fn(),
  exportBackupToFile: vi.fn(),
  inspectBackup: vi.fn(),
  importData: vi.fn(),
  setSpotlightShortcut: vi.fn(),
}));

vi.mock("./api/resources", () => ({
  getResources,
  createResource: vi.fn(),
  updateResource: vi.fn(),
  deleteResource: vi.fn(),
  launchResource: vi.fn(),
  reorderResources: vi.fn(),
  suggestResources: vi.fn(),
  findResourceByTarget: vi.fn(),
}));

vi.mock("./api/tasks", () => ({
  getTasks,
  createTask: vi.fn(),
  updateTaskStatus: vi.fn(),
  deleteTask: vi.fn(),
}));

vi.mock("./api/scripts", () => ({
  getScripts,
  createScript: vi.fn(),
  updateScript: vi.fn(),
  deleteScript: vi.fn(),
  executeScript: vi.fn(),
  reorderScripts: vi.fn(),
}));

vi.mock("./api/packs", async () => {
  const actual = await vi.importActual<typeof import("./api/packs")>("./api/packs");
  return {
    ...actual,
    exportPackToFile,
    scanPackExport,
    previewWorkspacePack,
    importWorkspacePack,
  };
});

import App from "./App";

const WORKSPACES: Workspace[] = [
  {
    id: "ws-guitar",
    name: "Learn Guitar",
    color: "#38bdf8",
    icon: null,
    sortOrder: 0,
    createdAt: "2026-12-01T00:00:00Z",
    timerResetAt: 0,
  },
  {
    id: "ws-work",
    name: "Work Hub",
    color: "#6366f1",
    icon: null,
    sortOrder: 1,
    createdAt: "2026-12-02T00:00:00Z",
    timerResetAt: 0,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  listen.mockResolvedValue(() => {});
  getWorkspaces.mockResolvedValue(WORKSPACES);
  getAllWorkspaceTimes.mockResolvedValue({ "ws-guitar": 0, "ws-work": 0 });
  getSettings.mockResolvedValue({});
  getResources.mockResolvedValue([]);
  getWorkspaceTime.mockResolvedValue(0);
  getTasks.mockResolvedValue([]);
  getScripts.mockResolvedValue([]);
  scanPackExport.mockResolvedValue([]);
});

describe("App workspace header Share workspace action", () => {
  it("opens ShareExportDialog pre-selected to the active workspace and shows a toast on export", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");

    render(<App />);

    const shareButton = await screen.findByRole("button", {
      name: "Share workspace…",
    });
    fireEvent.click(shareButton);

    expect(
      screen.getByRole("dialog", { name: "Share workspaces" })
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Learn Guitar")).toBeChecked();
    expect(screen.getByLabelText("Work Hub")).not.toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(
        screen.getByText("Shared pack saved to C:\\packs\\learn-guitar.orionpack")
      ).toBeInTheDocument();
    });
  });

  it("reloads workspaces and selects the first imported workspace after completing a shared pack import", async () => {
    const importedWs: Workspace = {
      id: "ws-imported",
      name: "Synth Lab",
      color: "#22c55e",
      icon: null,
      sortOrder: 2,
      createdAt: "2026-12-10T00:00:00Z",
      timerResetAt: 0,
    };

    const packText = JSON.stringify({
      orionExport: "workspace-pack",
      packVersion: 1,
      workspaces: [{ id: "pw-1", name: "Synth Lab" }],
    });
    const file = new File([packText], "synth-lab.orionpack", {
      type: "application/json",
    });
    if (typeof file.text !== "function") {
      Object.defineProperty(file, "text", {
        value: () => Promise.resolve(packText),
      });
    }

    previewWorkspacePack.mockResolvedValueOnce({
      status: "ready",
      fileKind: "workspacePack",
      sourceOs: "windows",
      exportedAt: "2026-12-10 12:00:00",
      workspaces: [
        {
          packWorkspaceId: "pw-1",
          name: "Synth Lab",
          color: "#22c55e",
          icon: null,
          resourceCount: 1,
          scriptCount: 0,
          taskCount: 0,
          envVarCount: 0,
          conflict: false,
          existingWorkspaceId: null,
          existingWorkspaceName: null,
        },
      ],
      scripts: [],
    });
    importWorkspacePack.mockResolvedValueOnce({
      workspacesAdded: 1,
      workspacesMerged: 0,
      workspacesSkipped: 0,
      resourcesAdded: 1,
      resourcesSkipped: 0,
      scriptsAdded: 0,
      scriptsSkipped: 0,
      tasksAdded: 0,
      tasksSkipped: 0,
      envVarsAdded: 0,
      envVarsSkipped: 0,
      envVarsNeedingValues: 0,
      skippedItems: [],
      unrunnableScripts: [],
      unrunnableCount: 0,
      unrunnableTypes: [],
      firstWorkspaceId: "ws-imported",
    });

    const { container } = render(<App />);
    await screen.findByRole("button", { name: "Share workspace…" });

    // Open Settings -> Data
    fireEvent.click(screen.getByRole("button", { name: /Settings/i }));
    fireEvent.click(screen.getByRole("button", { name: "Data" }));

    const fileInputs = container.querySelectorAll('input[type="file"]');
    const packInput = fileInputs[1] as HTMLInputElement;
    fireEvent.change(packInput, { target: { files: [file] } });

    await waitFor(() => {
      expect(
        screen.getByRole("dialog", { name: "Import shared pack" })
      ).toBeInTheDocument();
    });

    getWorkspaces.mockResolvedValueOnce([...WORKSPACES, importedWs]);
    fireEvent.click(screen.getByRole("button", { name: "Import workspace" }));

    await waitFor(() => {
      expect(screen.getByText(/Import complete/i)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Open workspace" }));

    // Settings closes and the newly imported workspace is selected as active.
    await waitFor(() => {
      expect(getResources).toHaveBeenCalledWith("ws-imported");
    });
    expect(
      screen.getByRole("heading", { name: "Synth Lab" })
    ).toBeInTheDocument();
  });
});
