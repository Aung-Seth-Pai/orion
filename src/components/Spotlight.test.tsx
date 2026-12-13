import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchResult } from "../types";

const { invoke, emitTo, getSettings, searchAll, executeScript, launchResource } =
  vi.hoisted(() => ({
    invoke: vi.fn(),
    emitTo: vi.fn(),
    getSettings: vi.fn(),
    searchAll: vi.fn(),
    executeScript: vi.fn(),
    launchResource: vi.fn(),
  }));

vi.mock("@tauri-apps/api/core", () => ({
  invoke,
}));

vi.mock("@tauri-apps/api/event", () => ({
  emitTo,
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
      "Search workspaces, links, folders, scripts…"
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
      "Search workspaces, links, folders, scripts…"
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
      "Search workspaces, links, folders, scripts…"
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
      /Tip: Filter results using \/ws, \/link, \/folder, \/script, or \/ai/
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
      "Search workspaces, links, folders, scripts…"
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
      "Search workspaces, links, folders, scripts…"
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
        "Search workspaces, links, folders, scripts…"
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
});
