import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "../types";

const { exportPackToFile } = vi.hoisted(() => ({
  exportPackToFile: vi.fn(),
}));

vi.mock("../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../api/packs")>("../api/packs");
  return {
    ...actual,
    exportPackToFile,
  };
});

import ShareExportDialog from "./ShareExportDialog";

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
  {
    id: "ws-2",
    name: "Orion Core",
    color: "#6366f1",
    icon: null,
    sortOrder: 1,
    createdAt: "2026-12-02T00:00:00Z",
    timerResetAt: 0,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
});

describe("ShareExportDialog", () => {
  it("initializes with Scripts and Env var keys checked, Tasks unchecked, and Portable stubs selected", () => {
    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    expect(screen.getByLabelText("Learn Guitar")).toBeChecked();
    expect(screen.getByLabelText("Orion Core")).not.toBeChecked();

    expect(screen.getByLabelText(/Scripts/i)).toBeChecked();
    expect(screen.getByLabelText(/Environment variable keys/i)).toBeChecked();
    expect(screen.getByLabelText(/Tasks/i)).not.toBeChecked();

    expect(screen.getByLabelText(/Portable stubs/i)).toBeChecked();
    expect(screen.getByLabelText(/Include full paths/i)).not.toBeChecked();
    expect(screen.getByLabelText(/Exclude local items/i)).not.toBeChecked();
  });

  it("disables export until at least one workspace is selected and submits single-select with suggested name", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();
    const onError = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={onError}
      />
    );

    const exportBtn = screen.getByRole("button", { name: /Export pack/i });
    expect(exportBtn).toBeDisabled();

    fireEvent.click(screen.getByLabelText("Learn Guitar"));
    expect(exportBtn).toBeEnabled();

    fireEvent.click(exportBtn);

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: true,
        includeEnvKeys: true,
        includeTasks: false,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar"
    );
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("submits multi-select with null suggested name and customized options", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\orion-workspaces.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    fireEvent.click(screen.getByLabelText("Orion Core"));
    fireEvent.click(screen.getByLabelText(/Scripts/i));
    fireEvent.click(screen.getByLabelText(/Tasks/i));
    fireEvent.click(screen.getByLabelText(/Exclude local items/i));

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\orion-workspaces.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1", "ws-2"],
      {
        includeScripts: false,
        includeEnvKeys: true,
        includeTasks: true,
        localPathMode: "exclude",
      },
      null
    );
  });

  it("closes quietly on save-dialog cancel and surfaces backend errors", async () => {
    const onCancel = vi.fn();
    const onExported = vi.fn();
    const onError = vi.fn();

    exportPackToFile.mockResolvedValueOnce(null);
    const { rerender } = render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={onCancel}
        onExported={onExported}
        onError={onError}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));
    await waitFor(() => {
      expect(onCancel).toHaveBeenCalledTimes(1);
    });
    expect(onExported).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalledWith(expect.any(String));

    onCancel.mockClear();
    onError.mockClear();
    exportPackToFile.mockRejectedValueOnce("disk full");
    rerender(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={onCancel}
        onExported={onExported}
        onError={onError}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));
    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith("disk full");
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
