import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchResult } from "../types";
import type { ModuleState } from "../utils/modules";

type EventCallback<T = unknown> = (event: { payload: T }) => void;

const {
  invoke,
  emitTo,
  listen,
  listeners,
  getSettings,
  searchAll,
  executeScript,
  launchResource,
} = vi.hoisted(() => {
  const listeners = new Map<string, Set<EventCallback>>();
  const listen = vi.fn(async (eventName: string, cb: EventCallback) => {
    let set = listeners.get(eventName);
    if (!set) {
      set = new Set();
      listeners.set(eventName, set);
    }
    set.add(cb);
    return () => {
      set?.delete(cb);
    };
  });
  return {
    invoke: vi.fn(),
    emitTo: vi.fn(),
    listen,
    listeners,
    getSettings: vi.fn(),
    searchAll: vi.fn(),
    executeScript: vi.fn(),
    launchResource: vi.fn(),
  };
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

vi.mock("@tauri-apps/api/event", () => ({
  emitTo,
  listen,
}));

vi.mock("../api/settings", () => ({
  getSettings,
}));

vi.mock("../api/search", () => ({
  searchAll,
}));

vi.mock("../api/scripts", () => ({
  executeScript,
}));

vi.mock("../api/resources", () => ({
  launchResource,
}));

import Spotlight from "./Spotlight";

function dispatchTauriEvent<T>(eventName: string, payload: T) {
  const callbacks = listeners.get(eventName);
  if (!callbacks) return;
  for (const cb of callbacks) {
    cb({ payload });
  }
}

const SAMPLE_RESULTS: SearchResult[] = [
  {
    itemType: "workspace",
    id: "w1",
    title: "Deploy Hub",
    subtitle: "Workspace",
    action: "open_workspace",
  },
  {
    itemType: "link",
    id: "r1",
    title: "Deploy Docs",
    subtitle: "https://example.com/deploy",
    action: "launch_resource",
  },
];

describe("Spotlight", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listeners.clear();
    Element.prototype.scrollIntoView = vi.fn();
    invoke.mockResolvedValue(undefined);
    emitTo.mockResolvedValue(undefined);
    getSettings.mockResolvedValue({ spotlight_shortcut: "CmdOrCtrl+Shift+O" });
    searchAll.mockResolvedValue([]);
    executeScript.mockResolvedValue(undefined);
    launchResource.mockResolvedValue(undefined);
  });

  it("opens the main window and hides Spotlight when pressing Enter on an empty search", async () => {
    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("show_main");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });

    const invokedCommands = invoke.mock.calls.map(([cmd]) => cmd);
    expect(invokedCommands).toEqual(["show_main", "hide_spotlight"]);
  });

  it("opens the main window and hides Spotlight when pressing Enter on a whitespace-only search", async () => {
    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    fireEvent.change(input, { target: { value: "   \t  " } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("show_main");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });

    expect(input).toHaveValue("");
  });

  it("does not open the main window when pressing Enter on a bare scope prefix", async () => {
    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    for (const prefix of ["/ws ", "/link ", "/folder ", "/script ", "/ai "]) {
      fireEvent.change(input, { target: { value: prefix } });
      fireEvent.keyDown(input, { key: "Enter" });
    }

    // Flush any microtasks that an accidental async invoke would schedule.
    await Promise.resolve();

    expect(invoke).not.toHaveBeenCalledWith("show_main");
    expect(invoke).not.toHaveBeenCalledWith("hide_spotlight");
  });

  it("shows a short hint beneath the filter tip explaining empty-Enter quick-open", async () => {
    render(<Spotlight />);
    await waitFor(() => {
      expect(getSettings).toHaveBeenCalled();
    });

    const filterTip = screen.getByText(
      /Tip: Filter results using \/ws, \/link, \/folder, or \/ai/
    );
    const emptyEnterHint = screen.getByText(/Enter on an empty search.*open Orion/i);

    expect(filterTip).toBeInTheDocument();
    expect(emptyEnterHint).toBeInTheDocument();
    // Hint appears directly beneath (after) the existing filter tip.
    expect(
      Boolean(
        filterTip.compareDocumentPosition(emptyEnterHint) &
          Node.DOCUMENT_POSITION_FOLLOWING
      )
    ).toBe(true);
    // No extra button is added when there are no search results.
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  it("still hides Spotlight if show_main fails on empty Enter", async () => {
    invoke.mockImplementation((cmd: string) =>
      cmd === "show_main" ? Promise.reject(new Error("window unavailable")) : Promise.resolve()
    );

    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("show_main");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });
  });

  it("preserves search results, arrow navigation, Enter execution, and Escape dismissal", async () => {
    searchAll.mockResolvedValue(SAMPLE_RESULTS);

    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    fireEvent.change(input, { target: { value: "deploy" } });

    await waitFor(() => {
      expect(screen.getByText("Deploy Hub")).toBeInTheDocument();
      expect(screen.getByText("Deploy Docs")).toBeInTheDocument();
    });

    // Move selection down to the link result and press Enter.
    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(launchResource).toHaveBeenCalledWith("r1");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });
    expect(invoke).not.toHaveBeenCalledWith("show_main");

    // Search again, move down then back up to the workspace result, and open it.
    vi.clearAllMocks();
    invoke.mockResolvedValue(undefined);
    emitTo.mockResolvedValue(undefined);
    searchAll.mockResolvedValue(SAMPLE_RESULTS);

    fireEvent.change(input, { target: { value: "deploy" } });
    await waitFor(() => {
      expect(screen.getByText("Deploy Hub")).toBeInTheDocument();
    });

    fireEvent.keyDown(input, { key: "ArrowDown" });
    fireEvent.keyDown(input, { key: "ArrowUp" });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() => {
      expect(emitTo).toHaveBeenCalledWith("main", "orion-select-workspace", "w1");
      expect(invoke).toHaveBeenCalledWith("show_main");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });

    // Escape dismisses without opening the main window.
    vi.clearAllMocks();
    invoke.mockResolvedValue(undefined);
    fireEvent.change(input, { target: { value: "something" } });
    fireEvent.keyDown(input, { key: "Escape" });

    expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    expect(invoke).not.toHaveBeenCalledWith("show_main");
    expect(input).toHaveValue("");
  });

  it("opens the owning workspace without launching when selecting an unlinked resource alongside its workspace", async () => {
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      const mixedResults: SearchResult[] = [
        {
          itemType: "workspace",
          id: "w1",
          title: "Learn Guitar",
          subtitle: "Workspace",
          action: "open_workspace",
        },
        {
          itemType: "folder",
          id: "w1",
          title: "Guitar Tabs",
          subtitle: "tabs",
          action: "open_workspace",
        },
        {
          itemType: "link",
          id: "w1",
          title: "Scales Sheet",
          subtitle: "file:scales.pdf",
          action: "open_workspace",
        },
      ];
      searchAll.mockResolvedValue(mixedResults);

      render(<Spotlight />);
      const input = screen.getByPlaceholderText(
        "Search workspaces, links, folders…"
      );

      fireEvent.change(input, { target: { value: "guitar" } });

      await waitFor(() => {
        expect(screen.getByText("Learn Guitar")).toBeInTheDocument();
        expect(screen.getByText("Guitar Tabs")).toBeInTheDocument();
        expect(screen.getByText("Scales Sheet")).toBeInTheDocument();
      });

      // Multiple open_workspace results targeting the same workspace must not trigger duplicate React key warnings.
      const duplicateKeyErrors = errorSpy.mock.calls.filter((args) =>
        args.some((arg) => typeof arg === "string" && arg.includes("same key"))
      );
      expect(duplicateKeyErrors).toHaveLength(0);

      // Select the unlinked folder and press Enter -> opens workspace, never launches resource.
      fireEvent.keyDown(input, { key: "ArrowDown" });
      fireEvent.keyDown(input, { key: "Enter" });

      await waitFor(() => {
        expect(emitTo).toHaveBeenCalledWith("main", "orion-select-workspace", "w1");
        expect(invoke).toHaveBeenCalledWith("show_main");
        expect(invoke).toHaveBeenCalledWith("hide_spotlight");
      });
      expect(launchResource).not.toHaveBeenCalled();
    } finally {
      errorSpy.mockRestore();
    }
  });

  it("omits scripts from placeholder and /script from filter tip when Automation is OFF, and shows both when ON", async () => {
    getSettings.mockResolvedValueOnce({
      spotlight_shortcut: "CmdOrCtrl+Shift+O",
      "module.automation.enabled": "false",
    });

    const { unmount } = render(<Spotlight />);
    await waitFor(() => {
      expect(getSettings).toHaveBeenCalled();
    });

    expect(
      screen.getByPlaceholderText("Search workspaces, links, folders…")
    ).toBeInTheDocument();
    expect(
      screen.getByText("Tip: Filter results using /ws, /link, /folder, or /ai")
    ).toBeInTheDocument();
    expect(screen.queryByText(/\/script/)).not.toBeInTheDocument();

    unmount();

    getSettings.mockResolvedValueOnce({
      spotlight_shortcut: "CmdOrCtrl+Shift+O",
      "module.automation.enabled": "true",
    });

    render(<Spotlight />);
    expect(
      await screen.findByPlaceholderText(
        "Search workspaces, links, folders, scripts…"
      )
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tip: Filter results using /ws, /link, /folder, /script, or /ai"
      )
    ).toBeInTheDocument();
  });

  it("opens the main window without executing a script when clicking the /script disabled notice", async () => {
    searchAll.mockResolvedValueOnce([
      {
        itemType: "notice",
        id: "automation-module-disabled",
        title:
          "Automation & Developer Tools is off. Enable it in Settings → Modules to search scripts.",
        subtitle: "Settings → Modules",
        action: "none",
      },
    ]);

    render(<Spotlight />);
    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );

    fireEvent.change(input, { target: { value: "/script deploy" } });

    const noticeButton = await screen.findByRole("button", {
      name: /Automation & Developer Tools is off/i,
    });
    expect(noticeButton).toHaveTextContent("Settings → Modules");

    fireEvent.click(noticeButton);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("show_main");
      expect(invoke).toHaveBeenCalledWith("hide_spotlight");
    });
    expect(executeScript).not.toHaveBeenCalled();
  });

  it("updates placeholder, filter tip, and active search live when orion-modules-changed arrives", async () => {
    getSettings.mockResolvedValue({
      spotlight_shortcut: "CmdOrCtrl+Shift+O",
      "module.tasks.enabled": "true",
      "module.automation.enabled": "false",
    });
    searchAll.mockResolvedValueOnce([
      {
        itemType: "notice",
        id: "automation-module-disabled",
        title:
          "Automation & Developer Tools is off. Enable it in Settings → Modules to search scripts.",
        subtitle: "Settings → Modules",
        action: "none",
      },
    ]);

    render(<Spotlight />);
    await waitFor(() => {
      expect(listen).toHaveBeenCalledWith(
        "orion-modules-changed",
        expect.any(Function)
      );
    });

    const input = screen.getByPlaceholderText(
      "Search workspaces, links, folders…"
    );
    fireEvent.change(input, { target: { value: "/script deploy" } });
    await screen.findByText(/Automation & Developer Tools is off/i);

    // Main window toggles Automation ON and broadcasts orion-modules-changed.
    searchAll.mockResolvedValueOnce([
      {
        itemType: "script",
        id: "s1",
        title: "Deploy Release",
        subtitle: "Deploy Hub",
        action: "execute_script",
      },
    ]);
    act(() => {
      dispatchTauriEvent<ModuleState>("orion-modules-changed", {
        tasks: true,
        automation: true,
      });
    });

    expect(
      screen.getByPlaceholderText("Search workspaces, links, folders, scripts…")
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tip: Filter results using /ws, /link, /folder, /script, or /ai"
      )
    ).toBeInTheDocument();
    expect(await screen.findByText("Deploy Release")).toBeInTheDocument();

    // Toggling Automation back OFF updates Spotlight live again.
    act(() => {
      dispatchTauriEvent<ModuleState>("orion-modules-changed", {
        tasks: true,
        automation: false,
      });
    });

    expect(
      screen.getByPlaceholderText("Search workspaces, links, folders…")
    ).toBeInTheDocument();
    expect(
      screen.getByText("Tip: Filter results using /ws, /link, /folder, or /ai")
    ).toBeInTheDocument();
  });

  it("refreshes module state on window focus as a fallback when summoned after a toggle", async () => {
    getSettings.mockResolvedValueOnce({
      spotlight_shortcut: "CmdOrCtrl+Shift+O",
      "module.automation.enabled": "false",
    });

    render(<Spotlight />);
    await waitFor(() => {
      expect(getSettings).toHaveBeenCalledTimes(1);
    });
    expect(
      screen.getByPlaceholderText("Search workspaces, links, folders…")
    ).toBeInTheDocument();

    getSettings.mockResolvedValueOnce({
      spotlight_shortcut: "CmdOrCtrl+Shift+O",
      "module.automation.enabled": "true",
    });

    fireEvent(window, new Event("focus"));

    expect(
      await screen.findByPlaceholderText(
        "Search workspaces, links, folders, scripts…"
      )
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tip: Filter results using /ws, /link, /folder, /script, or /ai"
      )
    ).toBeInTheDocument();
  });
});
