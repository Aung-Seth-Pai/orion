import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Workspace } from "../types";

const { exportPackToFile, scanPackExport } = vi.hoisted(() => ({
  exportPackToFile: vi.fn(),
  scanPackExport: vi.fn(),
}));

vi.mock("../api/packs", async () => {
  const actual = await vi.importActual<typeof import("../api/packs")>("../api/packs");
  return {
    ...actual,
    exportPackToFile,
    scanPackExport,
  };
});

import ShareExportDialog from "./ShareExportDialog";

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
  {
    id: "ws-2",
    name: "Orion Core",
    color: "#6366f1",
    icon: null,
    sortOrder: 1,
    createdAt: "2026-12-02T00:00:00Z",
    timerResetAt: 0,
  },
];

const ALL_MODULES_ON = { tasks: true, automation: true } as const;

beforeEach(() => {
  vi.clearAllMocks();
  scanPackExport.mockResolvedValue([]);
});

describe("ShareExportDialog", () => {
  it("initializes with Scripts and Env var keys checked, Tasks unchecked, and Portable stubs selected", async () => {
    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    expect(screen.getByLabelText("Learn Guitar")).toBeChecked();
    expect(screen.getByLabelText("Orion Core")).not.toBeChecked();

    expect(screen.getByLabelText(/Scripts/i)).toBeChecked();
    expect(screen.getByLabelText(/Environment variable keys/i)).toBeChecked();
    expect(screen.getByLabelText(/Tasks/i)).not.toBeChecked();

    expect(screen.getByRole("radio", { name: "Portable stubs" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Full paths" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Exclude" })).not.toBeChecked();

    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalledWith(["ws-1"], true);
    });
  });

  it("disables export until at least one workspace is selected and submits single-select with suggested name", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();
    const onError = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={onError}
      />
    );

    const exportBtn = screen.getByRole("button", { name: /Export pack/i });
    expect(exportBtn).toBeDisabled();

    fireEvent.click(screen.getByLabelText("Learn Guitar"));
    expect(exportBtn).toBeEnabled();

    fireEvent.click(exportBtn);

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: true,
        includeEnvKeys: true,
        includeTasks: false,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar",
      null
    );
    expect(onError).toHaveBeenCalledWith(null);
  });

  it("submits multi-select with null suggested name and customized options", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\orion-workspaces.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    fireEvent.click(screen.getByLabelText("Orion Core"));
    fireEvent.click(screen.getByLabelText(/Scripts/i));
    fireEvent.click(screen.getByLabelText(/Tasks/i));
    fireEvent.click(screen.getByRole("radio", { name: "Exclude" }));

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\orion-workspaces.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1", "ws-2"],
      {
        includeScripts: false,
        includeEnvKeys: true,
        includeTasks: true,
        localPathMode: "exclude",
      },
      null,
      null
    );
  });

  it("closes quietly on save-dialog cancel and surfaces backend errors", async () => {
    const onCancel = vi.fn();
    const onExported = vi.fn();
    const onError = vi.fn();

    exportPackToFile.mockResolvedValueOnce(null);
    const { rerender } = render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={onCancel}
        onExported={onExported}
        onError={onError}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));
    await waitFor(() => {
      expect(onCancel).toHaveBeenCalledTimes(1);
    });
    expect(onExported).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalledWith(expect.any(String));

    onCancel.mockClear();
    onError.mockClear();
    exportPackToFile.mockRejectedValueOnce("disk full");
    rerender(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        onCancel={onCancel}
        onExported={onExported}
        onError={onError}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));
    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith("disk full");
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("displays non-blocking secret-scan warnings and refreshes them when selection or scripts toggle changes", async () => {
    scanPackExport
      .mockResolvedValueOnce([
        {
          scriptId: "s1",
          workspaceId: "ws-1",
          scriptTitle: "Deploy Prod",
          matches: [
            { kind: "homePath" },
            { kind: "username" },
            { kind: "envValue", envKey: "SPOTIFY_TOKEN" },
          ],
        },
      ])
      .mockResolvedValueOnce([
        {
          scriptId: "s1",
          workspaceId: "ws-1",
          scriptTitle: "Deploy Prod",
          matches: [{ kind: "homePath" }],
        },
        {
          scriptId: "s2",
          workspaceId: "ws-2",
          scriptTitle: "Sync Keys",
          matches: [{ kind: "envValue", envKey: "CORP_SECRET" }],
        },
      ]);

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalledWith(["ws-1"], true);
    });
    const warningBanner = await screen.findByRole("status", {
      name: "Script secret warnings",
    });
    expect(within(warningBanner).getByText("Deploy Prod")).toBeInTheDocument();
    expect(within(warningBanner).getByText(/home path/i)).toBeInTheDocument();
    expect(within(warningBanner).getByText(/username/i)).toBeInTheDocument();
    expect(within(warningBanner).getByText(/SPOTIFY_TOKEN/)).toBeInTheDocument();
    // Warning is strictly non-blocking: export remains enabled.
    expect(screen.getByRole("button", { name: /Export pack/i })).toBeEnabled();

    // Selecting another workspace refreshes warnings.
    fireEvent.click(screen.getByLabelText("Orion Core"));
    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalledWith(["ws-1", "ws-2"], true);
    });
    expect(await screen.findByText("Sync Keys")).toBeInTheDocument();
    expect(screen.getByText(/CORP_SECRET/)).toBeInTheDocument();

    // Turning off Scripts clears the warning block immediately.
    fireEvent.click(screen.getByLabelText(/Scripts/i));
    await waitFor(() => {
      expect(screen.queryByText("Deploy Prod")).not.toBeInTheDocument();
    });
    expect(screen.queryByText("Sync Keys")).not.toBeInTheDocument();
  });

  it("renders the script secret warning directly beneath Scripts and before Env var keys and Tasks", async () => {
    scanPackExport.mockResolvedValueOnce([
      {
        scriptId: "s1",
        workspaceId: "ws-1",
        scriptTitle: "Deploy Prod",
        matches: [{ kind: "homePath" }],
      },
    ]);

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    const warningBanner = await screen.findByRole("status", {
      name: "Script secret warnings",
    });
    const scriptsCheckbox = screen.getByLabelText(/Scripts/i);
    const envKeysCheckbox = screen.getByLabelText(/Environment variable keys/i);
    const tasksCheckbox = screen.getByLabelText(/Tasks/i);

    expect(
      scriptsCheckbox.compareDocumentPosition(warningBanner) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      warningBanner.compareDocumentPosition(envKeysCheckbox) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(
      warningBanner.compareDocumentPosition(tasksCheckbox) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    fireEvent.click(scriptsCheckbox);
    await waitFor(() => {
      expect(
        screen.queryByRole("status", { name: "Script secret warnings" })
      ).not.toBeInTheDocument();
    });
  });

  it("switches Local folders & files via a 3-way segmented control showing only the active caption", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    const radioGroup = screen.getByRole("radiogroup", {
      name: /Local folders & files/i,
    });
    const portableRadio = within(radioGroup).getByRole("radio", {
      name: "Portable stubs",
    });
    const fullPathsRadio = within(radioGroup).getByRole("radio", {
      name: "Full paths",
    });
    const excludeRadio = within(radioGroup).getByRole("radio", {
      name: "Exclude",
    });

    // Only the active choice's caption is rendered beneath the segmented control.
    expect(portableRadio).toBeChecked();
    expect(screen.getByText(/hides your username/i)).toBeInTheDocument();
    expect(screen.queryByText(/absolute local paths/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/web links only/i)).not.toBeInTheDocument();

    fireEvent.click(fullPathsRadio);
    expect(fullPathsRadio).toBeChecked();
    expect(screen.getByText(/absolute local paths/i)).toBeInTheDocument();
    expect(screen.queryByText(/hides your username/i)).not.toBeInTheDocument();

    fireEvent.click(excludeRadio);
    expect(excludeRadio).toBeChecked();
    expect(screen.getByText(/web links only/i)).toBeInTheDocument();
    expect(screen.queryByText(/absolute local paths/i)).not.toBeInTheDocument();

    // Switch back to Full paths and submit to verify localPathMode payload.
    fireEvent.click(fullPathsRadio);
    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: true,
        includeEnvKeys: true,
        includeTasks: false,
        localPathMode: "full_paths",
      },
      "Learn Guitar",
      null
    );
  });

  it("supports optional password encryption toggle with matching validation and submits password", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    const encryptToggle = screen.getByLabelText(/Encrypt with password/i);
    expect(encryptToggle).not.toBeChecked();
    expect(screen.queryByLabelText("Password")).not.toBeInTheDocument();

    fireEvent.click(encryptToggle);
    expect(encryptToggle).toBeChecked();

    const passwordInput = screen.getByLabelText("Password");
    const confirmInput = screen.getByLabelText("Confirm password");
    const exportBtn = screen.getByRole("button", { name: /export/i });

    expect(exportBtn).toBeDisabled();
    expect(screen.getByText(/cannot be opened/i)).toBeInTheDocument();

    fireEvent.change(passwordInput, { target: { value: "four-random-words" } });
    fireEvent.change(confirmInput, { target: { value: "four-random-wordz" } });
    expect(screen.getByText(/do not match/i)).toBeInTheDocument();
    expect(exportBtn).toBeDisabled();

    // Show/hide password toggle works.
    expect(passwordInput).toHaveAttribute("type", "password");
    fireEvent.click(screen.getByLabelText("Show password"));
    expect(passwordInput).toHaveAttribute("type", "text");

    fireEvent.change(confirmInput, { target: { value: "four-random-words" } });
    expect(exportBtn).toBeEnabled();

    fireEvent.click(exportBtn);

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: true,
        includeEnvKeys: true,
        includeTasks: false,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar",
      "four-random-words"
    );
  });

  it("renders a wider two-column split layout with Workspaces on the left, Export options on the right, and custom-styled checkboxes", async () => {
    const manyWorkspaces: Workspace[] = [
      ...WORKSPACES,
      {
        id: "ws-3",
        name: "QA",
        color: "#10b981",
        icon: null,
        sortOrder: 2,
        createdAt: "2026-12-03T00:00:00Z",
        timerResetAt: 0,
      },
      {
        id: "ws-4",
        name: "Design Lab",
        color: "#f59e0b",
        icon: null,
        sortOrder: 3,
        createdAt: "2026-12-04T00:00:00Z",
        timerResetAt: 0,
      },
      {
        id: "ws-5",
        name: "Reading List",
        color: "#ec4899",
        icon: null,
        sortOrder: 4,
        createdAt: "2026-12-05T00:00:00Z",
        timerResetAt: 0,
      },
    ];

    render(
      <ShareExportDialog
        workspaces={manyWorkspaces}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    const dialog = screen.getByRole("dialog", { name: "Share workspaces" });
    expect(dialog.querySelector(".max-w-2xl")).not.toBeNull();

    const workspacesRegion = screen.getByRole("region", { name: /Workspaces/i });
    const optionsRegion = screen.getByRole("region", { name: /Export options/i });

    expect(
      workspacesRegion.compareDocumentPosition(optionsRegion) &
        Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    // Left column holds the count header, Select all / Clear toggle, and all workspaces.
    expect(within(workspacesRegion).getByText(/Workspaces/i)).toBeInTheDocument();
    expect(within(workspacesRegion).getByText(/\(1\/5\)/)).toBeInTheDocument();
    expect(within(workspacesRegion).getByLabelText("Learn Guitar")).toBeChecked();
    expect(within(workspacesRegion).getByLabelText("Reading List")).not.toBeChecked();

    // Right column holds Include, Local folders & files, and Security.
    expect(within(optionsRegion).getByLabelText(/Scripts/i)).toBeChecked();
    expect(
      within(optionsRegion).getByLabelText(/Environment variable keys/i)
    ).toBeChecked();
    expect(within(optionsRegion).getByLabelText(/Tasks/i)).not.toBeChecked();
    expect(
      within(optionsRegion).getByRole("radiogroup", {
        name: /Local folders & files/i,
      })
    ).toBeInTheDocument();
    expect(
      within(optionsRegion).getByLabelText(/Encrypt with password/i)
    ).not.toBeChecked();

    // Every checkbox uses a custom token control (sr-only native input) rather than raw native styling.
    const checkboxes = screen.getAllByRole("checkbox");
    expect(checkboxes.length).toBe(9);
    for (const checkbox of checkboxes) {
      expect(checkbox).toHaveClass("sr-only");
    }

    // Select all / Clear updates every workspace and the header counter.
    fireEvent.click(
      within(workspacesRegion).getByRole("button", { name: "Select all" })
    );
    expect(within(workspacesRegion).getByText(/\(5\/5\)/)).toBeInTheDocument();
    expect(within(workspacesRegion).getByLabelText("Reading List")).toBeChecked();

    fireEvent.click(
      within(workspacesRegion).getByRole("button", { name: "Clear" })
    );
    expect(within(workspacesRegion).getByText(/\(0\/5\)/)).toBeInTheDocument();
    expect(
      within(workspacesRegion).getByLabelText("Learn Guitar")
    ).not.toBeChecked();

    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalled();
    });
  });

  it("updates the live footer selection summary with workspace count and suggested pack filename", async () => {
    const workspaces: Workspace[] = [
      ...WORKSPACES,
      {
        id: "ws-3",
        name: "QA & Staging",
        color: "#10b981",
        icon: null,
        sortOrder: 2,
        createdAt: "2026-12-03T00:00:00Z",
        timerResetAt: 0,
      },
    ];

    render(
      <ShareExportDialog
        workspaces={workspaces}
        initialWorkspaceId="ws-1"
        enabledModules={ALL_MODULES_ON}
        onCancel={vi.fn()}
        onExported={vi.fn()}
        onError={vi.fn()}
      />
    );

    const summary = screen.getByRole("status", { name: "Selection summary" });
    expect(summary).toHaveTextContent("1 workspace");
    expect(summary).toHaveTextContent("learn-guitar.orionpack");

    // Multi-select switches count pluralization and suggested pack filename.
    fireEvent.click(screen.getByLabelText("Orion Core"));
    expect(summary).toHaveTextContent("2 workspaces");
    expect(summary).toHaveTextContent("orion-workspaces.orionpack");

    // Switching to a different single workspace updates the slugged filename hint.
    fireEvent.click(screen.getByLabelText("Learn Guitar"));
    fireEvent.click(screen.getByLabelText("Orion Core"));
    fireEvent.click(screen.getByLabelText("QA & Staging"));
    expect(summary).toHaveTextContent("1 workspace");
    expect(summary).toHaveTextContent("qa-staging.orionpack");

    // Clearing all shows empty selection summary with no filename hint.
    fireEvent.click(screen.getByLabelText("QA & Staging"));
    expect(summary).toHaveTextContent("No workspaces selected");
    expect(summary).not.toHaveTextContent(".orionpack");

    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalled();
    });
  });

  it("hides Scripts and Environment variable keys, forces them false, and skips secret scanning when Automation is OFF", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={{ tasks: true, automation: false }}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    expect(screen.queryByLabelText(/Scripts/i)).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText(/Environment variable keys/i)
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("group", { name: "Include" })
    ).toBeInTheDocument();
    const tasksCheckbox = screen.getByLabelText(/Tasks/i);
    expect(tasksCheckbox).not.toBeChecked();
    expect(scanPackExport).not.toHaveBeenCalled();

    fireEvent.click(tasksCheckbox);
    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: false,
        includeEnvKeys: false,
        includeTasks: true,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar",
      null
    );
    expect(scanPackExport).not.toHaveBeenCalled();
  });

  it("hides Tasks and forces includeTasks false when Tasks module is OFF", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={{ tasks: false, automation: true }}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    expect(screen.getByLabelText(/Scripts/i)).toBeChecked();
    expect(screen.getByLabelText(/Environment variable keys/i)).toBeChecked();
    expect(screen.queryByLabelText(/Tasks/i)).not.toBeInTheDocument();

    await waitFor(() => {
      expect(scanPackExport).toHaveBeenCalledWith(["ws-1"], true);
    });

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: true,
        includeEnvKeys: true,
        includeTasks: false,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar",
      null
    );
  });

  it("omits the Include section entirely and forces all optional flags false when both modules are OFF", async () => {
    exportPackToFile.mockResolvedValueOnce("C:\\packs\\learn-guitar.orionpack");
    const onExported = vi.fn();

    render(
      <ShareExportDialog
        workspaces={WORKSPACES}
        initialWorkspaceId="ws-1"
        enabledModules={{ tasks: false, automation: false }}
        onCancel={vi.fn()}
        onExported={onExported}
        onError={vi.fn()}
      />
    );

    expect(screen.queryByRole("group", { name: "Include" })).not.toBeInTheDocument();
    expect(screen.queryByText("Include")).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/Scripts/i)).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText(/Environment variable keys/i)
    ).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/Tasks/i)).not.toBeInTheDocument();
    expect(scanPackExport).not.toHaveBeenCalled();

    // Core sections stay present.
    expect(
      screen.getByRole("region", { name: /Workspaces/i })
    ).toBeInTheDocument();
    expect(
      screen.getByRole("radiogroup", { name: /Local folders & files/i })
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/Encrypt with password/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Export pack/i }));

    await waitFor(() => {
      expect(onExported).toHaveBeenCalledWith("C:\\packs\\learn-guitar.orionpack");
    });
    expect(exportPackToFile).toHaveBeenCalledWith(
      ["ws-1"],
      {
        includeScripts: false,
        includeEnvKeys: false,
        includeTasks: false,
        localPathMode: "portable_stubs",
      },
      "Learn Guitar",
      null
    );
  });
});
