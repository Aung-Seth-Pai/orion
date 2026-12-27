import { useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Eye,
  EyeOff,
  FileCode2,
  Info,
  Loader2,
  Lock,
  Upload,
  X,
} from "lucide-react";
import { importWorkspacePack, previewWorkspacePack } from "../api/packs";
import type {
  ConflictAction,
  PackImportSummary,
  PackPreview,
  PackPreviewWorkspace,
  WorkspaceImportChoice,
} from "../api/packs";
import { DEFAULT_MODULE_STATE, type ModuleState } from "../utils/modules";

export interface ImportPackDialogProps {
  fileName: string;
  fileText: string;
  preview: PackPreview;
  enabledModules?: ModuleState;
  onCancel: () => void;
  onCompleted: (summary: PackImportSummary) => void;
  onError: (message: string | null) => void;
}

const CONFLICT_ACTION_OPTIONS: Array<{ value: ConflictAction; label: string }> =
  [
    { value: "merge", label: "Merge missing items" },
    { value: "copy", label: "Import as copy" },
    { value: "skip", label: "Skip" },
  ];

function buildInitialConflictActions(
  workspaces: PackPreviewWorkspace[]
): Record<string, ConflictAction> {
  const map: Record<string, ConflictAction> = {};
  for (const ws of workspaces) {
    map[ws.packWorkspaceId] = "merge";
  }
  return map;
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

function formatAutomationSkippedPhrase(
  scripts: number,
  envVars: number
): string {
  const parts: string[] = [];
  if (scripts > 0) {
    parts.push(`${scripts} ${scripts === 1 ? "script" : "scripts"}`);
  }
  if (envVars > 0) {
    parts.push(
      `${envVars} ${envVars === 1 ? "environment variable" : "environment variables"}`
    );
  }
  return parts.join(" and ");
}

export default function ImportPackDialog({
  fileName,
  fileText,
  preview,
  enabledModules = DEFAULT_MODULE_STATE,
  onCancel,
  onCompleted,
  onError,
}: ImportPackDialogProps) {
  const [unlockedPreview, setUnlockedPreview] = useState<PackPreview | null>(
    null
  );
  const [unlockedPassword, setUnlockedPassword] = useState<string | null>(null);
  const [passwordInput, setPasswordInput] = useState("");
  const [revealPassword, setRevealPassword] = useState(false);
  const [unlocking, setUnlocking] = useState(false);
  const [unlockError, setUnlockError] = useState<string | null>(null);

  const currentPreview = unlockedPreview ?? preview;

  const [selectedIds, setSelectedIds] = useState<string[]>(() =>
    preview.workspaces.map((w) => w.packWorkspaceId)
  );
  const [conflictActions, setConflictActions] = useState<
    Record<string, ConflictAction>
  >(() => buildInitialConflictActions(preview.workspaces));
  const [scriptsExpanded, setScriptsExpanded] = useState(false);
  const [importing, setImporting] = useState(false);
  const [summary, setSummary] = useState<PackImportSummary | null>(null);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);
  const selectedCount = selectedIds.length;
  const selectedWorkspaces = useMemo(
    () =>
      currentPreview.workspaces.filter((ws) =>
        selectedSet.has(ws.packWorkspaceId)
      ),
    [currentPreview.workspaces, selectedSet]
  );
  const conflictingWorkspaces = useMemo(
    () => currentPreview.workspaces.filter((ws) => ws.conflict),
    [currentPreview.workspaces]
  );

  const skippedAutomation = useMemo(() => {
    if (enabledModules.automation) return { scripts: 0, envVars: 0 };
    let scripts = 0;
    let envVars = 0;
    for (const ws of selectedWorkspaces) {
      scripts += ws.scriptCount;
      envVars += ws.envVarCount;
    }
    return { scripts, envVars };
  }, [enabledModules.automation, selectedWorkspaces]);

  const skippedTasks = useMemo(() => {
    if (enabledModules.tasks) return 0;
    return selectedWorkspaces.reduce((sum, ws) => sum + ws.taskCount, 0);
  }, [enabledModules.tasks, selectedWorkspaces]);

  const hasSkippedAutomation =
    skippedAutomation.scripts > 0 || skippedAutomation.envVars > 0;
  const hasSkippedTasks = skippedTasks > 0;
  const hasDisabledModuleNotice = hasSkippedAutomation || hasSkippedTasks;

  const hasDisabledModuleSkippedInSummary = useMemo(
    () =>
      summary?.skippedItems.some((item) =>
        item.reason.toLowerCase().includes("module is off")
      ) ?? false,
    [summary]
  );

  const allConflictsValue = useMemo<"" | ConflictAction>(() => {
    if (conflictingWorkspaces.length === 0) return "";
    const first =
      conflictActions[conflictingWorkspaces[0].packWorkspaceId] ?? "merge";
    for (const ws of conflictingWorkspaces) {
      if ((conflictActions[ws.packWorkspaceId] ?? "merge") !== first) {
        return "";
      }
    }
    return first;
  }, [conflictingWorkspaces, conflictActions]);

  const busy = unlocking || importing;

  function toggleWorkspace(packWorkspaceId: string) {
    setSelectedIds((prev) =>
      prev.includes(packWorkspaceId)
        ? prev.filter((id) => id !== packWorkspaceId)
        : [...prev, packWorkspaceId]
    );
  }

  function setConflictAction(packWorkspaceId: string, action: ConflictAction) {
    setConflictActions((prev) => ({
      ...prev,
      [packWorkspaceId]: action,
    }));
  }

  function applyToAllConflicts(action: ConflictAction) {
    setConflictActions((prev) => {
      const next = { ...prev };
      for (const ws of conflictingWorkspaces) {
        next[ws.packWorkspaceId] = action;
      }
      return next;
    });
  }

  async function handleUnlock() {
    if (unlocking || !passwordInput) return;
    setUnlockError(null);
    setUnlocking(true);
    try {
      const nextPreview = await previewWorkspacePack(fileText, passwordInput);
      setUnlockedPreview(nextPreview);
      setUnlockedPassword(passwordInput);
      setSelectedIds(nextPreview.workspaces.map((w) => w.packWorkspaceId));
      setConflictActions(buildInitialConflictActions(nextPreview.workspaces));
    } catch (e) {
      setUnlockError(String(e));
    } finally {
      setUnlocking(false);
    }
  }

  async function handleConfirm() {
    if (importing || selectedCount === 0) return;
    onError(null);
    setImporting(true);
    try {
      const choices: WorkspaceImportChoice[] = currentPreview.workspaces.map(
        (ws) => ({
          packWorkspaceId: ws.packWorkspaceId,
          include: selectedSet.has(ws.packWorkspaceId),
          conflictAction: conflictActions[ws.packWorkspaceId] ?? "merge",
        })
      );
      const result = await importWorkspacePack(
        fileText,
        choices,
        unlockedPassword
      );
      setSummary(result);
    } catch (e) {
      onError(String(e));
    } finally {
      setImporting(false);
    }
  }

  function handleDismiss() {
    if (busy) return;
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
                : currentPreview.status === "needsPassword"
                  ? "bg-caution/15 text-caution-ink"
                  : "bg-accent/15 text-accent-ink"
            }`}
          >
            {summary ? (
              <CheckCircle2 size={18} />
            ) : currentPreview.status === "needsPassword" ? (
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
            disabled={busy}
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

              {hasDisabledModuleSkippedInSummary && (
                <div className="flex items-start gap-2 rounded-lg border border-rule bg-raised/50 px-3 py-2 text-xs text-ink-muted">
                  <Info
                    size={14}
                    aria-hidden
                    className="mt-0.5 shrink-0 text-accent-ink"
                  />
                  <span>
                    Items belonging to disabled modules were skipped and not
                    imported. Enable the module in{" "}
                    <span className="font-medium text-ink">
                      Settings → Modules
                    </span>{" "}
                    and re-import to add them later.
                  </span>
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
          ) : currentPreview.status === "needsPassword" ? (
            <div className="space-y-3">
              <p className="flex items-start gap-2 text-xs leading-relaxed text-ink-muted">
                <Lock
                  size={14}
                  className="mt-0.5 shrink-0 text-accent-ink"
                />
                <span>
                  This file is encrypted. Enter the password it was exported
                  with to preview its workspaces before importing.
                </span>
              </p>
              <div className="flex items-center gap-2">
                <input
                  type={revealPassword ? "text" : "password"}
                  value={passwordInput}
                  onChange={(e) => setPasswordInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handleUnlock();
                  }}
                  placeholder="Password"
                  aria-label="Password"
                  maxLength={256}
                  spellCheck={false}
                  autoFocus
                  disabled={unlocking}
                  className="min-w-0 flex-1 rounded bg-raised px-2.5 py-1.5 text-xs text-ink-strong placeholder-ink-faint outline-none ring-1 ring-transparent focus:ring-focus/50 disabled:opacity-50"
                />
                <button
                  type="button"
                  onClick={() => setRevealPassword((r) => !r)}
                  title={revealPassword ? "Hide password" : "Show password"}
                  aria-label={
                    revealPassword ? "Hide password" : "Show password"
                  }
                  className="shrink-0 rounded p-1 text-ink-faint transition-colors hover:text-ink"
                >
                  {revealPassword ? <EyeOff size={14} /> : <Eye size={14} />}
                </button>
              </div>
              {unlockError && (
                <p
                  role="alert"
                  className="text-[11px] leading-relaxed text-danger-ink"
                >
                  {unlockError}
                </p>
              )}
            </div>
          ) : (
            <>
              {currentPreview.fileKind === "fullBackup" && (
                <div className="rounded-lg border border-accent/35 bg-accent/10 px-3 py-2 text-xs leading-relaxed text-ink">
                  Personal backup detected — selected workspaces will be
                  imported additively with your saved environment variable
                  values intact. Existing data will not be replaced.
                </div>
              )}

              <div className="space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className="text-xs font-medium text-ink">
                    Workspaces ({currentPreview.workspaces.length})
                  </p>
                  {conflictingWorkspaces.length > 0 && (
                    <div className="flex items-center gap-1.5">
                      <label
                        htmlFor="import-apply-all-duplicates"
                        className="text-[11px] text-ink-muted"
                      >
                        Apply to all duplicates
                      </label>
                      <select
                        id="import-apply-all-duplicates"
                        aria-label="Apply to all duplicates"
                        value={allConflictsValue}
                        onChange={(e) => {
                          const val = e.target.value as "" | ConflictAction;
                          if (val) applyToAllConflicts(val);
                        }}
                        disabled={importing}
                        className="rounded border border-rule bg-raised px-2 py-1 text-[11px] text-ink-strong outline-none focus:ring-1 focus:ring-focus/50 disabled:opacity-50"
                      >
                        {allConflictsValue === "" && (
                          <option value="">Mixed…</option>
                        )}
                        {CONFLICT_ACTION_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>

                {currentPreview.workspaces.length === 0 ? (
                  <p className="rounded border border-rule bg-raised/40 px-3 py-2 text-xs text-ink-faint">
                    This pack does not contain any workspaces.
                  </p>
                ) : (
                  <div className="max-h-56 space-y-1.5 overflow-y-auto rounded-lg border border-rule bg-raised/40 p-2">
                    {currentPreview.workspaces.map((ws) => {
                      const checked = selectedSet.has(ws.packWorkspaceId);
                      const action =
                        conflictActions[ws.packWorkspaceId] ?? "merge";
                      return (
                        <div
                          key={ws.packWorkspaceId}
                          className="rounded px-2 py-1.5 hover:bg-raised-hover"
                        >
                          <div className="flex items-start gap-2.5 text-xs text-ink">
                            <input
                              id={`import-ws-${ws.packWorkspaceId}`}
                              type="checkbox"
                              aria-label={ws.name}
                              checked={checked}
                              onChange={() =>
                                toggleWorkspace(ws.packWorkspaceId)
                              }
                              className="mt-0.5 accent-accent"
                            />
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <label
                                  htmlFor={`import-ws-${ws.packWorkspaceId}`}
                                  className="flex min-w-0 cursor-pointer items-center gap-2"
                                >
                                  <span className="truncate font-medium text-ink-strong">
                                    {ws.name}
                                  </span>
                                  {ws.conflict && (
                                    <span className="rounded bg-caution/15 px-1.5 py-0.5 text-[10px] font-medium text-caution-ink">
                                      Duplicate
                                    </span>
                                  )}
                                </label>
                                {ws.conflict && (
                                  <select
                                    aria-label={`Duplicate action for ${ws.name}`}
                                    value={action}
                                    disabled={!checked || importing}
                                    onChange={(e) =>
                                      setConflictAction(
                                        ws.packWorkspaceId,
                                        e.target.value as ConflictAction
                                      )
                                    }
                                    className="rounded border border-rule bg-surface px-2 py-0.5 text-[11px] text-ink-strong outline-none focus:ring-1 focus:ring-focus/50 disabled:cursor-not-allowed disabled:opacity-40"
                                  >
                                    {CONFLICT_ACTION_OPTIONS.map((opt) => (
                                      <option key={opt.value} value={opt.value}>
                                        {opt.label}
                                      </option>
                                    ))}
                                  </select>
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
                                  </span>
                                </p>
                              )}
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              {hasDisabledModuleNotice && (
                <div
                  role="status"
                  aria-label="Disabled modules notice"
                  className="rounded-lg border border-rule bg-raised/50 p-3 text-xs text-ink"
                >
                  <div className="flex items-start gap-2">
                    <Info
                      size={14}
                      aria-hidden
                      className="mt-0.5 shrink-0 text-accent-ink"
                    />
                    <div className="min-w-0 flex-1 space-y-1.5">
                      {hasSkippedAutomation && (
                        <p className="leading-relaxed text-ink-muted">
                          <span className="font-medium text-ink">
                            {formatAutomationSkippedPhrase(
                              skippedAutomation.scripts,
                              skippedAutomation.envVars
                            )}
                          </span>{" "}
                          will be skipped because{" "}
                          <span className="font-medium text-ink">
                            Automation &amp; Developer Tools
                          </span>{" "}
                          is off.
                        </p>
                      )}
                      {hasSkippedTasks && (
                        <p className="leading-relaxed text-ink-muted">
                          <span className="font-medium text-ink">
                            {skippedTasks}{" "}
                            {skippedTasks === 1 ? "task" : "tasks"}
                          </span>{" "}
                          will be skipped because{" "}
                          <span className="font-medium text-ink">Tasks</span> is
                          off.
                        </p>
                      )}
                      <p className="text-[11px] leading-relaxed text-ink-faint">
                        To include them, enable the module in{" "}
                        <span className="font-medium text-ink-muted">
                          Settings → Modules
                        </span>{" "}
                        and re-import this pack.
                      </p>
                    </div>
                  </div>
                </div>
              )}

              {enabledModules.automation && currentPreview.scripts.length > 0 && (
                <div className="rounded-lg border border-caution/40 bg-caution/10 p-3">
                  <div className="flex items-start gap-2">
                    <AlertTriangle
                      size={14}
                      className="mt-0.5 shrink-0 text-caution-ink"
                    />
                    <div className="min-w-0 flex-1 text-xs">
                      <p className="font-medium text-caution-ink">
                        This pack contains {currentPreview.scripts.length}{" "}
                        {currentPreview.scripts.length === 1
                          ? "script"
                          : "scripts"}
                        .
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
                          {currentPreview.scripts.map((s, idx) => (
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
          ) : currentPreview.status === "needsPassword" ? (
            <>
              <button
                type="button"
                onClick={onCancel}
                disabled={unlocking}
                className="flex items-center gap-1 rounded bg-raised px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors hover:bg-raised-hover disabled:opacity-40"
              >
                <X size={12} />
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleUnlock()}
                disabled={unlocking || !passwordInput}
                className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
              >
                {unlocking ? (
                  <Loader2 size={12} className="animate-spin" />
                ) : (
                  <Lock size={12} />
                )}
                Unlock
              </button>
            </>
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
