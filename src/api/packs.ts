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
