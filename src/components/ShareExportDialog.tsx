import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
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
import { DEFAULT_MODULE_STATE, type ModuleState } from "../utils/modules";
import { PasswordEntryFields } from "./ExportPasswordDialog";

export interface ShareExportDialogProps {
  workspaces: Workspace[];
  initialWorkspaceId?: string | null;
  enabledModules?: ModuleState;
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

function slugifyWorkspaceName(name: string): string {
  const slug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug.length > 64 ? slug.slice(0, 64).replace(/-+$/, "") : slug;
}

function suggestedPackFilename(
  selectedCount: number,
  singleWorkspaceName: string | null
): string | null {
  if (selectedCount === 0) return null;
  if (selectedCount === 1) {
    const slug = singleWorkspaceName
      ? slugifyWorkspaceName(singleWorkspaceName)
      : "";
    return `${slug || "orion-workspace"}.orionpack`;
  }
  return "orion-workspaces.orionpack";
}

function TokenCheckbox({
  checked,
  onChange,
  className = "",
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  className?: string;
}) {
  return (
    <span className={`relative inline-flex shrink-0 ${className}`}>
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="peer sr-only"
      />
      <span
        aria-hidden="true"
        className={`flex size-4 items-center justify-center rounded border transition-colors peer-focus-visible:ring-2 peer-focus-visible:ring-focus/60 ${
          checked
            ? "border-accent bg-accent text-accent-on"
            : "border-rule-strong bg-void/60 hover:border-ink-muted"
        }`}
      >
        {checked && <Check size={11} strokeWidth={3} />}
      </span>
    </span>
  );
}

export default function ShareExportDialog({
  workspaces,
  initialWorkspaceId = null,
  enabledModules = DEFAULT_MODULE_STATE,
  onCancel,
  onExported,
  onError,
}: ShareExportDialogProps) {
  const automationEnabled = enabledModules.automation;
  const tasksEnabled = enabledModules.tasks;
  const hasAnyIncludeOption = automationEnabled || tasksEnabled;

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

  const singleSelectedName =
    orderedSelected.length === 1
      ? (workspaceNameById.get(orderedSelected[0]) ?? null)
      : null;

  const suggestedFilename = suggestedPackFilename(
    orderedSelected.length,
    singleSelectedName
  );

  const allSelected =
    workspaces.length > 0 && selectedIds.length === workspaces.length;

  const passwordReady =
    !encryptWithPassword ||
    (password.length > 0 && password === confirmPassword);

  const effectiveIncludeScripts = automationEnabled && includeScripts;
  const effectiveIncludeEnvKeys = automationEnabled && includeEnvKeys;
  const effectiveIncludeTasks = tasksEnabled && includeTasks;

  const activeLocalPathChoice =
    LOCAL_PATH_CHOICES.find((choice) => choice.value === localPathMode) ??
    LOCAL_PATH_CHOICES[0];

  useEffect(() => {
    if (!effectiveIncludeScripts || orderedSelected.length === 0) {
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
  }, [effectiveIncludeScripts, orderedSelected]);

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

    const options: PackExportOptions = {
      includeScripts: effectiveIncludeScripts,
      includeEnvKeys: effectiveIncludeEnvKeys,
      includeTasks: effectiveIncludeTasks,
      localPathMode,
    };

    try {
      const savedPath = await exportPackToFile(
        orderedSelected,
        options,
        singleSelectedName,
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
      <div className="mx-4 flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-rule-strong bg-surface shadow-2xl">
        {/* Header */}
        <div className="flex items-start gap-3 border-b border-rule/70 px-5 py-3.5">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-ink">
            <Share2 size={16} />
          </span>
          <div className="min-w-0 flex-1">
            <h3 className="text-sm font-semibold text-ink-strong">
              Share workspaces as a pack
            </h3>
            <p className="mt-0.5 text-xs leading-relaxed text-ink-muted">
              Create a portable{" "}
              <span className="font-mono text-ink">.orionpack</span> file that
              recipients can add without replacing their existing workspaces.
            </p>
          </div>
          <button
            type="button"
            onClick={onCancel}
            disabled={exporting}
            aria-label="Close"
            className="rounded p-1 text-ink-faint transition-colors hover:text-ink disabled:opacity-40 cursor-default"
          >
            <X size={15} />
          </button>
        </div>

        {/* Two-column split body */}
        <div className="grid min-h-0 flex-1 grid-cols-1 sm:grid-cols-[minmax(0,42%)_minmax(0,58%)]">
          {/* Left column: Workspaces */}
          <section
            aria-labelledby="share-workspaces-heading"
            className="flex min-h-0 flex-col border-b border-rule/70 bg-void/20 p-4 sm:border-r sm:border-b-0"
          >
            <div className="mb-2.5 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <Layers
                  size={13}
                  aria-hidden
                  className="shrink-0 text-accent-ink"
                />
                <h4
                  id="share-workspaces-heading"
                  className="text-xs font-semibold text-ink-strong"
                >
                  Workspaces
                  {workspaces.length > 0 && (
                    <span className="ml-1 font-normal text-ink-muted tabular-nums">
                      ({orderedSelected.length}/{workspaces.length})
                    </span>
                  )}
                </h4>
              </div>
              {workspaces.length > 1 && (
                <button
                  type="button"
                  onClick={toggleAllWorkspaces}
                  className="text-[11px] text-accent-ink transition-colors hover:text-accent-bright cursor-default"
                >
                  {allSelected ? "Clear" : "Select all"}
                </button>
              )}
            </div>

            {workspaces.length === 0 ? (
              <p className="py-4 text-xs text-ink-faint">
                No workspaces available to export.
              </p>
            ) : (
              <div className="min-h-0 max-h-56 flex-1 space-y-0.5 overflow-y-auto pr-1 sm:max-h-none">
                {workspaces.map((ws) => {
                  const checked = selectedIds.includes(ws.id);
                  return (
                    <label
                      key={ws.id}
                      className={`flex cursor-default items-center gap-2.5 rounded-md px-2 py-1.5 text-xs transition-colors ${
                        checked
                          ? "bg-accent-soft/60 text-ink-strong"
                          : "text-ink hover:bg-raised/60"
                      }`}
                    >
                      <TokenCheckbox
                        checked={checked}
                        onChange={() => toggleWorkspace(ws.id)}
                      />
                      <span
                        aria-hidden
                        className={`size-2 shrink-0 rounded-full ${ws.color ? "" : "bg-ink-ghost"}`}
                        style={
                          ws.color ? { backgroundColor: ws.color } : undefined
                        }
                      />
                      <span className="truncate font-medium text-ink-strong">
                        {ws.name}
                      </span>
                    </label>
                  );
                })}
              </div>
            )}
          </section>

          {/* Right column: Include (when any optional module is ON), Local folders & files, Security */}
          <section
            aria-label="Export options"
            className="min-h-0 space-y-3.5 overflow-y-auto p-4"
          >
            {/* Include */}
            {hasAnyIncludeOption && (
              <fieldset>
                <legend className="sr-only">Include</legend>
                <div
                  aria-hidden
                  className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-ink-strong"
                >
                  <Package size={13} className="shrink-0 text-accent-ink" />
                  <span>Include</span>
                </div>

                <div className="space-y-2.5">
                  {automationEnabled && (
                    <div>
                      <label className="flex cursor-default items-start gap-2.5 text-xs text-ink-strong">
                        <TokenCheckbox
                          checked={includeScripts}
                          onChange={setIncludeScripts}
                          className="mt-0.5"
                        />
                        <Terminal
                          size={13}
                          aria-hidden
                          className="mt-0.5 shrink-0 text-ink-muted"
                        />
                        <span className="min-w-0 flex-1">
                          <span className="font-medium">Scripts</span>
                          <span className="block text-[11px] text-ink-faint">
                            Workspace automation scripts only — global scripts
                            are never included.
                          </span>
                        </span>
                      </label>

                      {/* Inline non-blocking secret-scan warnings nested directly under Scripts */}
                      {includeScripts && warnings.length > 0 && (
                        <div
                          role="status"
                          aria-label="Script secret warnings"
                          className="mt-2 ml-6 rounded-md border border-caution/40 bg-caution/10 p-2.5 text-xs"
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
                                Scripts are still exported verbatim as written.
                                Review these before sharing:
                              </p>
                              <ul className="space-y-1 text-[11px] text-ink">
                                {warnings.map((w) => {
                                  const wsName = workspaceNameById.get(
                                    w.workspaceId
                                  );
                                  const detail = w.matches
                                    .map(formatSecretMatch)
                                    .join(", ");
                                  return (
                                    <li
                                      key={w.scriptId}
                                      className="leading-snug"
                                    >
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
                  )}

                  {automationEnabled && (
                    <label className="flex cursor-default items-start gap-2.5 text-xs text-ink-strong">
                      <TokenCheckbox
                        checked={includeEnvKeys}
                        onChange={setIncludeEnvKeys}
                        className="mt-0.5"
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
                          Variable names only — secret values are never
                          exported.
                        </span>
                      </span>
                    </label>
                  )}

                  {tasksEnabled && (
                    <label className="flex cursor-default items-start gap-2.5 text-xs text-ink-strong">
                      <TokenCheckbox
                        checked={includeTasks}
                        onChange={setIncludeTasks}
                        className="mt-0.5"
                      />
                      <CheckSquare
                        size={13}
                        aria-hidden
                        className="mt-0.5 shrink-0 text-ink-muted"
                      />
                      <span className="min-w-0 flex-1">
                        <span className="font-medium">Tasks</span>
                        <span className="block text-[11px] text-ink-faint">
                          Exported unchecked so the recipient starts with a
                          fresh checklist.
                        </span>
                      </span>
                    </label>
                  )}
                </div>
              </fieldset>
            )}

            {/* Local folders & files */}
            <div
              className={
                hasAnyIncludeOption ? "border-t border-rule/60 pt-3.5" : ""
              }
            >
              <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-ink-strong">
                <FolderOpen
                  size={13}
                  aria-hidden
                  className="shrink-0 text-accent-ink"
                />
                <span id="local-path-mode-heading">
                  Local folders &amp; files
                </span>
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
                className="mt-1.5 text-[11px] leading-relaxed text-ink-muted"
              >
                {activeLocalPathChoice.description}
              </p>
            </div>

            {/* Security */}
            <div className="border-t border-rule/60 pt-3.5">
              <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-ink-strong">
                <Lock
                  size={13}
                  aria-hidden
                  className="shrink-0 text-accent-ink"
                />
                <span>Security</span>
              </div>
              <label className="flex cursor-default items-start gap-2.5 text-xs text-ink-strong">
                <TokenCheckbox
                  checked={encryptWithPassword}
                  onChange={handleEncryptToggle}
                  className="mt-0.5"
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
            </div>

            {/* Privacy note */}
            <p className="flex items-start gap-1.5 border-t border-rule/60 pt-3 text-[11px] leading-relaxed text-ink-faint">
              <ShieldCheck
                size={12}
                aria-hidden
                className="mt-0.5 shrink-0 text-positive-ink"
              />
              <span>
                Timer logs, browser profiles, and secret env var values are
                always stripped from shared packs.
              </span>
            </p>
          </section>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between gap-3 border-t border-rule/70 px-5 py-3">
          <output
            aria-label="Selection summary"
            className="flex min-w-0 items-center gap-1.5 text-xs text-ink-muted"
          >
            {orderedSelected.length === 0 ? (
              <span className="text-ink-faint">No workspaces selected</span>
            ) : (
              <>
                <span className="shrink-0 font-medium text-ink tabular-nums">
                  {orderedSelected.length}{" "}
                  {orderedSelected.length === 1 ? "workspace" : "workspaces"}
                </span>
                {suggestedFilename && (
                  <>
                    <span aria-hidden className="text-ink-ghost">
                      ·
                    </span>
                    <span className="truncate font-mono text-[11px] text-ink-faint">
                      {suggestedFilename}
                    </span>
                  </>
                )}
              </>
            )}
          </output>

          <div className="flex shrink-0 items-center gap-2">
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
              disabled={
                orderedSelected.length === 0 || !passwordReady || exporting
              }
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
    </div>
  );
}
