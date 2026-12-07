import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NewTimerLogInput, Workspace } from "../../types";

const {
  invokeMock,
  listenMock,
  getVersionMock,
  isPermissionGrantedMock,
  requestPermissionMock,
  confirmDialogMock,
  writeTextMock,
} = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
  getVersionMock: vi.fn(),
  isPermissionGrantedMock: vi.fn(),
  requestPermissionMock: vi.fn(),
  confirmDialogMock: vi.fn(),
  writeTextMock: vi.fn(),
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

vi.mock("@tauri-apps/plugin-notification", () => ({
  isPermissionGranted: isPermissionGrantedMock,
  requestPermission: requestPermissionMock,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  confirm: confirmDialogMock,
}));

vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  writeText: writeTextMock,
}));

import App from "../../App";

const WORKSPACES: Workspace[] = [
  {
    id: "ws-alpha",
    name: "Alpha",
    color: "#3b82f6",
    icon: null,
    sortOrder: 0,
    createdAt: "2026-12-01T00:00:00Z",
    timerResetAt: 0,
  },
  {
    id: "ws-beta",
    name: "Beta",
    color: "#22c55e",
    icon: null,
    sortOrder: 1,
    createdAt: "2026-12-01T00:00:00Z",
    timerResetAt: 0,
  },
];

interface FakeOscillator {
  type: OscillatorType;
  frequency: { value: number };
  connect: ReturnType<typeof vi.fn>;
  start: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
  onended: (() => void) | null;
}

interface AudioSpy {
  instances: number;
  oscillators: FakeOscillator[];
  closeMock: ReturnType<typeof vi.fn>;
}

function installAudioContextSpy(): { spy: AudioSpy; restore: () => void } {
  const spy: AudioSpy = {
    instances: 0,
    oscillators: [],
    closeMock: vi.fn().mockResolvedValue(undefined),
  };

  class FakeAudioContext {
    currentTime = 0;
    destination = {};
    close = spy.closeMock;

    constructor() {
      spy.instances += 1;
    }

    createGain() {
      return {
        gain: {
          setValueAtTime: vi.fn(),
          exponentialRampToValueAtTime: vi.fn(),
        },
        connect: vi.fn(),
      };
    }

    createOscillator() {
      const osc: FakeOscillator = {
        type: "sine",
        frequency: { value: 0 },
        connect: vi.fn(),
        start: vi.fn(),
        stop: vi.fn(),
        onended: null,
      };
      spy.oscillators.push(osc);
      return osc;
    }
  }

  const original = window.AudioContext;
  Object.defineProperty(window, "AudioContext", {
    configurable: true,
    writable: true,
    value: FakeAudioContext,
  });

  return {
    spy,
    restore: () => {
      Object.defineProperty(window, "AudioContext", {
        configurable: true,
        writable: true,
        value: original,
      });
    },
  };
}

interface BackendOptions {
  pomodoroMinutes?: number;
  initialTotals?: Record<string, number>;
  alertError?: string | null;
  nativeToastError?: string | null;
}

function setupBackendMock(options: BackendOptions = {}) {
  const totals: Record<string, number> = {
    "ws-alpha": 0,
    "ws-beta": 0,
    ...(options.initialTotals ?? {}),
  };
  const loggedSessions: NewTimerLogInput[] = [];
  const alertCalls: Array<{ title: string; body: string }> = [];
  const nativeToastCalls: Array<{ title: string; body: string }> = [];
  const settings: Record<string, string> = {};
  if (options.pomodoroMinutes !== undefined) {
    settings["pomodoro_minutes"] = String(options.pomodoroMinutes);
  }

  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "get_workspaces":
        return WORKSPACES;
      case "get_settings":
        return settings;
      case "get_all_workspace_times":
        return { ...totals };
      case "get_workspace_time": {
        const wsId = String(args?.workspaceId ?? "");
        return totals[wsId] ?? 0;
      }
      case "log_timer_session": {
        const input = args?.input as NewTimerLogInput;
        loggedSessions.push(input);
        totals[input.workspaceId] = (totals[input.workspaceId] ?? 0) + input.durationSeconds;
        return {
          id: `log-${loggedSessions.length}`,
          workspaceId: input.workspaceId,
          durationSeconds: input.durationSeconds,
          sessionType: input.sessionType,
          startedAt: "2026-12-07T10:00:00Z",
          endedAt: "2026-12-07T10:01:00Z",
        };
      }
      case "reset_workspace_time": {
        const wsId = String(args?.workspaceId ?? "");
        totals[wsId] = 0;
        return undefined;
      }
      case "get_resources":
      case "get_tasks":
      case "get_scripts":
        return [];
      case "delete_workspace":
        return undefined;
      case "show_timer_alert": {
        const payload = args as { title: string; body: string };
        alertCalls.push(payload);
        if (options.alertError) {
          throw options.alertError;
        }
        return undefined;
      }
      case "notify_timer_complete": {
        const payload = args as { title: string; body: string };
        nativeToastCalls.push(payload);
        if (options.nativeToastError) {
          throw options.nativeToastError;
        }
        return undefined;
      }
      default:
        throw new Error(`Unexpected Tauri invoke in timer test: ${cmd}`);
    }
  });

  return { totals, loggedSessions, alertCalls, nativeToastCalls };
}

async function flushAsync() {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
}

async function advanceSeconds(seconds: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(seconds * 1000);
  });
}

async function renderApp(options: BackendOptions = {}) {
  const backend = setupBackendMock(options);
  render(<App />);
  await flushAsync();
  // Ensure initial workspace hydration finished and Alpha is active.
  expect(screen.getByRole("heading", { level: 2, name: "Alpha" })).toBeInTheDocument();
  return backend;
}

function selectWorkspace(name: string) {
  const sidebar = screen.getByRole("complementary");
  fireEvent.click(within(sidebar).getByText(name));
}

describe("App global per-workspace timer engine (E6)", () => {
  let restoreAudio: (() => void) | null = null;
  let audioSpy: AudioSpy;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-07T10:00:00.000Z"));
    invokeMock.mockReset();
    listenMock.mockReset().mockResolvedValue(() => {});
    getVersionMock.mockReset().mockResolvedValue("0.5.0");
    isPermissionGrantedMock.mockReset().mockResolvedValue(true);
    requestPermissionMock.mockReset().mockResolvedValue("granted");
    confirmDialogMock.mockReset().mockResolvedValue(true);
    writeTextMock.mockReset().mockResolvedValue(undefined);

    const installed = installAudioContextSpy();
    audioSpy = installed.spy;
    restoreAudio = installed.restore;
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    restoreAudio?.();
    restoreAudio = null;
    vi.restoreAllMocks();
  });

  it("keeps per-workspace stopwatches ticking independently across workspace switches and logs durations on stop", async () => {
    const { loggedSessions } = await renderApp();

    // Start stopwatch on Alpha.
    fireEvent.click(screen.getByTitle("Start stopwatch"));
    await advanceSeconds(5);
    expect(screen.getByText("00:05")).toBeInTheDocument();

    // Switch to Beta: Beta starts idle while Alpha keeps ticking in the background.
    selectWorkspace("Beta");
    await flushAsync();
    expect(screen.getByRole("heading", { level: 2, name: "Beta" })).toBeInTheDocument();
    expect(screen.getByText("00:00")).toBeInTheDocument();

    // Start Beta's own stopwatch and advance 7 seconds.
    fireEvent.click(screen.getByTitle("Start stopwatch"));
    await advanceSeconds(7);
    expect(screen.getByText("00:07")).toBeInTheDocument();

    // Switch back to Alpha: Alpha has kept ticking to 00:12.
    selectWorkspace("Alpha");
    await flushAsync();
    expect(screen.getByRole("heading", { level: 2, name: "Alpha" })).toBeInTheDocument();
    expect(screen.getByText("00:12")).toBeInTheDocument();

    // Stop Alpha: logs 12 seconds and updates accumulated workspace time.
    fireEvent.click(screen.getByTitle("Stop and log session"));
    await flushAsync();
    expect(loggedSessions).toEqual([
      { workspaceId: "ws-alpha", durationSeconds: 12, sessionType: "stopwatch" },
    ]);
    expect(screen.getByText("00:00")).toBeInTheDocument();
    expect(screen.getByText("00:00:12")).toBeInTheDocument();

    // Switch back to Beta and advance 3 more seconds: Beta kept running independently to 00:10.
    selectWorkspace("Beta");
    await flushAsync();
    await advanceSeconds(3);
    expect(screen.getByText("00:10")).toBeInTheDocument();

    fireEvent.click(screen.getByTitle("Stop and log session"));
    await flushAsync();
    expect(loggedSessions).toEqual([
      { workspaceId: "ws-alpha", durationSeconds: 12, sessionType: "stopwatch" },
      { workspaceId: "ws-beta", durationSeconds: 10, sessionType: "stopwatch" },
    ]);
    expect(screen.getByText("00:00:10")).toBeInTheDocument();
  });

  it("does not log a timer session when stopped in under one second", async () => {
    const { loggedSessions } = await renderApp();

    fireEvent.click(screen.getByTitle("Start stopwatch"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(500);
    });
    fireEvent.click(screen.getByTitle("Stop and log session"));
    await flushAsync();

    expect(loggedSessions).toEqual([]);
    expect(screen.getByText("00:00")).toBeInTheDocument();
    expect(screen.getByText("00:00:00")).toBeInTheDocument();
  });

  it("completes a Pomodoro in the background across workspace switches, logs time, plays beep, requests alert window, and shows auto-dismissing toast", async () => {
    const { loggedSessions, alertCalls, nativeToastCalls } = await renderApp({
      pomodoroMinutes: 1,
    });

    // Settings hydrated pomodoro_minutes = 1 -> button shows 1m.
    fireEvent.click(screen.getByRole("button", { name: "1m" }));
    await advanceSeconds(20);
    expect(screen.getByText("00:40")).toBeInTheDocument();

    // Switch to Beta so Alpha's TimerWidget unmounts while its Pomodoro runs.
    selectWorkspace("Beta");
    await flushAsync();
    expect(screen.getByRole("heading", { level: 2, name: "Beta" })).toBeInTheDocument();

    // Advance 15 seconds while viewing Beta, then switch back to confirm Alpha kept counting down.
    await advanceSeconds(15);
    selectWorkspace("Alpha");
    await flushAsync();
    expect(screen.getByText("00:25")).toBeInTheDocument();

    // Switch back to Beta and advance the remaining 25 seconds so completion happens in the background.
    selectWorkspace("Beta");
    await flushAsync();
    await advanceSeconds(25);

    // Completion logged the full 60-second Pomodoro session for Alpha.
    expect(loggedSessions).toEqual([
      { workspaceId: "ws-alpha", durationSeconds: 60, sessionType: "pomodoro" },
    ]);

    // Web Audio two-tone beep fired (880 Hz + 1174.7 Hz).
    expect(audioSpy.instances).toBe(1);
    expect(audioSpy.oscillators).toHaveLength(2);
    expect(audioSpy.oscillators[0].frequency.value).toBe(880);
    expect(audioSpy.oscillators[0].start).toHaveBeenCalledTimes(1);
    expect(audioSpy.oscillators[1].frequency.value).toBe(1174.7);
    expect(audioSpy.oscillators[1].start).toHaveBeenCalledTimes(1);

    // Alert window and native toast were both requested.
    expect(alertCalls).toEqual([
      { title: "Pomodoro Complete", body: "Session logged — take a break" },
    ]);
    expect(nativeToastCalls).toEqual([
      { title: "Pomodoro Complete", body: "Session logged — take a break" },
    ]);

    // In-app completion toast is visible.
    expect(
      screen.getByText("Pomodoro Complete! Session logged. Time for a short break.")
    ).toBeInTheDocument();

    // Switching back to Alpha shows the done state and updated total time.
    selectWorkspace("Alpha");
    await flushAsync();
    expect(screen.getByText("01:00 ✓")).toBeInTheDocument();
    expect(screen.getByText("00:01:00")).toBeInTheDocument();

    // Resetting clears the done indicator back to the ready Pomodoro countdown.
    fireEvent.click(screen.getByTitle("Pomodoro complete — click to reset"));
    expect(screen.getByText("01:00")).toBeInTheDocument();

    // Toast auto-dismisses after 6 seconds.
    await advanceSeconds(6);
    expect(
      screen.queryByText("Pomodoro Complete! Session logged. Time for a short break.")
    ).not.toBeInTheDocument();
  });

  it("logs partial elapsed seconds when stopping a Pomodoro early without triggering completion feedback", async () => {
    const { loggedSessions, alertCalls, nativeToastCalls } = await renderApp({
      pomodoroMinutes: 2,
    });

    fireEvent.click(screen.getByRole("button", { name: "2m" }));
    await advanceSeconds(15);
    expect(screen.getByText("01:45")).toBeInTheDocument();

    fireEvent.click(screen.getByTitle("Stop and log session"));
    await flushAsync();

    expect(loggedSessions).toEqual([
      { workspaceId: "ws-alpha", durationSeconds: 15, sessionType: "pomodoro" },
    ]);
    expect(audioSpy.instances).toBe(0);
    expect(alertCalls).toEqual([]);
    expect(nativeToastCalls).toEqual([]);
    expect(
      screen.queryByText("Pomodoro Complete! Session logged. Time for a short break.")
    ).not.toBeInTheDocument();
  });

  it("surfaces alert window failure in the error banner while treating native toast failure as non-fatal", async () => {
    const warnSpy = vi.spyOn(console, "warn").mockImplementation(() => {});

    // First verify native toast failure alone does not show an error banner.
    await renderApp({
      pomodoroMinutes: 1,
      nativeToastError: "focus assist active",
    });

    fireEvent.click(screen.getByRole("button", { name: "1m" }));
    await advanceSeconds(60);

    expect(warnSpy).toHaveBeenCalledWith(
      expect.stringContaining("native toast failed")
    );
    expect(screen.queryByText(/Timer alert failed:/)).not.toBeInTheDocument();

    cleanup();

    // Now verify alert window failure surfaces an error banner.
    await renderApp({
      pomodoroMinutes: 1,
      alertError: "alert window unavailable",
    });

    fireEvent.click(screen.getByRole("button", { name: "1m" }));
    await advanceSeconds(60);

    expect(
      screen.getByText("Timer alert failed: alert window unavailable")
    ).toBeInTheDocument();
  });

  it("cancels a workspace's running Pomodoro when that workspace is deleted so it never logs as an orphan", async () => {
    const { loggedSessions, alertCalls } = await renderApp({
      pomodoroMinutes: 1,
    });

    fireEvent.click(screen.getByRole("button", { name: "1m" }));
    await advanceSeconds(10);
    expect(screen.getByText("00:50")).toBeInTheDocument();

    // Delete Alpha from the sidebar while its Pomodoro is running.
    const deleteButtons = screen.getAllByTitle("Delete workspace");
    fireEvent.click(deleteButtons[0]);
    await flushAsync();
    expect(screen.getByRole("heading", { level: 2, name: "Beta" })).toBeInTheDocument();

    // Advance past what would have been Alpha's completion time.
    await advanceSeconds(60);

    expect(loggedSessions).toEqual([]);
    expect(alertCalls).toEqual([]);
    expect(audioSpy.instances).toBe(0);
    expect(
      screen.queryByText("Pomodoro Complete! Session logged. Time for a short break.")
    ).not.toBeInTheDocument();
  });
});
