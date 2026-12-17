import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckSquare,
  Download,
  FolderOpen,
  KeyRound,
  Layers,
  Loader2,
  Lock,
  Package,
  Share2,
  ShieldCheck,
  Terminal,
  X,
} from "lucide-react";
import {
  DEFAULT_PACK_EXPORT_OPTIONS,
  exportPackToFile,
  scanPackExport,
} from "../api/packs";
import type {
  LocalPathExportMode,
  PackExportOptions,
  ScriptSecretWarning,
  SecretMatch,
} from "../api/packs";
import type { Workspace } from "../types";
import { PasswordEntryFields } from "./ExportPasswordDialog";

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
    label: "Full paths",
    description:
      "Keep absolute local paths as stored — useful when moving between your own machines.",
  },
  {
    value: "exclude",
    label: "Exclude",
    description: "Leave out local folders and files — export web links only.",
  },
];

function formatSecretMatch(match: SecretMatch): string {
  switch (match.kind) {
    case "homePath":
      return "home path";
    case "username":
      return "username";
    case "envValue":
      return match.envKey ? `env var ${match.envKey}` : "env var value";
  }
}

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
  const [warnings, setWarnings] = useState<ScriptSecretWarning[]>([]);
  const [encryptWithPassword, setEncryptWithPassword] = useState(false);
  const [password, setPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [revealPassword, setRevealPassword] = useState(false);
  const [exporting, setExporting] = useState(false);

  const orderedSelected = useMemo(
    () => workspaces.filter((w) => selectedIds.includes(w.id)).map((w) => w.id),
    [workspaces, selectedIds]
  );

  const workspaceNameById = useMemo(
    () => new Map(workspaces.map((w) => [w.id, w.name])),
    [workspaces]
  );

  const allSelected =
    workspaces.length > 0 && selectedIds.length === workspaces.length;

  const passwordReady =
    !encryptWithPassword ||
    (password.length > 0 && password === confirmPassword);

  const activeLocalPathChoice =
    LOCAL_PATH_CHOICES.find((choice) => choice.value === localPathMode) ??
    LOCAL_PATH_CHOICES[0];

  useEffect(() => {
    if (!includeScripts || orderedSelected.length === 0) {
      setWarnings([]);
      return;
    }

    let cancelled = false;
    void scanPackExport(orderedSelected, true)
      .then((found) => {
        if (!cancelled) setWarnings(found);
      })
      .catch(() => {
        // Scanning is advisory only and must never block exporting.
        if (!cancelled) setWarnings([]);
      });

    return () => {
      cancelled = true;
    };
  }, [includeScripts, orderedSelected]);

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

  function handleEncryptToggle(checked: boolean) {
    setEncryptWithPassword(checked);
    if (!checked) {
      setPassword("");
      setConfirmPassword("");
      setRevealPassword(false);
    }
  }

  async function handleExport() {
    if (orderedSelected.length === 0 || !passwordReady || exporting) return;
    onError(null);
    setExporting(true);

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
        suggestedName,
        encryptWithPassword ? password : null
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

        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
          {/* Workspace selection */}
          <section className="rounded-lg border border-rule bg-raised/25 p-3">
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <Layers
                  size={13}
                  aria-hidden
                  className="shrink-0 text-accent-ink"
                />
                <span className="text-xs font-semibold text-ink-strong">
                  Workspaces
                </span>
                {workspaces.length > 0 && (
                  <span className="rounded bg-raised px-1.5 py-0.5 text-[10px] font-medium text-ink-muted">
                    {orderedSelected.length}/{workspaces.length}
                  </span>
                )}
              </div>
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
              <p className="rounded-md border border-rule/80 bg-surface/60 px-3 py-2 text-xs text-ink-faint">
                No workspaces available to export.
              </p>
            ) : (
              <div className="max-h-36 space-y-1 overflow-y-auto rounded-md border border-rule/80 bg-surface/60 p-1.5">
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
          </section>

          {/* Content checkboxes */}
          <fieldset className="rounded-lg border border-rule bg-raised/25 p-3">
            <legend className="sr-only">Include in pack</legend>
            <div
              aria-hidden
              className="mb-2.5 flex items-center gap-1.5 text-xs font-semibold text-ink-strong"
            >
              <Package size={13} className="shrink-0 text-accent-ink" />
              <span>Include in pack</span>
            </div>

            <div className="divide-y divide-rule/60">
              <div className="pb-2.5">
                <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
                  <input
                    type="checkbox"
                    checked={includeScripts}
                    onChange={(e) => setIncludeScripts(e.target.checked)}
                    className="mt-0.5 accent-accent"
                  />
                  <Terminal
                    size={13}
                    aria-hidden
                    className="mt-0.5 shrink-0 text-ink-muted"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="font-medium">Scripts</span>
                    <span className="block text-[11px] text-ink-faint">
                      Workspace automation scripts only — global scripts are
                      never included.
                    </span>
                  </span>
                </label>

                {/* Inline non-blocking secret-scan warnings nested directly under Scripts */}
                {includeScripts && warnings.length > 0 && (
                  <div
                    role="status"
                    aria-label="Script secret warnings"
                    className="mt-2 ml-5 rounded-md border border-caution/40 bg-caution/10 p-2.5 text-xs"
                  >
                    <div className="flex items-start gap-2">
                      <AlertTriangle
                        size={14}
                        aria-hidden
                        className="mt-0.5 shrink-0 text-caution-ink"
                      />
                      <div className="min-w-0 flex-1 space-y-1">
                        <p className="font-medium text-caution-ink">
                          Possible personal paths or secrets in scripts
                        </p>
                        <p className="text-[11px] leading-relaxed text-ink-muted">
                          Scripts are still exported verbatim as written. Review
                          these before sharing:
                        </p>
                        <ul className="space-y-1 text-[11px] text-ink">
                          {warnings.map((w) => {
                            const wsName = workspaceNameById.get(w.workspaceId);
                            const detail = w.matches
                              .map(formatSecretMatch)
                              .join(", ");
                            return (
                              <li key={w.scriptId} className="leading-snug">
                                <span className="font-medium text-ink-strong">
                                  {w.scriptTitle}
                                </span>
                                {orderedSelected.length > 1 && wsName && (
                                  <span className="text-ink-faint">
                                    {" "}
                                    ({wsName})
                                  </span>
                                )}
                                <span className="text-ink-muted">
                                  {" "}
                                  — contains {detail}
                                </span>
                              </li>
                            );
                          })}
                        </ul>
                      </div>
                    </div>
                  </div>
                )}
              </div>

              <div className="py-2.5">
                <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
                  <input
                    type="checkbox"
                    checked={includeEnvKeys}
                    onChange={(e) => setIncludeEnvKeys(e.target.checked)}
                    className="mt-0.5 accent-accent"
                  />
                  <KeyRound
                    size={13}
                    aria-hidden
                    className="mt-0.5 shrink-0 text-ink-muted"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="font-medium">
                      Environment variable keys
                    </span>
                    <span className="block text-[11px] text-ink-faint">
                      Variable names only — secret values are never exported.
                    </span>
                  </span>
                </label>
              </div>

              <div className="pt-2.5">
                <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
                  <input
                    type="checkbox"
                    checked={includeTasks}
                    onChange={(e) => setIncludeTasks(e.target.checked)}
                    className="mt-0.5 accent-accent"
                  />
                  <CheckSquare
                    size={13}
                    aria-hidden
                    className="mt-0.5 shrink-0 text-ink-muted"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="font-medium">Tasks</span>
                    <span className="block text-[11px] text-ink-faint">
                      Exported unchecked so the recipient starts with a fresh
                      checklist.
                    </span>
                  </span>
                </label>
              </div>
            </div>
          </fieldset>

          {/* Local paths 3-way segmented control */}
          <section className="rounded-lg border border-rule bg-raised/25 p-3">
            <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-ink-strong">
              <FolderOpen
                size={13}
                aria-hidden
                className="shrink-0 text-accent-ink"
              />
              <span id="local-path-mode-heading">Local folders &amp; files</span>
            </div>
            <div
              role="radiogroup"
              aria-labelledby="local-path-mode-heading"
              aria-describedby="local-path-mode-caption"
              className="grid grid-cols-3 gap-1 rounded-md border border-rule bg-void/40 p-1"
            >
              {LOCAL_PATH_CHOICES.map((choice) => {
                const active = localPathMode === choice.value;
                return (
                  <label
                    key={choice.value}
                    className={`flex cursor-default items-center justify-center rounded px-2 py-1.5 text-center text-xs transition-colors focus-within:ring-2 focus-within:ring-focus/60 ${
                      active
                        ? "bg-surface font-medium text-ink-strong ring-1 ring-accent/50"
                        : "text-ink-muted hover:bg-raised/60 hover:text-ink"
                    }`}
                  >
                    <input
                      type="radio"
                      name="local-path-mode"
                      value={choice.value}
                      checked={active}
                      onChange={() => setLocalPathMode(choice.value)}
                      className="sr-only"
                    />
                    <span>{choice.label}</span>
                  </label>
                );
              })}
            </div>
            <p
              id="local-path-mode-caption"
              className="mt-2 text-[11px] leading-relaxed text-ink-muted"
            >
              {activeLocalPathChoice.description}
            </p>
          </section>

          {/* Optional password encryption */}
          <section className="rounded-lg border border-rule bg-raised/25 p-3">
            <label className="flex cursor-default items-start gap-2 text-xs text-ink-strong">
              <input
                type="checkbox"
                checked={encryptWithPassword}
                onChange={(e) => handleEncryptToggle(e.target.checked)}
                className="mt-0.5 accent-accent"
              />
              <Lock
                size={13}
                aria-hidden
                className="mt-0.5 shrink-0 text-accent-ink"
              />
              <span className="min-w-0 flex-1">
                <span className="font-medium">Encrypt with password</span>
                <span className="block text-[11px] text-ink-faint">
                  Optional AES-256-GCM encryption for sharing packs over
                  untrusted channels.
                </span>
              </span>
            </label>

            {encryptWithPassword && (
              <PasswordEntryFields
                password={password}
                confirm={confirmPassword}
                reveal={revealPassword}
                onPasswordChange={setPassword}
                onConfirmChange={setConfirmPassword}
                onToggleReveal={() => setRevealPassword((r) => !r)}
                onSubmit={() => void handleExport()}
                autoFocus
                artifactNoun="pack"
              />
            )}
          </section>

          <p className="flex items-start gap-2 rounded-md border border-rule/70 bg-raised/20 px-3 py-2 text-[11px] leading-relaxed text-ink-muted">
            <ShieldCheck
              size={13}
              aria-hidden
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
            disabled={orderedSelected.length === 0 || !passwordReady || exporting}
            className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40 cursor-default"
          >
            {exporting ? (
              <Loader2 size={13} className="animate-spin" />
            ) : (
              <Download size={13} />
            )}
            {encryptWithPassword ? "Encrypt & export pack…" : "Export pack…"}
          </button>
        </div>
      </div>
    </div>
  );
}
