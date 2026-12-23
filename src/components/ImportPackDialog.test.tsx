import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PackImportSummary, PackPreview } from "../api/packs";

const { previewWorkspacePack, importWorkspacePack } = vi.hoisted(() => ({
  previewWorkspacePack: vi.fn(),
  importWorkspacePack: vi.fn(),
}));

vi.mock("../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../api/packs")>(
    "../api/packs"
  );
  return {
    ...actual,
    previewWorkspacePack,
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
  it("lists all workspaces checked by default, flags duplicates, and expands the scripts review list", () => {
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
    const duplicateCheckbox = screen.getByLabelText("Existing Hub");
    expect(guitarCheckbox).toBeChecked();
    expect(duplicateCheckbox).toBeChecked();

    // Duplicate badge is shown clearly (without alarming "Conflict" copy) and defaults to Merge missing items.
    expect(screen.getByText(/^Duplicate$/i)).toBeInTheDocument();
    expect(screen.queryByText(/^Conflict$/i)).not.toBeInTheDocument();
    const duplicateSelect = screen.getByLabelText(
      /Duplicate action for Existing Hub/i
    ) as HTMLSelectElement;
    expect(duplicateSelect.value).toBe("merge");
    expect(
      Array.from(duplicateSelect.options).map((o) => [o.value, o.text])
    ).toEqual([
      ["merge", "Merge missing items"],
      ["copy", "Import as copy"],
      ["skip", "Skip"],
    ]);

    // Scripts review notice shows count and expands titles + types on click.
    expect(screen.getByText(/contains 2 scripts/i)).toBeInTheDocument();
    expect(screen.queryByText("Metronome")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Show scripts/i }));
    expect(screen.getByText("Metronome")).toBeInTheDocument();
    expect(screen.getByText("Mac Sync")).toBeInTheDocument();
    expect(screen.getByText("Python")).toBeInTheDocument();
    expect(screen.getByText("zsh")).toBeInTheDocument();
  });

  it("submits per-workspace duplicate choices (defaulting to merge) and supports Apply to all duplicates", async () => {
    const multiConflictPreview: PackPreview = {
      ...READY_PREVIEW,
      workspaces: [
        READY_PREVIEW.workspaces[0],
        READY_PREVIEW.workspaces[1],
        {
          packWorkspaceId: "pw-3",
          name: "Work Hub",
          color: "#6366f1",
          icon: null,
          resourceCount: 2,
          scriptCount: 0,
          taskCount: 0,
          envVarCount: 1,
          conflict: true,
          existingWorkspaceId: "local-2",
          existingWorkspaceName: "Work Hub",
        },
      ],
    };
    importWorkspacePack.mockResolvedValueOnce(SAMPLE_SUMMARY);
    const onCompleted = vi.fn();

    render(
      <ImportPackDialog
        fileName="guitar.orionpack"
        fileText="RAW_PACK_TEXT"
        preview={multiConflictPreview}
        onCancel={vi.fn()}
        onCompleted={onCompleted}
        onError={vi.fn()}
      />
    );

    const applyAll = screen.getByLabelText(
      /Apply to all duplicates/i
    ) as HTMLSelectElement;
    expect(
      screen.queryByLabelText(/Apply to all conflicts/i)
    ).not.toBeInTheDocument();
    const existingSelect = screen.getByLabelText(
      /Duplicate action for Existing Hub/i
    ) as HTMLSelectElement;
    const workSelect = screen.getByLabelText(
      /Duplicate action for Work Hub/i
    ) as HTMLSelectElement;

    expect(applyAll.value).toBe("merge");
    expect(existingSelect.value).toBe("merge");
    expect(workSelect.value).toBe("merge");

    // Apply "copy" to all duplicates in one action.
    fireEvent.change(applyAll, { target: { value: "copy" } });
    expect(existingSelect.value).toBe("copy");
    expect(workSelect.value).toBe("copy");

    // Override a single duplicate to "skip"; apply-all reflects mixed state.
    fireEvent.change(workSelect, { target: { value: "skip" } });
    expect(existingSelect.value).toBe("copy");
    expect(workSelect.value).toBe("skip");
    expect(applyAll.value).toBe("");

    // Uncheck non-duplicate workspace? Keep all checked and confirm.
    fireEvent.click(screen.getByRole("button", { name: /Import/i }));

    await waitFor(() => {
      expect(importWorkspacePack).toHaveBeenCalledWith(
        "RAW_PACK_TEXT",
        [
          {
            packWorkspaceId: "pw-1",
            include: true,
            conflictAction: "merge",
          },
          {
            packWorkspaceId: "pw-2",
            include: true,
            conflictAction: "copy",
          },
          {
            packWorkspaceId: "pw-3",
            include: true,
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

  it("prompts for password up front on encrypted files, reports wrong password inline, and unlocks for import", async () => {
    const onError = vi.fn();
    previewWorkspacePack
      .mockRejectedValueOnce("The password is wrong, or the file is damaged.")
      .mockResolvedValueOnce({
        ...READY_PREVIEW,
        fileKind: "fullBackup",
      });
    importWorkspacePack.mockResolvedValueOnce({
      ...SAMPLE_SUMMARY,
      workspacesMerged: 1,
      workspacesSkipped: 0,
      firstWorkspaceId: "local-1",
    });

    render(
      <ImportPackDialog
        fileName="secret-backup.json"
        fileText="ENCRYPTED_ENVELOPE"
        preview={{
          status: "needsPassword",
          fileKind: null,
          sourceOs: null,
          exportedAt: null,
          workspaces: [],
          scripts: [],
        }}
        onCancel={vi.fn()}
        onCompleted={vi.fn()}
        onError={onError}
      />
    );

    const passwordInput = screen.getByLabelText("Password");
    const unlockBtn = screen.getByRole("button", { name: /Unlock/i });
    expect(unlockBtn).toBeDisabled();

    // Wrong password shows inline error and never imports.
    fireEvent.change(passwordInput, { target: { value: "wrong-pw" } });
    fireEvent.click(unlockBtn);

    await waitFor(() => {
      expect(
        screen.getByText(/The password is wrong, or the file is damaged/i)
      ).toBeInTheDocument();
    });
    expect(importWorkspacePack).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();

    // Right password unlocks into full-backup additive preview.
    fireEvent.change(passwordInput, { target: { value: "right-pw" } });
    fireEvent.click(unlockBtn);

    await waitFor(() => {
      expect(previewWorkspacePack).toHaveBeenLastCalledWith(
        "ENCRYPTED_ENVELOPE",
        "right-pw"
      );
      expect(screen.getByLabelText("Learn Guitar")).toBeChecked();
    });
    expect(screen.getByText(/Personal backup/i)).toBeInTheDocument();
    expect(
      screen.getByText(/environment variable values intact/i)
    ).toBeInTheDocument();

    // Confirming passes the unlocked password through to importWorkspacePack.
    fireEvent.click(screen.getByRole("button", { name: /Import/i }));
    await waitFor(() => {
      expect(importWorkspacePack).toHaveBeenCalledWith(
        "ENCRYPTED_ENVELOPE",
        [
          {
            packWorkspaceId: "pw-1",
            include: true,
            conflictAction: "merge",
          },
          {
            packWorkspaceId: "pw-2",
            include: true,
            conflictAction: "merge",
          },
        ],
        "right-pw"
      );
    });
  });

  it("cancels on Cancel or Escape without importing", () => {
    const onCancel = vi.fn();
    render(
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
  });
});
