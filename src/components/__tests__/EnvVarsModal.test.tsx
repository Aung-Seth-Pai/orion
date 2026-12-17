import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EnvVar, Workspace } from "../../types";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import EnvVarsModal from "../EnvVarsModal";

const WORKSPACE: Workspace = {
  id: "ws-1",
  name: "Orion",
  color: null,
  icon: null,
  sortOrder: 0,
  createdAt: "2026-01-01T00:00:00Z",
  timerResetAt: 0,
};

const STORED_VARS: EnvVar[] = [
  {
    id: "env-1",
    workspaceId: "ws-1",
    envKey: "API_KEY",
    envValue: "sk-live-secret-123",
  },
  {
    id: "env-2",
    workspaceId: "ws-1",
    envKey: "DATABASE_URL",
    envValue: "postgres://user:pass@localhost/orion",
  },
  {
    id: "env-3",
    workspaceId: "ws-1",
    envKey: "EMPTY_FLAG",
    envValue: "",
  },
];

function renderModal(initialVars: EnvVar[] = STORED_VARS) {
  const onClose = vi.fn();
  const onError = vi.fn();

  invoke.mockImplementation((cmd: string) => {
    if (cmd === "get_env_vars") return Promise.resolve(initialVars);
    return Promise.reject(new Error(`Unexpected command: ${cmd}`));
  });

  const view = render(
    <EnvVarsModal workspace={WORKSPACE} onClose={onClose} onError={onError} />
  );

  return { ...view, onClose, onError };
}

describe("EnvVarsModal (E10)", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("masks stored non-empty values by default while keeping empty values clearly indicated", async () => {
    renderModal();

    const apiKeyItem = (await screen.findByText("API_KEY")).closest("li")!;
    const dbItem = screen.getByText("DATABASE_URL").closest("li")!;
    const emptyItem = screen.getByText("EMPTY_FLAG").closest("li")!;

    expect(within(apiKeyItem).getByText("= ••••••••")).toBeInTheDocument();
    expect(within(dbItem).getByText("= ••••••••")).toBeInTheDocument();
    expect(within(emptyItem).getByText("= «empty»")).toBeInTheDocument();

    expect(screen.queryByText(/sk-live-secret-123/)).not.toBeInTheDocument();
    expect(screen.queryByText(/postgres:\/\/user:pass@localhost\/orion/)).not.toBeInTheDocument();
  });

  it("reveals and hides each stored variable independently with an accessible eye toggle", async () => {
    renderModal();

    await screen.findByText("API_KEY");

    const showApiKey = screen.getByRole("button", { name: "Show value for API_KEY" });
    const showDb = screen.getByRole("button", { name: "Show value for DATABASE_URL" });
    expect(showApiKey).toHaveAttribute("aria-pressed", "false");
    expect(showDb).toHaveAttribute("aria-pressed", "false");
    expect(
      screen.queryByRole("button", { name: /value for EMPTY_FLAG/i })
    ).not.toBeInTheDocument();

    fireEvent.click(showApiKey);

    expect(screen.getByText("= sk-live-secret-123")).toBeInTheDocument();
    expect(screen.queryByText(/postgres:\/\/user:pass@localhost\/orion/)).not.toBeInTheDocument();

    const hideApiKey = screen.getByRole("button", { name: "Hide value for API_KEY" });
    expect(hideApiKey).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Show value for DATABASE_URL" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );

    fireEvent.click(hideApiKey);

    expect(screen.queryByText(/sk-live-secret-123/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Show value for API_KEY" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );
  });

  it("adds a new variable in alphabetical order and masks its stored value", async () => {
    const { onError } = renderModal();
    await screen.findByText("API_KEY");

    invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "set_env_var") {
        return Promise.resolve({
          id: "env-4",
          workspaceId: args?.workspaceId,
          envKey: args?.envKey,
          envValue: args?.envValue,
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    const nameInput = screen.getByPlaceholderText("NAME");
    const valueInput = screen.getByPlaceholderText("value");

    fireEvent.change(nameInput, { target: { value: "  beta_token  " } });
    fireEvent.change(valueInput, { target: { value: "tok-987654" } });
    expect(valueInput).toHaveValue("tok-987654");

    fireEvent.click(screen.getByRole("button", { name: "Set" }));

    await screen.findByText("beta_token");

    expect(invoke).toHaveBeenCalledWith("set_env_var", {
      workspaceId: "ws-1",
      envKey: "beta_token",
      envValue: "tok-987654",
    });
    expect(onError).toHaveBeenCalledWith(null);
    expect(nameInput).toHaveValue("");
    expect(valueInput).toHaveValue("");

    const keys = screen
      .getAllByRole("listitem")
      .map((item) => item.querySelector("span")?.textContent);
    expect(keys).toEqual(["API_KEY", "beta_token", "DATABASE_URL", "EMPTY_FLAG"]);

    expect(screen.queryByText(/tok-987654/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show value for beta_token" }));
    expect(screen.getByText("= tok-987654")).toBeInTheDocument();
  });

  it("updates an existing variable on Enter and re-masks its updated value", async () => {
    renderModal();
    await screen.findByText("API_KEY");

    fireEvent.click(screen.getByRole("button", { name: "Show value for API_KEY" }));
    expect(screen.getByText("= sk-live-secret-123")).toBeInTheDocument();

    invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "set_env_var") {
        return Promise.resolve({
          id: "env-1",
          workspaceId: args?.workspaceId,
          envKey: args?.envKey,
          envValue: args?.envValue,
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.change(screen.getByPlaceholderText("NAME"), {
      target: { value: "API_KEY" },
    });
    const valueInput = screen.getByPlaceholderText("value");
    fireEvent.change(valueInput, { target: { value: "sk-rotated-999" } });
    fireEvent.keyDown(valueInput, { key: "Enter" });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_env_var", {
        workspaceId: "ws-1",
        envKey: "API_KEY",
        envValue: "sk-rotated-999",
      });
    });

    expect(screen.getAllByText("API_KEY")).toHaveLength(1);
    expect(screen.queryByText(/sk-rotated-999/)).not.toBeInTheDocument();
    expect(screen.queryByText(/sk-live-secret-123/)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Show value for API_KEY" }));
    expect(screen.getByText("= sk-rotated-999")).toBeInTheDocument();
  });

  it("deletes a variable and rolls back optimistically if backend deletion fails", async () => {
    const { onError } = renderModal();
    await screen.findByText("API_KEY");

    let rejectDelete!: (reason?: unknown) => void;
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "delete_env_var") {
        return new Promise((_resolve, reject) => {
          rejectDelete = reject;
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.click(screen.getByTitle("Delete API_KEY"));

    expect(screen.queryByText("API_KEY")).not.toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("delete_env_var", { id: "env-1" });

    rejectDelete("database locked");

    expect(await screen.findByText("API_KEY")).toBeInTheDocument();
    expect(onError).toHaveBeenCalledWith("database locked");
  });

  it("closes on Escape and shows empty state when no variables exist", async () => {
    const { onClose } = renderModal([]);

    expect(await screen.findByText("No variables defined yet.")).toBeInTheDocument();

    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("displays an Empty badge on variables with empty values and removes it when a value is saved", async () => {
    renderModal();

    const apiKeyItem = (await screen.findByText("API_KEY")).closest("li")!;
    const emptyItem = screen.getByText("EMPTY_FLAG").closest("li")!;

    expect(within(emptyItem).getByText("Empty")).toBeInTheDocument();
    expect(within(apiKeyItem).queryByText("Empty")).not.toBeInTheDocument();

    invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "set_env_var") {
        return Promise.resolve({
          id: "env-3",
          workspaceId: args?.workspaceId,
          envKey: args?.envKey,
          envValue: args?.envValue,
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.change(screen.getByPlaceholderText("NAME"), {
      target: { value: "EMPTY_FLAG" },
    });
    fireEvent.change(screen.getByPlaceholderText("value"), {
      target: { value: "filled-now" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Set" }));

    await waitFor(() => {
      expect(within(emptyItem).queryByText("Empty")).not.toBeInTheDocument();
    });
  });

  it("populates NAME and focuses the value input when clicking an existing row, allowing immediate update on Enter", async () => {
    renderModal();

    const emptyItem = (await screen.findByText("EMPTY_FLAG")).closest("li")!;
    const nameInput = screen.getByPlaceholderText("NAME");
    const valueInput = screen.getByPlaceholderText("value");

    fireEvent.click(screen.getByText("EMPTY_FLAG"));

    expect(nameInput).toHaveValue("EMPTY_FLAG");
    expect(valueInput).toHaveValue("");
    expect(valueInput).toHaveFocus();

    invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "set_env_var") {
        return Promise.resolve({
          id: "env-3",
          workspaceId: args?.workspaceId,
          envKey: args?.envKey,
          envValue: args?.envValue,
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.change(valueInput, { target: { value: "filled-via-click" } });
    fireEvent.keyDown(valueInput, { key: "Enter" });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_env_var", {
        workspaceId: "ws-1",
        envKey: "EMPTY_FLAG",
        envValue: "filled-via-click",
      });
    });

    expect(within(emptyItem).queryByText("Empty")).not.toBeInTheDocument();
    expect(nameInput).toHaveValue("");
    expect(valueInput).toHaveValue("");

    // Clicking an existing secret row populates NAME and focuses value without leaking the secret into the input.
    fireEvent.click(screen.getByText("API_KEY"));
    expect(nameInput).toHaveValue("API_KEY");
    expect(valueInput).toHaveValue("");
    expect(valueInput).toHaveFocus();
  });

  it("does not trigger row-selection edit when clicking a row eye toggle or delete button", async () => {
    renderModal();
    await screen.findByText("API_KEY");

    const nameInput = screen.getByPlaceholderText("NAME");
    const valueInput = screen.getByPlaceholderText("value");

    fireEvent.click(screen.getByRole("button", { name: "Show value for API_KEY" }));
    expect(screen.getByText("= sk-live-secret-123")).toBeInTheDocument();
    expect(nameInput).toHaveValue("");
    expect(valueInput).not.toHaveFocus();

    invoke.mockImplementation((cmd: string) => {
      if (cmd === "delete_env_var") return Promise.resolve();
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.click(screen.getByRole("button", { name: "Delete DATABASE_URL" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("delete_env_var", { id: "env-2" });
    });
    expect(nameInput).toHaveValue("");
    expect(valueInput).not.toHaveFocus();
  });

  it("masks the value input by default, toggles visibility via its accessible eye button, and resets to masked after saving", async () => {
    renderModal();
    await screen.findByText("API_KEY");

    const nameInput = screen.getByPlaceholderText("NAME");
    const valueInput = screen.getByPlaceholderText("value");

    expect(valueInput).toHaveAttribute("type", "password");

    const showInputBtn = screen.getByRole("button", { name: "Show input value" });
    expect(showInputBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(showInputBtn);

    expect(valueInput).toHaveAttribute("type", "text");
    const hideInputBtn = screen.getByRole("button", { name: "Hide input value" });
    expect(hideInputBtn).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(hideInputBtn);
    expect(valueInput).toHaveAttribute("type", "password");
    expect(screen.getByRole("button", { name: "Show input value" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );

    // Reveal again, save a variable, and confirm the input re-masks after saving.
    fireEvent.click(screen.getByRole("button", { name: "Show input value" }));
    expect(valueInput).toHaveAttribute("type", "text");

    invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "set_env_var") {
        return Promise.resolve({
          id: "env-5",
          workspaceId: args?.workspaceId,
          envKey: args?.envKey,
          envValue: args?.envValue,
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    fireEvent.change(nameInput, { target: { value: "NEW_SECRET" } });
    fireEvent.change(valueInput, { target: { value: "top-secret-val" } });
    fireEvent.click(screen.getByRole("button", { name: "Set" }));

    await screen.findByText("NEW_SECRET");

    expect(valueInput).toHaveAttribute("type", "password");
    expect(screen.getByRole("button", { name: "Show input value" })).toHaveAttribute(
      "aria-pressed",
      "false"
    );
  });
});
