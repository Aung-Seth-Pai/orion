import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PackImportSummary, PackPreview } from "../api/packs";

const { importWorkspacePack } = vi.hoisted(() => ({
  importWorkspacePack: vi.fn(),
}));

vi.mock("../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../api/packs")>(
    "../api/packs"
  );
  return {
    ...actual,
    importWorkspacePack,
  };
});

import ImportPackDialog from "./ImportPackDialog";

const READY_PREVIEW: PackPreview = {
  status: "ready",
  fileKind: "workspacePack",
  sourceOs: "macos",
  exportedAt: "2026-12-10 12:00:00",
  workspaces: [
    {
      packWorkspaceId: "pw-1",
      name: "Learn Guitar",
      color: "#38bdf8",
      icon: "music",
      resourceCount: 3,
      scriptCount: 2,
      taskCount: 1,
      envVarCount: 2,
      conflict: false,
      existingWorkspaceId: null,
      existingWorkspaceName: null,
    },
    {
      packWorkspaceId: "pw-2",
      name: "Existing Hub",
      color: "#f43f5e",
      icon: null,
      resourceCount: 1,
      scriptCount: 0,
      taskCount: 0,
      envVarCount: 0,
      conflict: true,
      existingWorkspaceId: "local-1",
      existingWorkspaceName: "Existing Hub",
    },
  ],
  scripts: [
    {
      workspaceId: "pw-1",
      workspaceName: "Learn Guitar",
      title: "Metronome",
      scriptType: "python",
      runnable: true,
      scriptLabel: "Python",
    },
    {
      workspaceId: "pw-1",
      workspaceName: "Learn Guitar",
      title: "Mac Sync",
      scriptType: "zsh",
      runnable: false,
      scriptLabel: "zsh",
    },
  ],
};

const SAMPLE_SUMMARY: PackImportSummary = {
  workspacesAdded: 1,
  workspacesMerged: 0,
  workspacesSkipped: 1,
  resourcesAdded: 3,
  resourcesSkipped: 1,
  scriptsAdded: 2,
  scriptsSkipped: 0,
  tasksAdded: 1,
  tasksSkipped: 0,
  envVarsAdded: 2,
  envVarsSkipped: 0,
  envVarsNeedingValues: 2,
  skippedItems: [
    {
      kind: "resource",
      title: "Bad Link",
      reason: "Links must use http://, https://, file://, or a portable file: stub",
    },
    {
      kind: "workspace",
      title: "Existing Hub",
      reason: "A workspace with this name already exists",
    },
  ],
  unrunnableScripts: ["Mac Sync"],
  unrunnableCount: 1,
  unrunnableTypes: ["zsh"],
  firstWorkspaceId: "minted-ws-1",
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe("ImportPackDialog", () => {
  it("lists all workspaces checked by default, flags conflicts, and expands the scripts review list", () => {
    render(
      <ImportPackDialog
        fileName="guitar.orionpack"
        fileText='{"orionExport":"workspace-pack"}'
        preview={READY_PREVIEW}
        onCancel={vi.fn()}
        onCompleted={vi.fn()}
        onError={vi.fn()}
      />
    );

    expect(
      screen.getByRole("dialog", { name: "Import shared pack" })
    ).toBeInTheDocument();
    expect(screen.getByText("guitar.orionpack")).toBeInTheDocument();

    const guitarCheckbox = screen.getByLabelText("Learn Guitar");
    const conflictCheckbox = screen.getByLabelText("Existing Hub");
    expect(guitarCheckbox).toBeChecked();
    expect(conflictCheckbox).toBeChecked();

    // Conflict flag is shown clearly.
    expect(screen.getByText(/Conflict/i)).toBeInTheDocument();
    expect(screen.getByText(/Will skip/i)).toBeInTheDocument();

    // Scripts review notice shows count and expands titles + types on click.
    expect(screen.getByText(/contains 2 scripts/i)).toBeInTheDocument();
    expect(screen.queryByText("Metronome")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Show scripts/i }));
    expect(screen.getByText("Metronome")).toBeInTheDocument();
    expect(screen.getByText("Mac Sync")).toBeInTheDocument();
    expect(screen.getByText("Python")).toBeInTheDocument();
    expect(screen.getByText("zsh")).toBeInTheDocument();
  });

  it("submits selected workspace choices, displays the post-import summary, and reports completion", async () => {
    importWorkspacePack.mockResolvedValueOnce(SAMPLE_SUMMARY);
    const onCompleted = vi.fn();

    render(
      <ImportPackDialog
        fileName="guitar.orionpack"
        fileText="RAW_PACK_TEXT"
        preview={READY_PREVIEW}
        onCancel={vi.fn()}
        onCompleted={onCompleted}
        onError={vi.fn()}
      />
    );

    // Uncheck the conflicting workspace before confirming.
    fireEvent.click(screen.getByLabelText("Existing Hub"));
    fireEvent.click(screen.getByRole("button", { name: /Import/i }));

    await waitFor(() => {
      expect(importWorkspacePack).toHaveBeenCalledWith(
        "RAW_PACK_TEXT",
        [
          {
            packWorkspaceId: "pw-1",
            include: true,
            conflictAction: "skip",
          },
          {
            packWorkspaceId: "pw-2",
            include: false,
            conflictAction: "skip",
          },
        ],
        null
      );
    });

    // Post-import summary renders counts, env vars needing values, skip reasons, and unrunnable scripts.
    await waitFor(() => {
      expect(screen.getByText(/Import complete/i)).toBeInTheDocument();
    });
    expect(screen.getByText(/2 variables need values/i)).toBeInTheDocument();
    expect(screen.getByText(/Bad Link/i)).toBeInTheDocument();
    expect(screen.getByText(/Mac Sync/i)).toBeInTheDocument();

    expect(onCompleted).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Open workspace/i }));
    expect(onCompleted).toHaveBeenCalledWith(SAMPLE_SUMMARY);
  });

  it("cancels on Cancel or Escape without importing and handles needsPassword previews", () => {
    const onCancel = vi.fn();
    const { rerender } = render(
      <ImportPackDialog
        fileName="guitar.orionpack"
        fileText="RAW_PACK_TEXT"
        preview={READY_PREVIEW}
        onCancel={onCancel}
        onCompleted={vi.fn()}
        onError={vi.fn()}
      />
    );

    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(importWorkspacePack).not.toHaveBeenCalled();

    rerender(
      <ImportPackDialog
        fileName="secret.orionpack"
        fileText="ENC_TEXT"
        preview={{
          status: "needsPassword",
          fileKind: null,
          sourceOs: null,
          exportedAt: null,
          workspaces: [],
          scripts: [],
        }}
        onCancel={onCancel}
        onCompleted={vi.fn()}
        onError={vi.fn()}
      />
    );

    expect(screen.getByText(/encrypted/i)).toBeInTheDocument();
  });
});
