import { invoke } from "@tauri-apps/api/core";

export type LocalPathExportMode = "portable_stubs" | "full_paths" | "exclude";

export interface PackExportOptions {
  includeScripts: boolean;
  includeEnvKeys: boolean;
  includeTasks: boolean;
  localPathMode: LocalPathExportMode;
}

export type SecretMatchKind = "homePath" | "username" | "envValue";

export interface SecretMatch {
  kind: SecretMatchKind;
  envKey?: string;
}

export interface ScriptSecretWarning {
  scriptId: string;
  workspaceId: string;
  scriptTitle: string;
  matches: SecretMatch[];
}

export type PackFileKind = "workspacePack" | "fullBackup";

/**
 * COMPROMISE(028): Conflicts only offer `"skip"` in this tracer bullet;
 * `"merge"` (default) and `"copy"` are added in
 * `issues/029-conflict-merge-copy-encrypted-and-backup-import.md`.
 */
export type ConflictAction = "skip";

export interface WorkspaceImportChoice {
  packWorkspaceId: string;
  include: boolean;
  conflictAction: ConflictAction;
}

export interface PackPreviewScript {
  workspaceId: string;
  workspaceName: string;
  title: string;
  scriptType: string;
  runnable: boolean;
  scriptLabel: string;
}

export interface PackPreviewWorkspace {
  packWorkspaceId: string;
  name: string;
  color: string | null;
  icon: string | null;
  resourceCount: number;
  scriptCount: number;
  taskCount: number;
  envVarCount: number;
  conflict: boolean;
  existingWorkspaceId: string | null;
  existingWorkspaceName: string | null;
}

export interface PackPreview {
  status: "ready" | "needsPassword";
  fileKind: PackFileKind | null;
  sourceOs: string | null;
  exportedAt: string | null;
  workspaces: PackPreviewWorkspace[];
  scripts: PackPreviewScript[];
}

export interface SkippedImportItem {
  kind: string;
  title: string;
  reason: string;
}

export interface PackImportSummary {
  workspacesAdded: number;
  workspacesMerged: number;
  workspacesSkipped: number;
  resourcesAdded: number;
  resourcesSkipped: number;
  scriptsAdded: number;
  scriptsSkipped: number;
  tasksAdded: number;
  tasksSkipped: number;
  envVarsAdded: number;
  envVarsSkipped: number;
  envVarsNeedingValues: number;
  skippedItems: SkippedImportItem[];
  unrunnableScripts: string[];
  unrunnableCount: number;
  unrunnableTypes: string[];
  firstWorkspaceId: string | null;
}

export const DEFAULT_PACK_EXPORT_OPTIONS: PackExportOptions = {
  includeScripts: true,
  includeEnvKeys: true,
  includeTasks: false,
  localPathMode: "portable_stubs",
};

/**
 * Scans selected workspaces' automation scripts for potential hard-coded
 * secrets (home path, username, or current env var values) before pack export.
 */
export function scanPackExport(
  workspaceIds: string[],
  includeScripts: boolean
): Promise<ScriptSecretWarning[]> {
  return invoke<ScriptSecretWarning[]>("scan_pack_export", {
    workspaceIds,
    includeScripts,
  });
}

/**
 * Opens the native save dialog on the Rust side and writes the selected
 * workspaces as a privacy-safe `.orionpack` file, optionally encrypted with
 * `password`. Returns the chosen file path, or `null` when the user cancels
 * the save dialog (with no DB work or key derivation performed).
 */
export function exportPackToFile(
  workspaceIds: string[],
  options: PackExportOptions,
  suggestedName?: string | null,
  password?: string | null
): Promise<string | null> {
  return invoke<string | null>("export_pack_to_file", {
    workspaceIds,
    options,
    suggestedName: suggestedName ?? null,
    password: password ?? null,
  });
}

/**
 * Classifies and previews a `.orionpack` file without modifying the database.
 */
export function previewWorkspacePack(
  text: string,
  password?: string | null
): Promise<PackPreview> {
  return invoke<PackPreview>("preview_workspace_pack", {
    text,
    password: password ?? null,
  });
}

/**
 * Plans and atomically imports the selected workspaces from a `.orionpack` file.
 */
export function importWorkspacePack(
  text: string,
  choices: WorkspaceImportChoice[],
  password?: string | null
): Promise<PackImportSummary> {
  return invoke<PackImportSummary>("import_workspace_pack", {
    text,
    password: password ?? null,
    choices,
  });
}
