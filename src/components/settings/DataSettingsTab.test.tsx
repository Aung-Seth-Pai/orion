import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "../../types";

const { exportPackToFile, scanPackExport } = vi.hoisted(() => ({
  exportPackToFile: vi.fn(),
  scanPackExport: vi.fn(),
}));

vi.mock("../../api/settings", () => ({
  exportBackupToFile: vi.fn(),
  importData: vi.fn(),
  inspectBackup: vi.fn(),
}));

vi.mock("../../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../../api/packs")>("../../api/packs");
  return {
    ...actual,
    exportPackToFile,
    scanPackExport,
  };
});

import DataSettingsTab from "./DataSettingsTab";

const WORKSPACES: Workspace[] = [
  {
    id: "ws-1",
    name: "Learn Guitar",
    color: "#38bdf8",
    icon: null,
    sortOrder: 0,
    createdAt: "2026-12-01T00:00:00Z",
    timerResetAt: 0,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  scanPackExport.mockResolvedValue([]);
});

describe("DataSettingsTab Personal Backup and Share Workspaces split", () => {
  it("renders distinct Personal Backup and Share Workspaces sections with separate actions", () => {
    render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        workspaces={WORKSPACES}
      />
    );

    expect(
      screen.getByRole("heading", { name: "Personal Backup" })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Share Workspaces" })
    ).toBeInTheDocument();

    expect(
      screen.getByRole("button", { name: "Export data backup" })
    ).toBeEnabled();
    expect(screen.getByRole("button", { name: "Import data…" })).toBeEnabled();

    expect(
      screen.getByRole("button", { name: "Export selected…" })
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "Import shared pack…" })
    ).toBeDisabled();
  });

  it("opens ShareExportDialog from Export selected… and reports saved pack path", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");

    render(
      <DataSettingsTab
        onError={vi.fn()}
        onDataReplaced={vi.fn()}
        workspaces={WORKSPACES}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "Export selected…" }));
    expect(
      screen.getByRole("dialog", { name: "Share workspaces" })
    ).toBeInTheDocument();

    fireEvent.click(screen.getByLabelText("Learn Guitar"));
    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(
        screen.getByText("Shared pack saved to C:\\packs\\learn-guitar.orionpack")
      ).toBeInTheDocument();
    });
  });
});
