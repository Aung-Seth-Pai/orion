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

import { importData, inspectBackup } from "../../api/settings";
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
    expect(screen.getByText("Restore backup")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Restore backup…" })
    ).toBeEnabled();
    expect(
      screen.queryByRole("button", { name: "Import data…" })
    ).not.toBeInTheDocument();

    expect(
      screen.getByRole("button", { name: "Export selected…" })
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "Import shared pack…" })
    ).toBeEnabled();
  });

  it("restores a personal backup from Restore backup… after confirmation and surfaces pack-refusal errors", async () => {
    const onDataReplaced = vi.fn();
    const onError = vi.fn();
    const backupPayload = JSON.stringify({ version: 2, workspaces: [] });
    const backupFile = new File([backupPayload], "orion_backup.json", {
      type: "application/json",
    });
    if (typeof backupFile.text !== "function") {
      Object.defineProperty(backupFile, "text", {
        value: () => Promise.resolve(backupPayload),
      });
    }

    vi.mocked(inspectBackup).mockResolvedValueOnce({ encrypted: false });
    vi.mocked(importData).mockResolvedValueOnce({
      workspaces: 1,
      resources: 2,
      scripts: 0,
      timerLogs: 0,
      tasks: 0,
      envVars: 0,
      unrunnableScripts: [],
      unrunnableCount: 0,
      unrunnableTypes: [],
    });

    const { container } = render(
      <DataSettingsTab
        onError={onError}
        onDataReplaced={onDataReplaced}
        workspaces={WORKSPACES}
      />
    );

    const fileInputs = container.querySelectorAll('input[type="file"]');
    const backupInput = fileInputs[0] as HTMLInputElement;
    const clickSpy = vi.spyOn(backupInput, "click");

    fireEvent.click(screen.getByRole("button", { name: "Restore backup…" }));
    expect(clickSpy).toHaveBeenCalledTimes(1);

    fireEvent.change(backupInput, { target: { files: [backupFile] } });

    await waitFor(() => {
      expect(screen.getByText("Replace all data?")).toBeInTheDocument();
    });
    expect(inspectBackup).toHaveBeenCalledWith(backupPayload);

    fireEvent.click(screen.getByRole("button", { name: "Replace everything" }));

    await waitFor(() => {
      expect(importData).toHaveBeenCalledWith(backupPayload, null);
    });
    expect(onDataReplaced).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/Backup imported successfully\./i)).toBeInTheDocument();

    // Pack-refusal guard error from backend is surfaced via onError and closes dialog.
    const packPayload = JSON.stringify({
      orionExport: "workspace-pack",
      packVersion: 1,
      workspaces: [],
    });
    const packFile = new File([packPayload], "shared.orionpack", {
      type: "application/json",
    });
    if (typeof packFile.text !== "function") {
      Object.defineProperty(packFile, "text", {
        value: () => Promise.resolve(packPayload),
      });
    }
    vi.mocked(inspectBackup).mockResolvedValueOnce({ encrypted: false });
    vi.mocked(importData).mockRejectedValueOnce(
      "This is a shared workspace pack. Use Import shared pack… instead."
    );

    fireEvent.change(backupInput, { target: { files: [packFile] } });
    await waitFor(() => {
      expect(screen.getByText("Replace all data?")).toBeInTheDocument();
    });
    fireEvent.click(screen.getByRole("button", { name: "Replace everything" }));

    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith(
        "This is a shared workspace pack. Use Import shared pack… instead."
      );
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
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

  it("propagates enabled modules into ShareExportDialog and ImportPackDialog", async () => {
    const packPayload = JSON.stringify({
      orionExport: "workspace-pack",
      packVersion: 1,
      workspaces: [{ id: "pw-1", name: "Dev Kit" }],
    });
    const file = new File([packPayload], "dev-kit.orionpack", {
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
          name: "Dev Kit",
          color: "#38bdf8",
          icon: null,
          resourceCount: 1,
          scriptCount: 1,
          taskCount: 0,
          envVarCount: 1,
          conflict: false,
          existingWorkspaceId: null,
          existingWorkspaceName: null,
        },
      ],
      scripts: [
        {
          workspaceId: "pw-1",
          workspaceName: "Dev Kit",
          title: "Deploy",
          scriptType: "python",
          runnable: true,
          scriptLabel: "Python",
        },
      ],
    });

    const { container } = render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        workspaces={WORKSPACES}
        modules={{ tasks: false, automation: false }}
      />
    );

    // Export hides the entire Include section when both modules are OFF.
    fireEvent.click(screen.getByRole("button", { name: "Export selected…" }));
    expect(screen.queryByText("Include")).not.toBeInTheDocument();
    expect(scanPackExport).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    // Import shows calm disabled-module notice when Automation is OFF.
    const packInput = container.querySelectorAll('input[type="file"]')[1] as HTMLInputElement;
    fireEvent.change(packInput, { target: { files: [file] } });
    const notice = await screen.findByRole("status", {
      name: /Disabled modules notice/i,
    });
    expect(notice).toHaveTextContent(/1 script and 1 environment variable/i);
    expect(notice).toHaveTextContent(/Settings → Modules/i);
  });
});
