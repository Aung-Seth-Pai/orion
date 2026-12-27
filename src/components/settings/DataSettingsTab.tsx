import { useCallback, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Download,
  Eye,
  EyeOff,
  Loader2,
  Lock,
  Share2,
  Sparkles,
  Upload,
  X,
} from "lucide-react";
import {
  exportBackupToFile,
  importData,
  inspectBackup,
} from "../../api/settings";
import type { ImportSummary } from "../../api/settings";
import { previewWorkspacePack } from "../../api/packs";
import type { PackImportSummary, PackPreview } from "../../api/packs";
import type { Workspace } from "../../types";
import { DEFAULT_MODULE_STATE, type ModuleState } from "../../utils/modules";
import { platform } from "../../utils/platform";
import ExportPasswordDialog from "../ExportPasswordDialog";
import ImportPackDialog from "../ImportPackDialog";
import ShareExportDialog from "../ShareExportDialog";

/**
 * Tells the user which imported scripts cannot run here, when any cannot.
 *
 * Worth saying once, clearly, at the moment of import: a setup that came from
 * the other platform keeps every script it had, and the ones belonging to that
 * platform are simply inert. Left unsaid, the user meets them one at a time,
 * and each one looks like a bug in Orion rather than a fact about the OS.
 */
function describeUnrunnable(summary: ImportSummary): string {
  if (summary.unrunnableCount === 0) return "";

  const count = summary.unrunnableCount;
  const noun = count === 1 ? "script" : "scripts";
  const types = summary.unrunnableTypes.join(" and ");
  const named =
    summary.unrunnableScripts.length < count
      ? ""
      : ` (${summary.unrunnableScripts.join(", ")})`;

  return `${count} ${types} ${noun}${named} came across unchanged but cannot run on ${platform().os === "macos" ? "macOS" : "Windows"} — they are kept so they still work on the machine they were written for.`;
}

interface DataSettingsTabProps {
  onError: (message: string | null) => void;
  onDataReplaced: () => void;
  onPackImported?: (firstWorkspaceId: string | null) => void;
  workspaces?: Workspace[];
  modules?: ModuleState;
}

export default function DataSettingsTab({
  onError,
  onDataReplaced,
  onPackImported,
  workspaces = [],
  modules = DEFAULT_MODULE_STATE,
}: DataSettingsTabProps) {
  const [exporting, setExporting] = useState(false);
  const [askingExportPassword, setAskingExportPassword] = useState(false);
  const [sharingPack, setSharingPack] = useState(false);
  const [loadingPackPreview, setLoadingPackPreview] = useState(false);
  const [pendingPack, setPendingPack] = useState<{
    fileName: string;
    fileText: string;
    preview: PackPreview;
  } | null>(null);
  const [importing, setImporting] = useState(false);
  const [pendingFile, setPendingFile] = useState<File | null>(null);
  // Whether the chosen file needs a password, answered by the backend rather
  // than guessed from the file name or from a failed attempt.
  const [pendingEncrypted, setPendingEncrypted] = useState(false);
  const [importPassword, setImportPassword] = useState("");
  // Shown inside the import dialog instead of replacing it, so a mistyped
  // password costs a retype rather than choosing the file again.
  const [importError, setImportError] = useState<string | null>(null);
  const [revealImportPassword, setRevealImportPassword] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const packFileInputRef = useRef<HTMLInputElement>(null);

  const runExport = useCallback(
    async (password: string | null) => {
      onError(null);
      setStatusMessage(null);
      setExporting(true);
      try {
        const filePath = await exportBackupToFile(password);
        if (filePath) {
          setStatusMessage(
            password
              ? `Encrypted backup saved to ${filePath}`
              : `Backup saved to ${filePath}`
          );
        }
        // null = user cancelled the native dialog — no message needed.
        setAskingExportPassword(false);
      } catch (e) {
        // The dialog closes on failure: the error belongs with the Export
        // button that started it, not floating behind a modal.
        setAskingExportPassword(false);
        onError(String(e));
      } finally {
        setExporting(false);
      }
    },
    [onError]
  );

  /** Clears everything the import dialog holds, including the typed password. */
  const dismissImport = useCallback(() => {
    setPendingFile(null);
    setPendingEncrypted(false);
    setImportPassword("");
    setImportError(null);
    setRevealImportPassword(false);
  }, []);

  const confirmImport = useCallback(async () => {
    if (!pendingFile || importing) return;
    if (pendingEncrypted && !importPassword) return;
    setImportError(null);
    setImporting(true);
    try {
      const text = await pendingFile.text();
      const summary = await importData(
        text,
        pendingEncrypted ? importPassword : null
      );
      dismissImport();
      // An import replaces the whole database, which clears the vector index
      // with it. Say so here rather than letting /ai come back empty later.
      setStatusMessage(
        [
          "Backup imported successfully.",
          describeUnrunnable(summary),
          "If you use semantic search, go to the AI Search tab and rebuild the index — an import clears it.",
        ]
          .filter(Boolean)
          .join(" ")
      );
      onDataReplaced();
    } catch (e) {
      // A wrong password is the one failure worth staying open for: the file
      // is still chosen and still valid, and nothing has been written.
      if (pendingEncrypted) {
        setImportError(String(e));
      } else {
        dismissImport();
        onError(String(e));
      }
    } finally {
      setImporting(false);
    }
  }, [
    pendingFile,
    importing,
    pendingEncrypted,
    importPassword,
    dismissImport,
    onDataReplaced,
    onError,
  ]);

  async function onFileChosen(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    onError(null);
    setStatusMessage(null);
    setImportPassword("");
    setImportError(null);

    // Asked before the dialog opens so it can show the password field in the
    // same step as the warning, rather than making the user confirm twice.
    try {
      const info = await inspectBackup(await file.text());
      setPendingEncrypted(info.encrypted);
    } catch {
      // An unreadable file is the importer's error to report, with its own
      // message. Treat it as plain and let the import fail properly.
      setPendingEncrypted(false);
    }
    setPendingFile(file);
  }

  async function onPackFileChosen(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    onError(null);
    setStatusMessage(null);
    setLoadingPackPreview(true);
    try {
      const text = await file.text();
      const preview = await previewWorkspacePack(text);
      setPendingPack({
        fileName: file.name,
        fileText: text,
        preview,
      });
    } catch (err) {
      onError(String(err));
    } finally {
      setLoadingPackPreview(false);
    }
  }

  function handlePackImportCompleted(summary: PackImportSummary) {
    setPendingPack(null);
    const totalTouched = summary.workspacesAdded + summary.workspacesMerged;
    setStatusMessage(
      totalTouched > 0
        ? `Imported ${totalTouched} ${totalTouched === 1 ? "workspace" : "workspaces"} from shared pack.`
        : "Shared pack import finished with no new workspaces added."
    );
    onPackImported?.(summary.firstWorkspaceId);
  }

  return (
    <>
      <div className="space-y-6">
        <section className="space-y-3">
          <div>
            <h3 className="text-xs font-semibold tracking-wider text-ink-muted uppercase">
              Personal Backup
            </h3>
            <p className="mt-0.5 text-xs text-ink-faint">
              Full database backup and destructive restore for your own machines.
            </p>
          </div>

          <div className="rounded-lg border border-rule bg-surface/70 p-4">
            <p className="text-[13px] font-medium text-ink">Export data backup</p>
            <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
              Download all workspaces, resources, scripts and timer history as a
              single JSON file. You will be offered a password, which encrypts the
              file — a backup opened on another computer, on either Windows or
              macOS, asks for the same password.
            </p>
            <button
              onClick={() => setAskingExportPassword(true)}
              disabled={exporting}
              className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
            >
              {exporting ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <Download size={13} />
              )}
              Export data backup
            </button>
          </div>

          <div className="rounded-lg border border-rule bg-surface/70 p-4">
            <p className="text-[13px] font-medium text-ink">Restore backup</p>
            <p className="mt-0.5 mb-2 text-xs leading-relaxed text-ink-faint">
              Restore from an orion_backup.json file. Your workspace, resource and
              script ordering is preserved.
              <span className="text-caution-ink">
                {" "}
                This replaces all existing data.
              </span>
            </p>
            <p className="mb-3 flex items-start gap-1.5 text-xs leading-relaxed text-ink-faint">
              <Sparkles size={12} className="mt-0.5 shrink-0 text-accent-ink" />
              <span>
                Using semantic search? A restore clears the AI index, so rebuild
                it afterwards in the{" "}
                <span className="text-ink-muted">AI Search</span> tab.
              </span>
            </p>
            <input
              ref={fileInputRef}
              type="file"
              accept=".json,application/json"
              onChange={onFileChosen}
              className="hidden"
            />
            <button
              onClick={() => fileInputRef.current?.click()}
              disabled={importing}
              className="flex items-center gap-1.5 rounded bg-raised-hover px-3 py-1.5 text-xs font-medium text-ink-strong transition-colors enabled:hover:bg-ink-ghost disabled:cursor-not-allowed disabled:opacity-40"
            >
              {importing ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <Upload size={13} />
              )}
              Restore backup…
            </button>
          </div>
        </section>

        <section className="space-y-3">
          <div>
            <h3 className="text-xs font-semibold tracking-wider text-ink-muted uppercase">
              Share Workspaces
            </h3>
            <p className="mt-0.5 text-xs text-ink-faint">
              Share selected workspaces as privacy-safe{" "}
              <span className="font-mono">.orionpack</span> files without wiping
              the recipient&apos;s setup.
            </p>
          </div>

          <div className="rounded-lg border border-rule bg-surface/70 p-4">
            <p className="text-[13px] font-medium text-ink">
              Export shared pack
            </p>
            <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
              Choose one or more workspaces to share. Secret env var values,
              timer logs, global scripts and browser profiles are excluded, and
              local paths become portable stubs by default.
            </p>
            <button
              onClick={() => {
                onError(null);
                setStatusMessage(null);
                setSharingPack(true);
              }}
              className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
            >
              <Share2 size={13} />
              Export selected…
            </button>
          </div>

          <div className="rounded-lg border border-rule bg-surface/70 p-4">
            <p className="text-[13px] font-medium text-ink">
              Import shared pack
            </p>
            <p className="mt-0.5 mb-3 text-xs leading-relaxed text-ink-faint">
              Add workspaces from a shared{" "}
              <span className="font-mono">.orionpack</span> file alongside your
              existing setup without replacing anything.
            </p>
            <input
              ref={packFileInputRef}
              type="file"
              accept=".orionpack,.json,application/json"
              onChange={(e) => void onPackFileChosen(e)}
              className="hidden"
            />
            <button
              onClick={() => packFileInputRef.current?.click()}
              disabled={loadingPackPreview}
              className="flex items-center gap-1.5 rounded bg-raised-hover px-3 py-1.5 text-xs font-medium text-ink-strong transition-colors enabled:hover:bg-ink-ghost disabled:cursor-not-allowed disabled:opacity-40"
            >
              {loadingPackPreview ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <Upload size={13} />
              )}
              Import shared pack…
            </button>
          </div>
        </section>

        {statusMessage && (
          <p className="flex items-center gap-1.5 px-1 text-xs text-positive-ink">
            <Check size={12} />
            {statusMessage}
          </p>
        )}
      </div>

      {askingExportPassword && (
        <ExportPasswordDialog
          busy={exporting}
          onCancel={() => setAskingExportPassword(false)}
          onConfirm={(password) => void runExport(password)}
        />
      )}

      {sharingPack && (
        <ShareExportDialog
          workspaces={workspaces}
          enabledModules={modules}
          onCancel={() => setSharingPack(false)}
          onError={onError}
          onExported={(filePath) => {
            setSharingPack(false);
            setStatusMessage(`Shared pack saved to ${filePath}`);
          }}
        />
      )}

      {pendingPack && (
        <ImportPackDialog
          fileName={pendingPack.fileName}
          fileText={pendingPack.fileText}
          preview={pendingPack.preview}
          enabledModules={modules}
          onCancel={() => setPendingPack(null)}
          onCompleted={handlePackImportCompleted}
          onError={onError}
        />
      )}

      {pendingFile && (
        <div
          role="dialog"
          aria-modal="true"
          onKeyDown={(e) => {
            if (e.key === "Escape") dismissImport();
          }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-void/70 backdrop-blur-sm"
        >
          <div className="mx-4 w-full max-w-md rounded-xl border border-rule-strong bg-surface p-5 shadow-2xl">
            <div className="mb-3 flex items-start gap-3">
              <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-danger/15 text-danger-ink">
                <AlertTriangle size={18} />
              </span>
              <div>
                <h3 className="text-sm font-semibold text-ink-strong">
                  Replace all data?
                </h3>
                <p className="mt-1 text-xs leading-relaxed text-ink-muted">
                  Importing{" "}
                  <span className="font-mono text-ink-muted">
                    {pendingFile.name}
                  </span>{" "}
                  will permanently delete your current workspaces, resources,
                  scripts and timer history before restoring the backup. This
                  cannot be undone.
                </p>
              </div>
            </div>

            {pendingEncrypted && (
              <div className="space-y-2">
                <p className="flex items-start gap-1.5 text-xs leading-relaxed text-ink-muted">
                  <Lock size={12} className="mt-0.5 shrink-0 text-accent-ink" />
                  <span>
                    This backup is encrypted. Enter the password it was exported
                    with.
                  </span>
                </p>
                <div className="flex items-center gap-2">
                  <input
                    type={revealImportPassword ? "text" : "password"}
                    value={importPassword}
                    onChange={(e) => setImportPassword(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void confirmImport();
                    }}
                    placeholder="Password"
                    aria-label="Password"
                    maxLength={256}
                    spellCheck={false}
                    autoFocus
                    className="min-w-0 flex-1 rounded bg-raised px-2 py-1.5 text-xs text-ink-strong placeholder-ink-faint outline-none ring-1 ring-transparent focus:ring-focus/50"
                  />
                  <button
                    onClick={() => setRevealImportPassword((r) => !r)}
                    title={
                      revealImportPassword ? "Hide password" : "Show password"
                    }
                    aria-label={
                      revealImportPassword ? "Hide password" : "Show password"
                    }
                    className="shrink-0 rounded p-1 text-ink-faint transition-colors hover:text-ink"
                  >
                    {revealImportPassword ? (
                      <EyeOff size={14} />
                    ) : (
                      <Eye size={14} />
                    )}
                  </button>
                </div>
                {importError && (
                  <p className="text-[11px] leading-relaxed text-danger-ink">
                    {importError}
                  </p>
                )}
              </div>
            )}
            <div className="mt-4 flex justify-end gap-2">
              <button
                onClick={dismissImport}
                className="flex items-center gap-1 rounded bg-raised px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors hover:bg-raised-hover"
              >
                <X size={12} />
                Cancel
              </button>
              <button
                autoFocus={!pendingEncrypted}
                onClick={() => void confirmImport()}
                disabled={importing || (pendingEncrypted && !importPassword)}
                className="flex items-center gap-1.5 rounded bg-danger px-3 py-1.5 text-xs font-medium text-danger-on transition-colors enabled:hover:bg-danger disabled:opacity-50"
              >
                {importing && <Loader2 size={12} className="animate-spin" />}
                Replace everything
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
