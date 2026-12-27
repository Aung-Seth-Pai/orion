import { useState } from "react";
import type { Workspace } from "../types";
import type { ModuleId, ModuleState } from "../utils/modules";
import AiSearchSettingsTab from "./settings/AiSearchSettingsTab";
import DataSettingsTab from "./settings/DataSettingsTab";
import GeneralSettingsTab from "./settings/GeneralSettingsTab";
import ModulesSettingsTab from "./settings/ModulesSettingsTab";

interface SettingsViewProps {
  onError: (message: string | null) => void;
  onDataReplaced: () => void;
  onPackImported?: (firstWorkspaceId: string | null) => void;
  workspaces?: Workspace[];
  modules?: ModuleState;
  modulesLoaded?: boolean;
  onToggleModule?: (id: ModuleId, enabled: boolean) => Promise<boolean> | void;
}

const TABS = ["general", "modules", "ai", "data"] as const;
const TAB_LABELS: Record<(typeof TABS)[number], string> = {
  general: "General",
  modules: "Modules",
  ai: "AI Search",
  data: "Data",
};

export default function SettingsView({
  onError,
  onDataReplaced,
  onPackImported,
  workspaces = [],
  modules,
  modulesLoaded,
  onToggleModule,
}: SettingsViewProps) {
  const [tab, setTab] = useState<(typeof TABS)[number]>("general");

  return (
    <section className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-2.5 border-b border-rule/80 px-4">
        <h2 className="text-sm font-medium text-ink">Settings</h2>
        <div className="ml-auto flex overflow-hidden rounded-md ring-1 ring-rule-strong">
          {TABS.map((t) => (
            <button
              key={t}
              onClick={() => setTab(t)}
              className={`px-3 py-1 text-xs font-medium transition-colors cursor-default ${
                tab === t
                  ? "bg-accent text-accent-on"
                  : "text-ink-muted hover:text-ink"
              }`}
            >
              {TAB_LABELS[t]}
            </button>
          ))}
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto p-5">
        <div className="max-w-xl">
          {tab === "general" && <GeneralSettingsTab onError={onError} />}
          {tab === "modules" && (
            <ModulesSettingsTab
              onError={onError}
              modules={modules}
              modulesLoaded={modulesLoaded}
              onToggleModule={onToggleModule}
            />
          )}
          {tab === "ai" && <AiSearchSettingsTab onError={onError} />}
          {tab === "data" && (
            <DataSettingsTab
              onError={onError}
              onDataReplaced={onDataReplaced}
              onPackImported={onPackImported}
              workspaces={workspaces}
              modules={modules}
            />
          )}
        </div>
      </div>
    </section>
  );
}
