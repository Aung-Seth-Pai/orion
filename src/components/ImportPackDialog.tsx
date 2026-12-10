import { useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  FileCode2,
  Loader2,
  Lock,
  Upload,
  X,
} from "lucide-react";
import { importWorkspacePack } from "../api/packs";
import type {
  PackImportSummary,
  PackPreview,
  PackPreviewWorkspace,
  WorkspaceImportChoice,
} from "../api/packs";

export interface ImportPackDialogProps {
  fileName: string;
  fileText: string;
  preview: PackPreview;
  onCancel: () => void;
  onCompleted: (summary: PackImportSummary) => void;
  onError: (message: string | null) => void;
}

function formatWorkspaceCounts(ws: PackPreviewWorkspace): string {
  const parts: string[] = [];
  if (ws.resourceCount > 0) {
    parts.push(
      `${ws.resourceCount} ${ws.resourceCount === 1 ? "item" : "items"}`
    );
  }
  if (ws.scriptCount > 0) {
    parts.push(
      `${ws.scriptCount} ${ws.scriptCount === 1 ? "script" : "scripts"}`
    );
  }
  if (ws.envVarCount > 0) {
    parts.push(
      `${ws.envVarCount} ${ws.envVarCount === 1 ? "env var" : "env vars"}`
    );
  }
  if (ws.taskCount > 0) {
    parts.push(`${ws.taskCount} ${ws.taskCount === 1 ? "task" : "tasks"}`);
  }
  return parts.length > 0 ? parts.join(" · ") : "Empty workspace";
}

export default function ImportPackDialog({
  fileName,
  fileText,
  preview,
  onCancel,
  onCompleted,
  onError,
}: ImportPackDialogProps) {
  const [selectedIds, setSelectedIds] = useState<string[]>(() =>
    preview.workspaces.map((w) => w.packWorkspaceId)
  );
  const [scriptsExpanded, setScriptsExpanded] = useState(false);
  const [importing, setImporting] = useState(false);
  const [summary, setSummary] = useState<PackImportSummary | null>(null);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);
  const selectedCount = selectedIds.length;

  function toggleWorkspace(packWorkspaceId: string) {
    setSelectedIds((prev) =>
      prev.includes(packWorkspaceId)
        ? prev.filter((id) => id !== packWorkspaceId)
        : [...prev, packWorkspaceId]
    );
  }

  async function handleConfirm() {
    if (importing || selectedCount === 0) return;
    onError(null);
    setImporting(true);
    try {
      const choices: WorkspaceImportChoice[] = preview.workspaces.map((ws) => ({
        packWorkspaceId: ws.packWorkspaceId,
        include: selectedSet.has(ws.packWorkspaceId),
        // COMPROMISE(028): Conflicts only offer Skip in this tracer bullet;
        // Merge (default), Copy, and "Apply to all conflicts" are added in
        // issues/029-conflict-merge-copy-encrypted-and-backup-import.md.
        conflictAction: "skip",
      }));
      const result = await importWorkspacePack(fileText, choices, null);
      setSummary(result);
    } catch (e) {
      onError(String(e));
    } finally {
      setImporting(false);
    }
  }

  function handleDismiss() {
    if (importing) return;
    if (summary) {
      onCompleted(summary);
    } else {
      onCancel();
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Import shared pack"
      onKeyDown={(e) => {
        if (e.key === "Escape") handleDismiss();
      }}
      className="fixed inset-0 z-50 flex items-center justify-center bg-void/70 backdrop-blur-sm"
    >
      <div className="mx-4 flex max-h-[85vh] w-full max-w-lg flex-col rounded-xl border border-rule-strong bg-surface shadow-2xl">
        <div className="flex items-start gap-3 border-b border-rule/80 px-5 py-4">
          <span
            className={`flex size-9 shrink-0 items-center justify-center rounded-full ${
              summary
                ? "bg-positive/15 text-positive-ink"
                : preview.status === "needsPassword"
                  ? "bg-caution/15 text-caution-ink"
                  : "bg-accent/15 text-accent-ink"
            }`}
          >
            {summary ? (
              <CheckCircle2 size={18} />
            ) : preview.status === "needsPassword" ? (
              <Lock size={17} />
            ) : (
              <Upload size={17} />
            )}
          </span>
          <div className="min-w-0 flex-1">
            <h3 className="text-sm font-semibold text-ink-strong">
              {summary ? "Import complete" : "Import shared pack"}
            </h3>
            <p className="mt-0.5 truncate font-mono text-xs text-ink-muted">
              {fileName}
            </p>
          </div>
          <button
            type="button"
            onClick={handleDismiss}
            disabled={importing}
            aria-label="Close"
            className="rounded p-1 text-ink-faint transition-colors hover:text-ink disabled:opacity-40"
          >
            <X size={15} />
          </button>
        </div>

        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {summary ? (
            <div className="space-y-3">
              <div className="rounded-lg border border-rule bg-raised/40 p-3 text-xs text-ink">
                <p className="font-medium text-ink-strong">Summary</p>
                <ul className="mt-2 space-y-1 text-ink-muted">
                  <li>
                    Workspaces: {summary.workspacesAdded} added
                    {summary.workspacesMerged > 0
                      ? `, ${summary.workspacesMerged} merged`
                      : ""}
                    {summary.workspacesSkipped > 0
                      ? `, ${summary.workspacesSkipped} skipped`
                      : ""}
                  </li>
                  <li>
                    Links &amp; folders: {summary.resourcesAdded} added
                    {summary.resourcesSkipped > 0
                      ? `, ${summary.resourcesSkipped} skipped`
                      : ""}
                  </li>
                  <li>
                    Scripts: {summary.scriptsAdded} added
                    {summary.scriptsSkipped > 0
                      ? `, ${summary.scriptsSkipped} skipped`
                      : ""}
                  </li>
                  <li>
                    Tasks: {summary.tasksAdded} added
                    {summary.tasksSkipped > 0
                      ? `, ${summary.tasksSkipped} skipped`
                      : ""}
                  </li>
                  <li>
                    Variables: {summary.envVarsAdded} added
                    {summary.envVarsSkipped > 0
                      ? `, ${summary.envVarsSkipped} skipped`
                      : ""}
                  </li>
                </ul>
              </div>

              {summary.envVarsNeedingValues > 0 && (
                <div className="rounded-lg border border-accent/35 bg-accent/10 px-3 py-2 text-xs text-ink">
                  {summary.envVarsNeedingValues}{" "}
                  {summary.envVarsNeedingValues === 1
                    ? "variable needs a value"
                    : "variables need values"}{" "}
                  — open Environment Variables in the workspace to fill them in.
                </div>
              )}

              {summary.unrunnableCount > 0 && (
                <div className="rounded-lg border border-caution/35 bg-caution/10 px-3 py-2 text-xs text-caution-ink">
                  {summary.unrunnableCount}{" "}
                  {summary.unrunnableTypes.join(" and ")}{" "}
                  {summary.unrunnableCount === 1 ? "script" : "scripts"} (
                  {summary.unrunnableScripts.join(", ")}) were kept verbatim but
                  cannot run on this OS.
                </div>
              )}

              {summary.skippedItems.length > 0 && (
                <div className="rounded-lg border border-rule bg-raised/30 p-3 text-xs">
                  <p className="font-medium text-ink">
                    Skipped items ({summary.skippedItems.length})
                  </p>
                  <ul className="mt-1.5 space-y-1 text-[11px] text-ink-muted">
                    {summary.skippedItems.map((item, idx) => (
                      <li key={`${item.kind}-${item.title}-${idx}`}>
                        <span className="font-medium text-ink">
                          {item.title}
                        </span>{" "}
                        <span className="text-ink-faint">({item.kind})</span> —{" "}
                        {item.reason}
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </div>
          ) : preview.status === "needsPassword" ? (
            /*
              COMPROMISE(028): Encrypted pack password prompt in Import Preview
              is deferred to
              issues/029-conflict-merge-copy-encrypted-and-backup-import.md.
            */
            <div className="rounded-lg border border-caution/40 bg-caution/10 p-3.5 text-xs leading-relaxed text-caution-ink">
              This pack is encrypted with a password. Opening encrypted packs in
              Import Preview is not yet available — export an unencrypted pack
              or wait for the next update.
            </div>
          ) : (
            <>
              <div className="space-y-2">
                <p className="text-xs font-medium text-ink">
                  Workspaces ({preview.workspaces.length})
                </p>
                {preview.workspaces.length === 0 ? (
                  <p className="rounded border border-rule bg-raised/40 px-3 py-2 text-xs text-ink-faint">
                    This pack does not contain any workspaces.
                  </p>
                ) : (
                  <div className="max-h-52 space-y-1.5 overflow-y-auto rounded-lg border border-rule bg-raised/40 p-2">
                    {preview.workspaces.map((ws) => {
                      const checked = selectedSet.has(ws.packWorkspaceId);
                      return (
                        <div
                          key={ws.packWorkspaceId}
                          className="rounded px-2 py-1.5 hover:bg-raised-hover"
                        >
                          <label className="flex cursor-pointer items-start gap-2.5 text-xs text-ink">
                            <input
                              type="checkbox"
                              aria-label={ws.name}
                              checked={checked}
                              onChange={() =>
                                toggleWorkspace(ws.packWorkspaceId)
                              }
                              className="mt-0.5 accent-accent"
                            />
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="truncate font-medium text-ink-strong">
                                  {ws.name}
                                </span>
                                {ws.conflict && (
                                  <span className="rounded bg-caution/15 px-1.5 py-0.5 text-[10px] font-medium text-caution-ink">
                                    Conflict · Will skip
                                  </span>
                                )}
                              </div>
                              <p className="mt-0.5 text-[11px] text-ink-faint">
                                {formatWorkspaceCounts(ws)}
                              </p>
                              {ws.conflict && (
                                <p className="mt-0.5 text-[11px] text-caution-ink">
                                  Matches existing workspace{" "}
                                  <span className="font-medium">
                                    {ws.existingWorkspaceName ?? ws.name}
                                  </span>{" "}
                                  — will be skipped without modifying your data.
                                </p>
                              )}
                            </div>
                          </label>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              {preview.scripts.length > 0 && (
                <div className="rounded-lg border border-caution/40 bg-caution/10 p-3">
                  <div className="flex items-start gap-2">
                    <AlertTriangle
                      size={14}
                      className="mt-0.5 shrink-0 text-caution-ink"
                    />
                    <div className="min-w-0 flex-1 text-xs">
                      <p className="font-medium text-caution-ink">
                        This pack contains {preview.scripts.length}{" "}
                        {preview.scripts.length === 1 ? "script" : "scripts"}.
                      </p>
                      <p className="mt-0.5 text-[11px] leading-relaxed text-ink-muted">
                        Imported scripts never run automatically. Review their
                        content before running anything from someone else.
                      </p>
                      <button
                        type="button"
                        onClick={() => setScriptsExpanded((v) => !v)}
                        className="mt-2 inline-flex items-center gap-1 text-[11px] font-medium text-caution-ink hover:underline"
                      >
                        {scriptsExpanded ? (
                          <ChevronDown size={12} />
                        ) : (
                          <ChevronRight size={12} />
                        )}
                        {scriptsExpanded ? "Hide scripts" : "Show scripts"}
                      </button>

                      {scriptsExpanded && (
                        <ul className="mt-2 space-y-1.5 border-t border-caution/25 pt-2">
                          {preview.scripts.map((s, idx) => (
                            <li
                              key={`${s.workspaceId}-${s.title}-${idx}`}
                              className="flex items-center gap-2 text-[11px] text-ink"
                            >
                              <FileCode2
                                size={12}
                                className="shrink-0 text-ink-faint"
                              />
                              <span className="truncate font-medium">
                                {s.title}
                              </span>
                              <span className="rounded bg-raised px-1.5 py-0.5 font-mono text-[10px] text-ink-muted">
                                {s.scriptLabel}
                              </span>
                              {!s.runnable && (
                                <span className="text-[10px] text-ink-faint">
                                  (inert on this OS)
                                </span>
                              )}
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  </div>
                </div>
              )}
            </>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-rule/80 px-5 py-3.5">
          {summary ? (
            <button
              type="button"
              onClick={() => onCompleted(summary)}
              className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors hover:bg-accent-bright"
            >
              {summary.firstWorkspaceId ? "Open workspace" : "Done"}
            </button>
          ) : preview.status === "needsPassword" ? (
            <button
              type="button"
              onClick={onCancel}
              className="rounded bg-raised px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors hover:bg-raised-hover"
            >
              Close
            </button>
          ) : (
            <>
              <button
                type="button"
                onClick={onCancel}
                disabled={importing}
                className="flex items-center gap-1 rounded bg-raised px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors hover:bg-raised-hover disabled:opacity-40"
              >
                <X size={12} />
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleConfirm()}
                disabled={importing || selectedCount === 0}
                className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
              >
                {importing ? (
                  <Loader2 size={12} className="animate-spin" />
                ) : (
                  <Upload size={12} />
                )}
                Import {selectedCount === 1 ? "workspace" : "workspaces"}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
