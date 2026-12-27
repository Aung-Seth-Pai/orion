import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Resource, TimerController, Workspace } from "../types";
import type { PlatformInfo } from "../utils/platform";

const {
  getResources,
  createResource,
  updateResource,
  deleteResource,
  launchResource,
  linkResourceLocalPath,
  reorderResources,
  suggestResources,
  findResourceByTarget,
  getWorkspaceTime,
  resetWorkspaceTime,
  getTasks,
  getScripts,
  invoke,
  confirmDialog,
  writeText,
} = vi.hoisted(() => ({
  getResources: vi.fn(),
  createResource: vi.fn(),
  updateResource: vi.fn(),
  deleteResource: vi.fn(),
  launchResource: vi.fn(),
  linkResourceLocalPath: vi.fn(),
  reorderResources: vi.fn(),
  suggestResources: vi.fn(),
  findResourceByTarget: vi.fn(),
  getWorkspaceTime: vi.fn(),
  resetWorkspaceTime: vi.fn(),
  getTasks: vi.fn(),
  getScripts: vi.fn(),
  invoke: vi.fn(),
  confirmDialog: vi.fn(),
  writeText: vi.fn(),
}));

vi.mock("../api/resources", () => ({
  getResources,
  createResource,
  updateResource,
  deleteResource,
  launchResource,
  linkResourceLocalPath,
  reorderResources,
  suggestResources,
  findResourceByTarget,
}));

vi.mock("../api/timers", () => ({
  getWorkspaceTime,
  resetWorkspaceTime,
}));

vi.mock("../api/tasks", () => ({
  getTasks,
  createTask: vi.fn(),
  updateTaskStatus: vi.fn(),
  deleteTask: vi.fn(),
}));

vi.mock("../api/scripts", () => ({
  getScripts,
  createScript: vi.fn(),
  updateScript: vi.fn(),
  deleteScript: vi.fn(),
  executeScript: vi.fn(),
  reorderScripts: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: confirmDialog,
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText,
}));

import { loadPlatform } from "../utils/platform";
import ResourcesPanel from "./ResourcesPanel";

const WORKSPACE: Workspace = {
  id: "ws-1",
  name: "Docs",
  color: "#6366f1",
  icon: null,
  sortOrder: 0,
  createdAt: "2026-12-01T00:00:00Z",
  timerResetAt: 0,
};

const TIMER: TimerController = {
  states: {},
  pomodoroSeconds: 1500,
  logVersion: 0,
  markChanged: vi.fn(),
  start: vi.fn(),
  stop: vi.fn(),
  reset: vi.fn(),
};

const WINDOWS_PLATFORM: PlatformInfo = {
  os: "windows",
  runnableScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node"],
  allScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node", "zsh", "bash"],
  browsers: ["default", "system", "chrome", "edge", "firefox"],
  terminalLabel: "Windows Terminal",
  fileManagerLabel: "Explorer",
  pathSeparator: "\\",
  defaultShortcut: "CmdOrCtrl+Shift+O",
};

const MACOS_PLATFORM: PlatformInfo = {
  os: "macos",
  runnableScriptTypes: ["zsh", "bash", "python", "node"],
  allScriptTypes: ["powershell", "cmd", "wsl_bash", "python", "node", "zsh", "bash"],
  browsers: ["default", "system", "safari", "chrome", "edge", "firefox"],
  terminalLabel: "Terminal",
  fileManagerLabel: "Finder",
  pathSeparator: "/",
  defaultShortcut: "CmdOrCtrl+Alt+O",
};

beforeEach(async () => {
  vi.clearAllMocks();
  getResources.mockResolvedValue([]);
  getWorkspaceTime.mockResolvedValue(0);
  getTasks.mockResolvedValue([]);
  getScripts.mockResolvedValue([]);
  suggestResources.mockResolvedValue([]);
  findResourceByTarget.mockResolvedValue(null);
  invoke.mockResolvedValueOnce(WINDOWS_PLATFORM);
  await loadPlatform();
});

describe("ResourcesPanel browser dropdown and profile field", () => {
  it("offers a single Default option labelled with the current global browser followed by platform browsers without System default", async () => {
    const { rerender } = render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Add resource/i }));
    await waitFor(() => expect(getResources).toHaveBeenCalled());

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    const optionTexts = Array.from(select.options).map((o) => o.text);
    const optionValues = Array.from(select.options).map((o) => o.value);

    expect(optionValues).toEqual(["default", "chrome", "edge", "firefox"]);
    expect(optionTexts).toEqual([
      "Default (Chrome)",
      "Chrome",
      "Edge",
      "Firefox",
    ]);
    expect(optionValues).not.toContain("system");
    expect(optionTexts).not.toContain("System default");

    // Updating the global default browser immediately updates the Default (...) label.
    rerender(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="system"
      />
    );
    expect(select.options[0].text).toBe("Default (System default)");

    rerender(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="firefox"
      />
    );
    expect(select.options[0].text).toBe("Default (Firefox)");
  });

  it("includes Safari on macOS while keeping a single Default option", async () => {
    invoke.mockResolvedValueOnce(MACOS_PLATFORM);
    await loadPlatform();

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="system"
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Add resource/i }));
    await waitFor(() => expect(getResources).toHaveBeenCalled());

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(Array.from(select.options).map((o) => o.value)).toEqual([
      "default",
      "safari",
      "chrome",
      "edge",
      "firefox",
    ]);
    expect(Array.from(select.options).map((o) => o.text)).toEqual([
      "Default (System default)",
      "Safari",
      "Chrome",
      "Edge",
      "Firefox",
    ]);
  });

  it("hides the profile field when on default without deleting the entered profile value", async () => {
    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /Add resource/i }));
    await waitFor(() => expect(getResources).toHaveBeenCalled());
    const select = screen.getByRole("combobox") as HTMLSelectElement;

    // On default, profile input is hidden (not merely disabled).
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    // Selecting Chrome reveals the profile field.
    fireEvent.change(select, { target: { value: "chrome" } });
    const profileInput = screen.getByPlaceholderText(/Profile/i);
    expect(profileInput).toBeInTheDocument();
    fireEvent.change(profileInput, { target: { value: "Profile 2" } });

    // Switching back to Default hides the field.
    fireEvent.change(select, { target: { value: "default" } });
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    // Switching back to Chrome restores the entered profile value.
    fireEvent.change(select, { target: { value: "chrome" } });
    expect(screen.getByPlaceholderText(/Profile/i)).toHaveValue("Profile 2");
  });

  it("preserves stored profileName when editing an existing link from Chrome to Default", async () => {
    const existing: Resource = {
      id: "res-1",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "GitHub",
      targetPath: "https://github.com",
      preferredApp: "chrome",
      profileName: "Work",
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };
    getResources.mockResolvedValue([existing]);
    updateResource.mockResolvedValue({
      ...existing,
      preferredApp: "default",
      profileName: "Work",
    });

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="firefox"
      />
    );

    await screen.findByText("GitHub");
    fireEvent.click(screen.getByTitle("Edit resource"));

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("chrome");
    expect(Array.from(select.options).map((o) => o.value)).toEqual([
      "default",
      "chrome",
      "edge",
      "firefox",
    ]);
    expect(select.options[0].text).toBe("Default (Firefox)");
    expect(screen.getByPlaceholderText(/Profile/i)).toHaveValue("Work");

    // Switch to Default (Firefox) -> profile field hides without wiping stored value.
    fireEvent.change(select, { target: { value: "default" } });
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Save$/i }));

    await waitFor(() => {
      expect(updateResource).toHaveBeenCalledTimes(1);
    });
    const [updatedId, patch] = updateResource.mock.calls[0];
    expect(updatedId).toBe("res-1");
    expect(patch.preferredApp).toBe("default");
    // Must omit profileName so the stored DB value is NOT overwritten or deleted.
    expect(patch).not.toHaveProperty("profileName");
  });

  it("normalizes a legacy system preferredApp cleanly in the inline editor without offering System default", async () => {
    const legacySystem: Resource = {
      id: "res-legacy-sys",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "Legacy System Link",
      targetPath: "https://example.com",
      preferredApp: "system",
      profileName: "SavedProfile",
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };
    getResources.mockResolvedValue([legacySystem]);
    updateResource.mockResolvedValue({
      ...legacySystem,
      preferredApp: "default",
    });

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    await screen.findByText("Legacy System Link");
    fireEvent.click(screen.getByTitle("Edit resource"));

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("default");
    expect(Array.from(select.options).map((o) => o.value)).toEqual([
      "default",
      "chrome",
      "edge",
      "firefox",
    ]);
    expect(select.options[0].text).toBe("Default (Chrome)");
    expect(screen.queryByPlaceholderText(/Profile/i)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Save$/i }));

    await waitFor(() => {
      expect(updateResource).toHaveBeenCalledTimes(1);
    });
    const [updatedId, patch] = updateResource.mock.calls[0];
    expect(updatedId).toBe("res-legacy-sys");
    expect(patch.preferredApp).toBe("default");
    expect(patch).not.toHaveProperty("profileName");
  });

  it("preserves an unavailable cross-platform browser in the inline editor without offering System default", async () => {
    const safariLink: Resource = {
      id: "res-safari",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "Apple Docs",
      targetPath: "https://developer.apple.com",
      preferredApp: "safari",
      profileName: null,
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };
    getResources.mockResolvedValue([safariLink]);

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        defaultBrowser="chrome"
      />
    );

    await screen.findByText("Apple Docs");
    fireEvent.click(screen.getByTitle("Edit resource"));

    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("safari");
    expect(Array.from(select.options).map((o) => o.value)).toEqual([
      "safari",
      "default",
      "chrome",
      "edge",
      "firefox",
    ]);
    expect(Array.from(select.options).map((o) => o.text)).toEqual([
      "Safari — not on this platform",
      "Default (Chrome)",
      "Chrome",
      "Edge",
      "Firefox",
    ]);
  });
});

describe("ResourcesPanel unlinked local items and native relinking", () => {
  it("renders portable stubs and foreign-OS local paths dimmed with an Unlinked badge, tooltip, disabled launch, and Link local path action", async () => {
    const folderStub: Resource = {
      id: "res-folder-stub",
      workspaceId: WORKSPACE.id,
      type: "folder",
      title: "Project Repo",
      targetPath: "orion",
      preferredApp: "default",
      profileName: null,
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };
    const fileStub: Resource = {
      id: "res-file-stub",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "Specs PDF",
      targetPath: "file:Specs.pdf",
      preferredApp: "default",
      profileName: null,
      sortOrder: 1,
      createdAt: "2026-12-01T00:00:00Z",
    };
    const foreignFolder: Resource = {
      id: "res-foreign-folder",
      workspaceId: WORKSPACE.id,
      type: "folder",
      title: "Mac Backup Folder",
      targetPath: "/Users/alice/code/orion",
      preferredApp: "default",
      profileName: null,
      sortOrder: 2,
      createdAt: "2026-12-01T00:00:00Z",
    };
    const webLink: Resource = {
      id: "res-web",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "Orion Docs",
      targetPath: "https://orion.dev/docs",
      preferredApp: "default",
      profileName: null,
      sortOrder: 3,
      createdAt: "2026-12-01T00:00:00Z",
    };

    getResources.mockResolvedValue([folderStub, fileStub, foreignFolder, webLink]);

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
      />
    );

    const folderRow = (await screen.findByText("Project Repo")).closest("li")!;
    const fileRow = screen.getByText("Specs PDF").closest("li")!;
    const foreignRow = screen.getByText("Mac Backup Folder").closest("li")!;
    const webRow = screen.getByText("Orion Docs").closest("li")!;

    for (const row of [folderRow, fileRow, foreignRow]) {
      const badge = within(row).getByText("Unlinked");
      expect(badge).toBeInTheDocument();
      expect(badge.getAttribute("title")).toBeTruthy();
      expect(
        within(row).getByRole("button", { name: /Link local path…/i })
      ).toBeEnabled();
    }

    // Folder launch controls (IDE, Terminal, Open) and file Launch button are disabled.
    expect(within(folderRow).getByRole("button", { name: /^Open$/i })).toBeDisabled();
    expect(within(fileRow).getByRole("button", { name: /^Launch$/i })).toBeDisabled();
    expect(within(foreignRow).getByRole("button", { name: /^Open$/i })).toBeDisabled();

    // Normal web link is NOT unlinked and remains launchable.
    expect(within(webRow).queryByText("Unlinked")).not.toBeInTheDocument();
    expect(within(webRow).queryByRole("button", { name: /Link local path…/i })).not.toBeInTheDocument();
    expect(within(webRow).getByRole("button", { name: /^Launch$/i })).toBeEnabled();
  });

  it("relinks an unlinked item via linkResourceLocalPath and immediately makes it launchable (and handles cancel)", async () => {
    const fileStub: Resource = {
      id: "res-file-stub",
      workspaceId: WORKSPACE.id,
      type: "link",
      title: "Specs PDF",
      targetPath: "file:Specs.pdf",
      preferredApp: "default",
      profileName: null,
      sortOrder: 0,
      createdAt: "2026-12-01T00:00:00Z",
    };

    getResources.mockResolvedValue([fileStub]);
    // First click: user cancels picker -> null.
    linkResourceLocalPath.mockResolvedValueOnce(null);
    // Second click: user picks a local file -> normalized file:// URL returned.
    linkResourceLocalPath.mockResolvedValueOnce({
      ...fileStub,
      targetPath: "file:///C:/Users/bob/Docs/Specs.pdf",
    });

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
      />
    );

    const row = (await screen.findByText("Specs PDF")).closest("li")!;
    fireEvent.click(within(row).getByRole("button", { name: /Link local path…/i }));

    await waitFor(() => {
      expect(linkResourceLocalPath).toHaveBeenCalledWith("res-file-stub");
    });
    // Still unlinked after cancel.
    expect(within(row).getByText("Unlinked")).toBeInTheDocument();

    // Relink succeeds -> immediately clears Unlinked badge and enables Launch.
    fireEvent.click(within(row).getByRole("button", { name: /Link local path…/i }));

    await waitFor(() => {
      expect(within(row).queryByText("Unlinked")).not.toBeInTheDocument();
    });
    expect(within(row).queryByRole("button", { name: /Link local path…/i })).not.toBeInTheDocument();
    expect(within(row).getByRole("button", { name: /^Launch$/i })).toBeEnabled();
    expect(within(row).getByText("C:\\Users\\bob\\Docs\\Specs.pdf")).toBeInTheDocument();
  });
});

describe("ResourcesPanel dynamic module visibility", () => {
  const FOLDER_RESOURCE: Resource = {
    id: "res-folder-1",
    workspaceId: WORKSPACE.id,
    type: "folder",
    title: "Project Repo",
    targetPath: "C:\\Projects\\orion",
    preferredApp: "default",
    profileName: null,
    sortOrder: 0,
    createdAt: "2026-12-01T00:00:00Z",
  };

  it("hides ScriptsSection and folder IDE/Terminal buttons by default when Automation is OFF while keeping Tasks, Resources, and Focus Timer", async () => {
    getResources.mockResolvedValue([FOLDER_RESOURCE]);

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        enabledModules={{ tasks: true, automation: false }}
      />
    );

    const folderRow = (await screen.findByText("Project Repo")).closest("li")!;
    expect(within(folderRow).getByRole("button", { name: /^Open$/i })).toBeEnabled();
    expect(
      within(folderRow).queryByRole("button", { name: /Open in custom IDE/i })
    ).not.toBeInTheDocument();
    expect(
      within(folderRow).queryByRole("button", { name: /Open in Windows Terminal/i })
    ).not.toBeInTheDocument();

    // Tasks section and Focus Timer remain visible; Scripts section is hidden.
    expect(screen.getByRole("heading", { name: "Tasks" })).toBeInTheDocument();
    expect(screen.getByTitle("Start stopwatch")).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: /Automation Scripts/i })
    ).not.toBeInTheDocument();
    expect(getScripts).not.toHaveBeenCalled();
  });

  it("reveals ScriptsSection and folder IDE/Terminal buttons when Automation is ON", async () => {
    getResources.mockResolvedValue([FOLDER_RESOURCE]);

    render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        enabledModules={{ tasks: true, automation: true }}
      />
    );

    const folderRow = (await screen.findByText("Project Repo")).closest("li")!;
    expect(
      within(folderRow).getByRole("button", { name: /Open in custom IDE/i })
    ).toBeEnabled();
    expect(
      within(folderRow).getByRole("button", { name: /Open in Windows Terminal/i })
    ).toBeEnabled();
    expect(within(folderRow).getByRole("button", { name: /^Open$/i })).toBeEnabled();

    expect(
      screen.getByRole("heading", { name: /Automation Scripts/i })
    ).toBeInTheDocument();
    await waitFor(() => expect(getScripts).toHaveBeenCalled());
  });

  it("hides TasksSection when Tasks module is OFF and restores it when turned back ON", async () => {
    getResources.mockResolvedValue([FOLDER_RESOURCE]);

    const { rerender } = render(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        enabledModules={{ tasks: false, automation: false }}
      />
    );

    await screen.findByText("Project Repo");
    expect(
      screen.queryByRole("heading", { name: "Tasks" })
    ).not.toBeInTheDocument();
    expect(getTasks).not.toHaveBeenCalled();
    // Focus Timer stays always-on Core.
    expect(screen.getByTitle("Start stopwatch")).toBeInTheDocument();

    // Toggling Tasks back ON restores TasksSection.
    rerender(
      <ResourcesPanel
        workspace={WORKSPACE}
        onError={vi.fn()}
        timer={TIMER}
        onJumpToWorkspace={vi.fn()}
        enabledModules={{ tasks: true, automation: false }}
      />
    );
    expect(screen.getByRole("heading", { name: "Tasks" })).toBeInTheDocument();
    await waitFor(() => expect(getTasks).toHaveBeenCalled());
  });
});
