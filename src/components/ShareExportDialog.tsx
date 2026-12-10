import { useState } from "react";
import { Download, Loader2, Share2, ShieldCheck, X } from "lucide-react";
import {
  DEFAULT_PACK_EXPORT_OPTIONS,
  exportPackToFile,
} from "../api/packs";
import type { LocalPathExportMode, PackExportOptions } from "../api/packs";
import type { Workspace } from "../types";

export interface ShareExportDialogProps {
  workspaces: Workspace[];
  initialWorkspaceId?: string | null;
  onCancel: () => void;
  onExported: (filePath: string) => void;
  onError: (message: string | null) => void;
}

const LOCAL_PATH_CHOICES: Array<{
  value: LocalPathExportMode;
  label: string;
  description: string;
}> = [
  {
    value: "portable_stubs",
    label: "Portable stubs",
    description:
      "Export title and bare file/folder name only — hides your username and directory layout.",
  },
  {
    value: "full_paths",
    label: "Include full paths",
    description:
      "Keep absolute local paths as stored (useful when moving between your own machines).",
  },
  {
    value: "exclude",
    label: "Exclude local items",
    description: "Leave out local folders and files — export web links only.",
  },
];

export default function ShareExportDialog({
  workspaces,
  initialWorkspaceId = null,
  onCancel,
  onExported,
  onError,
}: ShareExportDialogProps) {
  const [selectedIds, setSelectedIds] = useState<string[]>(() =>
    initialWorkspaceId && workspaces.some((w) => w.id === initialWorkspaceId)
      ? [initialWorkspaceId]
      : []
  );
  const [includeScripts, setIncludeScripts] = useState(
    DEFAULT_PACK_EXPORT_OPTIONS.includeScripts
  );
  const [includeEnvKeys, setIncludeEnvKeys] = useState(
    DEFAULT_PACK_EXPORT_OPTIONS.includeEnvKeys
  );
  const [includeTasks, setIncludeTasks] = useState(
    DEFAULT_PACK_EXPORT_OPTIONS.includeTasks
  );
  const [localPathMode, setLocalPathMode] = useState<LocalPathExportMode>(
    DEFAULT_PACK_EXPORT_OPTIONS.localPathMode
  );
  const [exporting, setExporting] = useState(false);

  const allSelected =
    workspaces.length > 0 && selectedIds.length === workspaces.length;

  function toggleWorkspace(id: string) {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  }

  function toggleAllWorkspaces() {
    if (allSelected) {
      setSelectedIds([]);
    } else {
      setSelectedIds(workspaces.map((w) => w.id));
    }
  }

  async function handleExport() {
    if (selectedIds.length === 0 || exporting) return;
    onError(null);
    setExporting(true);

    const orderedSelected = workspaces
      .filter((w) => selectedIds.includes(w.id))
      .map((w) => w.id);
    const suggestedName =
      orderedSelected.length === 1
        ? (workspaces.find((w) => w.id === orderedSelected[0])?.name ?? null)
        : null;

    const options: PackExportOptions = {
      includeScripts,
      includeEnvKeys,
      includeTasks,
      localPathMode,
    };

    try {
      const savedPath = await exportPackToFile(
        orderedSelected,
        options,
        suggestedName
      );
      if (savedPath) {
        onExported(savedPath);
      } else {
        onCancel();
      }
    } catch (e) {
      onError(String(e));
      onCancel();
    } finally {
      setExporting(false);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Share workspaces"
      onKeyDown={(e) => {
        if (e.key === "Escape" && !exporting) onCancel();
      }}
      className="fixed inset-0 z-50 flex items-center justify-center bg-void/70 backdrop-blur-sm"
    >
      <div className="mx-4 flex max-h-[85vh] w-full max-w-lg flex-col rounded-xl border border-rule-strong bg-surface p-5 shadow-2xl">
        <div className="mb-4 flex items-start gap-3">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-ink">
            <Share2 size={17} />
          </span>
          <div>
            <h3 className="text-sm font-semibold text-ink-strong">
              Share workspaces as a pack
            </h3>
            <p className="mt-1 text-xs leading-relaxed text-ink-muted">
              Create a portable{" "}
              <span className="font-mono text-ink">.orionpack</span> file that
              recipients can add without replacing their existing workspaces.
            </p>
          </div>
        </div>

        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
          {/* Workspace selection */}
          <div>
            <div className="mb-1.5 flex items-center justify-between">
              <span className="text-xs font-medium text-ink">Workspaces</span>
              {workspaces.length > 1 && (
                <button
                  type="button"
                  onClick={toggleAllWorkspaces}
                  className="text-[11px] text-accent-ink transition-colors hover:text-accent-bright cursor-default"
                >
                  {allSelected ? "Clear all" : "Select all"}
                </button>
              )}
            </div>
            {workspaces.length === 0 ? (
              <p className="rounded-md border border-rule bg-raised/50 px-3 py-2 text-xs text-ink-faint">
                No workspaces available to export.
              </p>
            ) : (
              <div className="max-h-36 space-y-1 overflow-y-auto rounded-md border border-rule bg-raised/40 p-2">
                {workspaces.map((ws) => {
                  const checked = selectedIds.includes(ws.id);
                  return (
                    <label
                      key={ws.id}
                      className="flex cursor-default items-center gap-2 rounded px-1.5 py-1 text-xs text-ink transition-colors hover:bg-raised-hover/60"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleWorkspace(ws.id)}
                        className="accent-accent"
                      />
                      <span
                        aria-hidden
                        className={`size-2 shrink-0 rounded-full ${ws.color ? "" : "bg-ink-ghost"}`}
                        style={
                          ws.color ? { backgroundColor: ws.color } : undefined
                        }
                      />
                      <span className="truncate text-ink-strong">
                        {ws.name}
                      </span>
                    </label>
                  );
                })}
              </div>
            )}
          </div>

          {/* Content checkboxes */}
          <fieldset className="space-y-2">
            <legend className="mb-1 text-xs font-medium text-ink">
              Include in pack
            </legend>
            <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
              <input
                type="checkbox"
                checked={includeScripts}
                onChange={(e) => setIncludeScripts(e.target.checked)}
                className="mt-0.5 accent-accent"
              />
              <span>
                <span className="font-medium">Scripts</span>
                <span className="block text-[11px] text-ink-faint">
                  Workspace automation scripts only — global scripts are never
                  included.
                </span>
              </span>
            </label>

            <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
              <input
                type="checkbox"
                checked={includeEnvKeys}
                onChange={(e) => setIncludeEnvKeys(e.target.checked)}
                className="mt-0.5 accent-accent"
              />
              <span>
                <span className="font-medium">Environment variable keys</span>
                <span className="block text-[11px] text-ink-faint">
                  Variable names only — secret values are never exported.
                </span>
              </span>
            </label>

            <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
              <input
                type="checkbox"
                checked={includeTasks}
                onChange={(e) => setIncludeTasks(e.target.checked)}
                className="mt-0.5 accent-accent"
              />
              <span>
                <span className="font-medium">Tasks</span>
                <span className="block text-[11px] text-ink-faint">
                  Exported unchecked so the recipient starts with a fresh
                  checklist.
                </span>
              </span>
            </label>
          </fieldset>

          {/* Local paths radio */}
          <fieldset className="space-y-1.5">
            <legend className="mb-1 text-xs font-medium text-ink">
              Local folders &amp; files
            </legend>
            {LOCAL_PATH_CHOICES.map((choice) => (
              <label
                key={choice.value}
                className="flex cursor-default items-start gap-2 rounded-md border border-rule/80 bg-raised/30 px-2.5 py-2 text-xs text-ink-strong"
              >
                <input
                  type="radio"
                  name="local-path-mode"
                  value={choice.value}
                  checked={localPathMode === choice.value}
                  onChange={() => setLocalPathMode(choice.value)}
                  className="mt-0.5 accent-accent"
                />
                <span>
                  <span className="font-medium">{choice.label}</span>
                  <span className="block text-[11px] leading-relaxed text-ink-faint">
                    {choice.description}
                  </span>
                </span>
              </label>
            ))}
          </fieldset>

          {/*
            COMPROMISE(026): Inline pre-export script secret-scan warnings and
            optional password encryption toggle are deferred to
            issues/027-script-secret-scanner-and-pack-encryption.md.
          */}
          <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-ink-faint">
            <ShieldCheck
              size={13}
              className="mt-0.5 shrink-0 text-positive-ink"
            />
            <span>
              Timer logs, browser profiles, and secret env var values are always
              stripped from shared packs.
            </span>
          </p>
        </div>

        <div className="mt-5 flex justify-end gap-2 border-t border-rule/70 pt-3">
          <button
            type="button"
            onClick={onCancel}
            disabled={exporting}
            className="flex items-center gap-1 rounded bg-raised px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors hover:bg-raised-hover disabled:opacity-40 cursor-default"
          >
            <X size={12} />
            Cancel
          </button>
          <button
            type="button"
            onClick={() => void handleExport()}
            disabled={selectedIds.length === 0 || exporting}
            className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40 cursor-default"
          >
            {exporting ? (
              <Loader2 size={13} className="animate-spin" />
            ) : (
              <Download size={13} />
            )}
            Export pack…
          </button>
        </div>
      </div>
    </div>
  );
}
