import { ListTodo, Loader2, Terminal } from "lucide-react";
import {
  MODULES,
  useModules,
  type ModuleId,
  type ModuleState,
} from "../../utils/modules";
import { Toggle } from "./SettingsControls";

interface ModulesSettingsTabProps {
  onError: (message: string | null) => void;
  /** Controlled module state from MainShell; falls back to internal hydration when omitted. */
  modules?: ModuleState;
  modulesLoaded?: boolean;
  onToggleModule?: (id: ModuleId, enabled: boolean) => Promise<boolean> | void;
}

function ModuleIcon({ id }: { id: ModuleId }) {
  switch (id) {
    case "tasks":
      return <ListTodo size={14} />;
    case "automation":
      return <Terminal size={14} />;
  }
}

export default function ModulesSettingsTab({
  onError,
  modules,
  modulesLoaded,
  onToggleModule,
}: ModulesSettingsTabProps) {
  const controlled = modules !== undefined && onToggleModule !== undefined;
  const fallback = useModules({
    onError,
    hydrateOnMount: !controlled,
  });

  const activeModules = controlled ? modules : fallback.modules;
  const loaded = controlled ? (modulesLoaded ?? true) : fallback.loaded;
  const handleToggle = controlled ? onToggleModule : fallback.setModuleEnabled;

  // COMPROMISE(038): Inline Default IDE Command and Custom Interpreters
  // settings remain in GeneralSettingsTab temporarily and move inside the
  // Automation & Developer Tools card in
  // issues/039-relocate-automation-settings-and-update-e5.md.
  return (
    <div className="space-y-2.5">
      <p className="px-0.5 text-xs leading-relaxed text-ink-faint">
        Enable optional workspace capabilities. Turning a module off hides it
        across the app without deleting any of your saved data.
      </p>

      {MODULES.map((mod) => (
        <div
          key={mod.id}
          className="flex items-start gap-3.5 rounded-lg border border-rule bg-surface/70 p-4"
        >
          <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded bg-accent/15 text-accent-ink">
            <ModuleIcon id={mod.id} />
          </span>
          <div className="min-w-0 flex-1">
            <p className="text-[13px] font-medium text-ink">{mod.name}</p>
            <p className="mt-0.5 text-xs leading-relaxed text-ink-faint">
              {mod.description}
            </p>
          </div>
          <div className="pt-0.5">
            {!loaded ? (
              <Loader2 size={16} className="animate-spin text-ink-faint" />
            ) : (
              <Toggle
                checked={activeModules[mod.id]}
                ariaLabel={mod.name}
                onChange={(value) => void handleToggle(mod.id, value)}
              />
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
