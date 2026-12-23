import { useEffect, useRef, useState } from "react";
import { Eye, EyeOff, KeyRound, Loader2, Plus, X } from "lucide-react";
import { deleteEnvVar, getEnvVars, setEnvVar } from "../api/envvars";
import type { EnvVar, Workspace } from "../types";

const MASKED_VALUE = "••••••••";

interface EnvVarsModalProps {
  workspace: Workspace;
  onClose: () => void;
  onError: (message: string | null) => void;
}

export default function EnvVarsModal({ workspace, onClose, onError }: EnvVarsModalProps) {
  const [vars, setVars] = useState<EnvVar[]>([]);
  const [loading, setLoading] = useState(true);
  const [revealedIds, setRevealedIds] = useState<Set<string>>(() => new Set());
  const [key, setKey] = useState("");
  const [value, setValue] = useState("");
  const [showInputValue, setShowInputValue] = useState(false);
  const [saving, setSaving] = useState(false);
  const valueInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let cancelled = false;
    setRevealedIds(new Set());
    setShowInputValue(false);
    getEnvVars(workspace.id)
      .then((list) => !cancelled && setVars(list))
      .catch((e) => !cancelled && onError(String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workspace.id]);

  function selectForEdit(envVar: EnvVar) {
    setKey(envVar.envKey);
    setValue("");
    setShowInputValue(false);
    valueInputRef.current?.focus();
  }

  function toggleReveal(id: string) {
    setRevealedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  function onKeyDown(e: React.KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (
      e.key === "Enter" &&
      !(e.target instanceof HTMLElement && e.target.closest("button"))
    ) {
      e.preventDefault();
      void handleSave();
    }
  }

  async function handleSave() {
    const trimmedKey = key.trim();
    if (!trimmedKey || saving) return;
    onError(null);
    setSaving(true);
    try {
      const saved = await setEnvVar(workspace.id, trimmedKey, value);
      setVars((prev) => {
        const existing = prev.findIndex((v) => v.envKey === saved.envKey);
        if (existing >= 0) {
          const copy = [...prev];
          copy[existing] = saved;
          return copy;
        }
        // Keep alphabetical order like the backend query.
        return [...prev, saved].sort((a, b) =>
          a.envKey.localeCompare(b.envKey, undefined, { sensitivity: "base" })
        );
      });
      setRevealedIds((prev) => {
        if (!prev.has(saved.id)) return prev;
        const next = new Set(prev);
        next.delete(saved.id);
        return next;
      });
      setKey("");
      setValue("");
      setShowInputValue(false);
    } catch (e) {
      onError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete(id: string) {
    onError(null);
    const snapshot = vars;
    setVars((prev) => prev.filter((v) => v.id !== id));
    try {
      await deleteEnvVar(id);
      setRevealedIds((prev) => {
        if (!prev.has(id)) return prev;
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
    } catch (e) {
      onError(String(e));
      setVars(snapshot);
    }
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      onKeyDown={onKeyDown}
      className="fixed inset-0 z-50 flex items-center justify-center bg-void/70 backdrop-blur-sm"
    >
      <div className="mx-4 w-full max-w-md rounded-xl border border-rule-strong bg-surface shadow-2xl">
        <div className="flex items-center gap-2 border-b border-rule px-4 py-3">
          <KeyRound size={14} className="text-ink-faint" />
          <h3 className="text-sm font-medium text-ink">
            Environment variables
          </h3>
          <span className="truncate text-[11px] text-ink-faint">
            · {workspace.name}
          </span>
          <button
            onClick={onClose}
            title="Close (Esc)"
            className="ml-auto rounded p-1 text-ink-faint transition-colors hover:bg-raised hover:text-ink-muted"
          >
            <X size={14} />
          </button>
        </div>

        <p className="px-4 pt-3 pb-1 text-[11px] leading-relaxed text-ink-faint">
          Injected into every automation script run in this workspace.
        </p>

        <div className="max-h-56 overflow-y-auto px-4 pb-2">
          {loading ? (
            <p className="py-4 text-center text-xs text-ink-faint">Loading…</p>
          ) : vars.length === 0 ? (
            <p className="py-4 text-center text-xs text-ink-faint">
              No variables defined yet.
            </p>
          ) : (
            <ul className="space-y-1">
              {vars.map((v) => {
                const isRevealed = revealedIds.has(v.id);
                const isSelected = key.trim() === v.envKey;
                const displayValue = !v.envValue
                  ? "«empty»"
                  : isRevealed
                    ? v.envValue
                    : MASKED_VALUE;
                return (
                  <li
                    key={v.id}
                    onClick={(e) => {
                      if (e.target instanceof HTMLElement && e.target.closest("button")) return;
                      selectForEdit(v);
                    }}
                    className={`group flex items-center gap-1 rounded px-2.5 py-1.5 ring-1 transition-colors ${
                      isSelected
                        ? "bg-raised/70 ring-accent/60"
                        : "bg-void/70 ring-rule hover:bg-raised/50"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => selectForEdit(v)}
                      title={`Click to edit ${v.envKey}`}
                      aria-label={`Edit ${v.envKey}`}
                      className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left outline-none focus-visible:text-ink-strong"
                    >
                      <span className="shrink-0 font-mono text-[11px] text-accent-ink">
                        {v.envKey}
                      </span>
                      <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-ink-muted">
                        = {displayValue}
                      </span>
                      {!v.envValue && (
                        <span
                          title="No value set yet"
                          className="shrink-0 rounded bg-caution/15 px-1.5 py-0.5 text-[10px] font-medium text-caution-ink"
                        >
                          Empty
                        </span>
                      )}
                    </button>
                    {v.envValue && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          toggleReveal(v.id);
                        }}
                        title={
                          isRevealed
                            ? `Hide value for ${v.envKey}`
                            : `Show value for ${v.envKey}`
                        }
                        aria-label={
                          isRevealed
                            ? `Hide value for ${v.envKey}`
                            : `Show value for ${v.envKey}`
                        }
                        aria-pressed={isRevealed}
                        className="shrink-0 rounded p-0.5 text-ink-faint transition-colors hover:text-ink"
                      >
                        {isRevealed ? <EyeOff size={12} /> : <Eye size={12} />}
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleDelete(v.id);
                      }}
                      title={`Delete ${v.envKey}`}
                      aria-label={`Delete ${v.envKey}`}
                      className="shrink-0 rounded p-0.5 text-ink-faint opacity-0 transition-opacity hover:text-danger-ink focus-visible:opacity-100 group-hover:opacity-100"
                    >
                      <X size={12} />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="border-t border-rule p-3">
          <div className="flex items-center gap-2">
            <input
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder="NAME"
              maxLength={128}
              spellCheck={false}
              autoFocus
              className="w-28 min-w-0 rounded bg-raised px-2 py-1.5 font-mono text-xs text-ink-strong placeholder-ink-faint outline-none ring-1 ring-transparent focus:ring-focus/50"
            />
            <span className="text-ink-faint">=</span>
            <div className="relative flex min-w-0 flex-1 items-center">
              <input
                ref={valueInputRef}
                type={showInputValue ? "text" : "password"}
                value={value}
                onChange={(e) => setValue(e.target.value)}
                placeholder="value"
                aria-label="Variable value"
                autoComplete="off"
                maxLength={4096}
                spellCheck={false}
                className="w-full min-w-0 rounded bg-raised py-1.5 pl-2 pr-7 font-mono text-xs text-ink-strong placeholder-ink-faint outline-none ring-1 ring-transparent focus:ring-focus/50"
              />
              <button
                type="button"
                onClick={() => setShowInputValue((prev) => !prev)}
                title={showInputValue ? "Hide input value" : "Show input value"}
                aria-label={showInputValue ? "Hide input value" : "Show input value"}
                aria-pressed={showInputValue}
                className="absolute right-1.5 rounded p-0.5 text-ink-faint transition-colors hover:text-ink"
              >
                {showInputValue ? <EyeOff size={13} /> : <Eye size={13} />}
              </button>
            </div>
            <button
              type="button"
              onClick={() => void handleSave()}
              disabled={!key.trim() || saving}
              title="Set variable (Enter)"
              className="flex shrink-0 items-center gap-1 rounded bg-accent/90 px-2 py-1.5 text-[11px] font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-40"
            >
              {saving ? <Loader2 size={11} className="animate-spin" /> : <Plus size={11} />}
              Set
            </button>
          </div>
          <p className="mt-1.5 text-[10px] text-ink-faint">
            Click a variable to edit, or enter a name to add or update its value.
          </p>
        </div>
      </div>
    </div>
  );
}
