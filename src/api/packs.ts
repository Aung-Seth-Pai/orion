import { invoke } from "@tauri-apps/api/core";

export type LocalPathExportMode = "portable_stubs" | "full_paths" | "exclude";

export interface PackExportOptions {
  includeScripts: boolean;
  includeEnvKeys: boolean;
  includeTasks: boolean;
  localPathMode: LocalPathExportMode;
}

export const DEFAULT_PACK_EXPORT_OPTIONS: PackExportOptions = {
  includeScripts: true,
  includeEnvKeys: true,
  includeTasks: false,
  localPathMode: "portable_stubs",
};

/**
 * Opens the native save dialog on the Rust side and writes the selected
 * workspaces as a privacy-safe `.orionpack` file. Returns the chosen file path,
 * or `null` when the user cancels the save dialog (with no DB work performed).
 */
export function exportPackToFile(
  workspaceIds: string[],
  options: PackExportOptions,
  suggestedName?: string | null
): Promise<string | null> {
  return invoke<string | null>("export_pack_to_file", {
    workspaceIds,
    options,
    suggestedName: suggestedName ?? null,
  });
}
