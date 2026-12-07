import { beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock, saveMock, writeTextFileMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  saveMock: vi.fn(),
  writeTextFileMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: saveMock,
}));

vi.mock("@tauri-apps/plugin-fs", () => ({
  writeTextFile: writeTextFileMock,
}));

import { exportAllData, exportBackupToFile } from "./settings";

describe("settings backup export API (E9)", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    saveMock.mockReset();
    writeTextFileMock.mockReset();
  });

  it("delegates save dialog and file writing to Rust export_backup_to_file without plugin-fs", async () => {
    invokeMock.mockResolvedValueOnce("C:\\backups\\orion_backup.json");

    const result = await exportBackupToFile("correct-horse");

    expect(result).toBe("C:\\backups\\orion_backup.json");
    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(invokeMock).toHaveBeenCalledWith("export_backup_to_file", {
      password: "correct-horse",
    });
    expect(saveMock).not.toHaveBeenCalled();
    expect(writeTextFileMock).not.toHaveBeenCalled();
  });

  it("returns null when the Rust save dialog is cancelled", async () => {
    invokeMock.mockResolvedValueOnce(null);

    const result = await exportBackupToFile(null);

    expect(result).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("export_backup_to_file", {
      password: null,
    });
    expect(saveMock).not.toHaveBeenCalled();
    expect(writeTextFileMock).not.toHaveBeenCalled();
  });

  it("keeps exportAllData calling export_all_data for E3 compatibility", async () => {
    invokeMock.mockResolvedValueOnce('{"version":2}');

    const json = await exportAllData(null);

    expect(json).toBe('{"version":2}');
    expect(invokeMock).toHaveBeenCalledWith("export_all_data", {
      password: null,
    });
  });
});
