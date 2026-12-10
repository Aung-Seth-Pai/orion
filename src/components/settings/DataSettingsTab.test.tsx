import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "../../types";

const {
  exportPackToFile,
  scanPackExport,
  previewWorkspacePack,
  importWorkspacePack,
} = vi.hoisted(() => ({
  exportPackToFile: vi.fn(),
  scanPackExport: vi.fn(),
  previewWorkspacePack: vi.fn(),
  importWorkspacePack: vi.fn(),
}));

vi.mock("../../api/settings", () => ({
  exportBackupToFile: vi.fn(),
  importData: vi.fn(),
  inspectBackup: vi.fn(),
}));

vi.mock("../../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../../api/packs")>("../../api/packs");
  return {
    ...actual,
    exportPackToFile,
    scanPackExport,
    previewWorkspacePack,
    importWorkspacePack,
  };
});

import DataSettingsTab from "./DataSettingsTab";

const WORKSPACES: Workspace[] = [
  {
    id: "ws-1",
    name: "Learn Guitar",
    color: "#38bdf8",
    icon: null,
    sortOrder: 0,
    createdAt: "2026-12-01T00:00:00Z",
    timerResetAt: 0,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  scanPackExport.mockResolvedValue([]);
});

describe("DataSettingsTab Personal Backup and Share Workspaces split", () => {
  it("renders distinct Personal Backup and Share Workspaces sections with separate actions", () => {
    render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        workspaces={WORKSPACES}
      />
    );

    expect(
      screen.getByRole("heading", { name: "Personal Backup" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Share Workspaces" })
    ).toBeInTheDocument();

    expect(
      screen.getByRole("button", { name: "Export data backup" })
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "Import data…" })).toBeEnabled();

    expect(
      screen.getByRole("button", { name: "Export selected…" })
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "Import shared pack…" })
    ).toBeEnabled();
  });

  it("opens ImportPackDialog from Import shared pack… and notifies onPackImported with firstWorkspaceId", async () => {
    const onPackImported = vi.fn();
    const packPayload = JSON.stringify({
      orionExport: "workspace-pack",
      packVersion: 1,
      workspaces: [{ id: "pw-1", name: "Synth Lab" }],
    });
    const file = new File([packPayload], "synth-lab.orionpack", {
      type: "application/json",
    });
    if (typeof file.text !== "function") {
      Object.defineProperty(file, "text", {
        value: () => Promise.resolve(packPayload),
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
          color: "#38bdf8",
          icon: null,
          resourceCount: 2,
          scriptCount: 0,
          taskCount: 0,
          envVarCount: 1,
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
      resourcesAdded: 2,
      resourcesSkipped: 0,
      scriptsAdded: 0,
      scriptsSkipped: 0,
      tasksAdded: 0,
      tasksSkipped: 0,
      envVarsAdded: 1,
      envVarsSkipped: 0,
      envVarsNeedingValues: 1,
      skippedItems: [],
      unrunnableScripts: [],
      unrunnableCount: 0,
      unrunnableTypes: [],
      firstWorkspaceId: "new-ws-99",
    });

    const { container } = render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        onPackImported={onPackImported}
        workspaces={WORKSPACES}
      />
    );

    const fileInputs = container.querySelectorAll('input[type="file"]');
    expect(fileInputs.length).toBe(2);
    const packInput = fileInputs[1] as HTMLInputElement;
    expect(packInput.accept).toContain(".orionpack");

    fireEvent.change(packInput, { target: { files: [file] } });

    await waitFor(() => {
      expect(previewWorkspacePack).toHaveBeenCalledWith(packPayload);
    });
    await waitFor(() => {
      expect(
        screen.getByRole("dialog", { name: "Import shared pack" })
      ).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Import workspace" }));
    await waitFor(() => {
      expect(screen.getByText(/Import complete/i)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Open workspace/i }));
    expect(onPackImported).toHaveBeenCalledWith("new-ws-99");
  });

  it("opens ShareExportDialog from Export selected… and reports saved pack path", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");

    render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        workspaces={WORKSPACES}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "Export selected…" }));
    expect(
      screen.getByRole("dialog", { name: "Share workspaces" })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByLabelText("Learn Guitar"));
    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(
        screen.getByText("Shared pack saved to C:\\packs\\learn-guitar.orionpack")
      ).toBeInTheDocument();
    });
  });
});
