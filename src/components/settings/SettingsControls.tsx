import { useCallback, useEffect, useRef, useState } from "react";

export interface DebouncedPathInputProps {
  id: string;
  label: string;
  description?: string;
  initial: string;
  placeholder?: string;
  persist: (value: string) => Promise<unknown>;
  onPersistError: (message: string) => void;
  disabled?: boolean;
  maxLength?: number;
}

/**
 * Text input that persists trimmed values via a 500ms debounced onChange,
 * flushes immediately on Enter, and flushes any pending edit on unmount so
 * navigating away can never lose data.
 */
export function DebouncedPathInput({
  id,
  label,
  description,
  initial,
  placeholder,
  persist,
  onPersistError,
  disabled,
  maxLength = 260,
}: DebouncedPathInputProps) {
  const [draft, setDraft] = useState(initial);
  const draftRef = useRef(initial);
  const savedRef = useRef(initial);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    setDraft(initial);
    draftRef.current = initial;
    savedRef.current = initial;
  }, [initial]);

  const persistNow = useCallback(
    (raw: string) => {
      const trimmed = raw.trim();
      if (trimmed === savedRef.current) return;
      const previous = savedRef.current;
      savedRef.current = trimmed;
      Promise.resolve(persist(trimmed)).catch((e) => {
        onPersistError(String(e));
        savedRef.current = previous;
        draftRef.current = previous;
        setDraft(previous);
      });
    },
    [persist, onPersistError]
  );

  const handleChange = useCallback(
    (raw: string) => {
      setDraft(raw);
      draftRef.current = raw;
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        persistNow(raw);
      }, 500);
    },
    [persistNow]
  );

  // Flush pending edits when the settings view or tab unmounts.
  useEffect(
    () => () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        void persistNow(draftRef.current);
      }
    },
    [persistNow]
  );

  return (
    <div>
      <label htmlFor={id} className="block text-[13px] font-medium text-ink">
        {label}
      </label>
      {description && (
        <p className="mt-0.5 mb-2 text-xs leading-relaxed text-ink-faint">
          {description}
        </p>
      )}
      <input
        id={id}
        value={draft}
        onChange={(e) => handleChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            if (timerRef.current !== null) {
              window.clearTimeout(timerRef.current);
              timerRef.current = null;
            }
            persistNow(draftRef.current);
          }
        }}
        maxLength={maxLength}
        disabled={disabled}
        spellCheck={false}
        placeholder={placeholder}
        className="w-full max-w-xs rounded bg-raised px-2.5 py-1.5 font-mono text-[13px] text-ink-strong placeholder-ink-faint outline-none ring-1 ring-transparent focus:ring-focus/50 disabled:opacity-40"
      />
    </div>
  );
}

export interface ToggleProps {
  checked: boolean;
  disabled?: boolean;
  ariaLabel?: string;
  onChange: (value: boolean) => void;
}

export function Toggle({
  checked,
  disabled,
  ariaLabel,
  onChange,
}: ToggleProps) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative h-5 w-10 shrink-0 rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${
        checked ? "bg-accent" : "bg-raised-hover"
      }`}
    >
      <span
        className={`absolute top-0.5 left-0.5 h-4 w-4 rounded-full shadow transition-transform ${
          // Not plain white: Almanac's accent is itself near-white, so a white
          // knob on a checked switch vanishes into its own track.
          checked ? "translate-x-5 bg-accent-on" : "bg-ink-strong"
        }`}
      />
    </button>
  );
}
