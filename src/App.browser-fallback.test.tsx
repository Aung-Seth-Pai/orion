import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BrowserFallbackPayload, Workspace } from "./types";

type EventHandler<T = unknown> = (event: { payload: T }) => void;

const { invokeMock, listenMock, getVersionMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
  getVersionMock: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: invokeMock,
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "main" }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: listenMock,
}));

vi.mock("@tauri-apps/api/app", () => ({
  getVersion: getVersionMock,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: vi.fn(),
}));

import App from "./App";

const WORKSPACE: Workspace = {
  id: "ws-1",
  name: "Hub",
  color: "#6366f1",
  icon: null,
  sortOrder: 0,
  createdAt: "2026-12-01T00:00:00Z",
  timerResetAt: 0,
};

const listeners = new Map<string, EventHandler>();
let settingsStore: Record<string, string> = {};

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  settingsStore = { default_browser: "chrome" };
  getVersionMock.mockResolvedValue("0.7.0");
  listenMock.mockImplementation(
    async (eventName: string, handler: EventHandler) => {
      listeners.set(eventName, handler);
      return () => {
        listeners.delete(eventName);
      };
    }
  );
  invokeMock.mockImplementation(
    async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "get_workspaces":
          return [WORKSPACE];
        case "get_settings":
          return { ...settingsStore };
        case "update_setting": {
          const key = args?.key;
          const value = args?.value;
          if (typeof key === "string" && typeof value === "string") {
            settingsStore[key] = value;
          }
          return undefined;
        }
        case "get_all_workspace_times":
          return { "ws-1": 0 };
        case "get_workspace_time":
          return 0;
        case "get_resources":
        case "get_tasks":
        case "get_scripts":
          return [];
        default:
          return undefined;
      }
    }
  );
});

describe("App global default browser wiring and fallback notice", () => {
  it("displays a fallback toast pointing to Settings -> General when orion-browser-fallback arrives", async () => {
    render(<App />);

    await screen.findByRole("button", { name: /Add resource/i });

    const handler = listeners.get("orion-browser-fallback");
    expect(handler).toBeDefined();

    await act(async () => {
      handler?.({
        payload: {
          browser: "firefox",
          browserLabel: "Firefox",
        } satisfies BrowserFallbackPayload,
      });
    });

    const toast = await screen.findByText(/Firefox/i);
    expect(toast.textContent).toMatch(/Settings → General/i);
  });

  it("passes the hydrated global default browser into ResourcesPanel and updates it after changing Settings -> General", async () => {
    render(<App />);

    const addBtn = await screen.findByRole("button", { name: /Add resource/i });
    fireEvent.click(addBtn);

    await waitFor(() => {
      const select = screen.getByRole("combobox") as HTMLSelectElement;
      expect(select.options[0].text).toBe("Default (Chrome)");
      expect(Array.from(select.options).map((o) => o.value)).not.toContain(
        "system"
      );
    });

    // Open Settings -> General and change Default Browser from Chrome to Firefox.
    fireEvent.click(screen.getByRole("button", { name: /Settings/i }));
    const globalSelect = (await screen.findByLabelText(
      "Default Browser"
    )) as HTMLSelectElement;
    await waitFor(() => expect(globalSelect).toBeEnabled());
    expect(globalSelect.value).toBe("chrome");
    expect(Array.from(globalSelect.options).map((o) => o.text)).toContain(
      "System default"
    );

    fireEvent.change(globalSelect, { target: { value: "firefox" } });
    await waitFor(() => expect(settingsStore.default_browser).toBe("firefox"));

    // Return to the workspace and verify the resource dropdown reflects the new Default Browser.
    fireEvent.click(screen.getByText("Hub"));
    const addBtnAfter = await screen.findByRole("button", {
      name: /Add resource/i,
    });
    fireEvent.click(addBtnAfter);

    await waitFor(() => {
      const select = screen.getByRole("combobox") as HTMLSelectElement;
      expect(select.options[0].text).toBe("Default (Firefox)");
    });
  });
});
