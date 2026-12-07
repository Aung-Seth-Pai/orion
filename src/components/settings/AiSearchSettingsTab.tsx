import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Download,
  Loader2,
  RefreshCw,
  Sparkles,
  Trash2,
} from "lucide-react";
import { confirm } from "@tauri-apps/plugin-dialog";
import { getAiStatus, reindexAll, removeAiModel } from "../../api/ai";
import type { AiStatus } from "../../types";

interface AiSearchSettingsTabProps {
  onError: (message: string | null) => void;
}

export default function AiSearchSettingsTab({
  onError,
}: AiSearchSettingsTabProps) {
  const [aiStatus, setAiStatus] = useState<AiStatus | null>(null);
  const [buildingIndex, setBuildingIndex] = useState(false);
  const [removingModel, setRemovingModel] = useState(false);
  const [aiMessage, setAiMessage] = useState<string | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const refreshAiStatus = useCallback(() => {
    getAiStatus()
      .then((status) => {
        if (mountedRef.current) setAiStatus(status);
      })
      .catch((e) => {
        if (mountedRef.current) onError(String(e));
      });
  }, [onError]);

  useEffect(() => {
    refreshAiStatus();
  }, [refreshAiStatus]);

  const handleBuildIndex = useCallback(async () => {
    if (buildingIndex) return;
    onError(null);
    setAiMessage(null);
    setBuildingIndex(true);
    try {
      await reindexAll();
      if (mountedRef.current) {
        setAiMessage(
          "Semantic search is ready. Type /ai in the search bar to use it."
        );
      }
    } catch (e) {
      // The download is the most likely failure, and it is resumable — say so
      // rather than leaving the user guessing whether to start over.
      if (mountedRef.current) setAiMessage(null);
      onError(`${e}. You can safely press the button again to resume.`);
    } finally {
      if (mountedRef.current) setBuildingIndex(false);
      refreshAiStatus();
    }
  }, [buildingIndex, onError, refreshAiStatus]);

  const handleRemoveModel = useCallback(async () => {
    if (removingModel || buildingIndex) return;
    const approved = await confirm(
      "Delete the downloaded model and clear the search index? Your workspaces, links and scripts are not affected, and you can download it again at any time.",
      { title: "Remove Semantic Search", kind: "warning" }
    );
    if (!approved) return;

    onError(null);
    setAiMessage(null);
    setRemovingModel(true);
    try {
      await removeAiModel();
      if (mountedRef.current) {
        setAiMessage(
          "Model removed and index cleared. The memory it was using is released when you next restart Orion."
        );
      }
    } catch (e) {
      onError(String(e));
    } finally {
      if (mountedRef.current) setRemovingModel(false);
      refreshAiStatus();
    }
  }, [removingModel, buildingIndex, onError, refreshAiStatus]);

  return (
    <div className="space-y-3">
      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <div className="mb-3 flex items-start gap-3">
          <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded bg-accent/15 text-accent-ink">
            <Sparkles size={14} />
          </span>
          <div className="min-w-0">
            <p className="text-[13px] font-medium text-ink">Semantic Search</p>
            <p className="mt-0.5 text-xs leading-relaxed text-ink-faint">
              Find things by meaning instead of exact words — searching “deploy
              my app live” can surface a script called “Ship the release to
              production”. Type{" "}
              <span className="font-mono text-ink-muted">/ai</span> in the
              search bar once this is enabled.
            </p>
          </div>
        </div>

        <dl className="mb-3 grid grid-cols-2 gap-2 border-t border-rule pt-3 text-xs">
          <div>
            <dt className="text-ink-faint">Model</dt>
            <dd className="mt-0.5 font-medium">
              {aiStatus === null ? (
                <span className="text-ink-faint">Checking…</span>
              ) : aiStatus.downloaded ? (
                <span className="text-positive-ink">Ready</span>
              ) : (
                <span className="text-ink-muted">Not downloaded</span>
              )}
            </dd>
          </div>
          <div>
            <dt className="text-ink-faint">On disk</dt>
            <dd className="mt-0.5 font-medium text-ink-muted">
              {aiStatus === null
                ? "—"
                : aiStatus.modelBytes === 0
                  ? "Nothing cached"
                  : `${(aiStatus.modelBytes / 1024 / 1024).toFixed(0)} MB`}
            </dd>
          </div>
          <div>
            <dt className="text-ink-faint">Indexed items</dt>
            <dd className="mt-0.5 font-medium text-ink-muted">
              {aiStatus === null
                ? "—"
                : `${aiStatus.indexedCount} of ${aiStatus.indexableCount}`}
            </dd>
          </div>
        </dl>

        {/* Only flagged once the model is present: before that, the
            empty index is expected rather than out of date. */}
        {aiStatus?.downloaded &&
          aiStatus.indexedCount < aiStatus.indexableCount && (
            <p className="mb-3 flex items-start gap-2 rounded border border-caution/30 bg-caution/10 px-2.5 py-2 text-xs leading-relaxed text-caution-ink/90">
              <AlertTriangle size={13} className="mt-0.5 shrink-0" />
              <span>
                {aiStatus.indexableCount - aiStatus.indexedCount} item(s) are not
                in the index yet and will not appear in{" "}
                <span className="font-mono">/ai</span> results. Rebuild to
                include them.
              </span>
            </p>
          )}

        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => void handleBuildIndex()}
            disabled={buildingIndex || removingModel || aiStatus === null}
            className="flex items-center gap-1.5 rounded bg-accent/90 px-3 py-1.5 text-xs font-medium text-accent-on transition-colors enabled:hover:bg-accent-bright disabled:cursor-not-allowed disabled:opacity-50"
          >
            {/* Fetching ~90 MB and re-embedding what is already local
                are different actions and should not share an icon. */}
            {buildingIndex ? (
              <Loader2 size={13} className="animate-spin" />
            ) : aiStatus?.downloaded ? (
              <RefreshCw size={13} />
            ) : (
              <Download size={13} />
            )}
            {buildingIndex
              ? "Working…"
              : aiStatus?.downloaded
                ? "Rebuild Index"
                : "Download Model & Build Index (~90MB)"}
          </button>

          {/* Only offered once there is something to remove. */}
          {aiStatus?.downloaded && (
            <button
              onClick={() => void handleRemoveModel()}
              disabled={removingModel || buildingIndex}
              className="flex items-center gap-1.5 rounded border border-rule-strong px-3 py-1.5 text-xs font-medium text-ink-muted transition-colors enabled:hover:border-danger/50 enabled:hover:text-danger-ink disabled:cursor-not-allowed disabled:opacity-50"
            >
              {removingModel ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <Trash2 size={13} />
              )}
              Remove model
            </button>
          )}
        </div>

        {buildingIndex && (
          <p className="mt-2.5 text-xs leading-relaxed text-ink-muted">
            {aiStatus?.downloaded
              ? "Re-embedding every item. You can keep using Orion while it works."
              : "The one-time ~90 MB download can take several minutes. It resumes automatically if the connection drops, and you can keep using Orion while it works."}
          </p>
        )}
        {aiMessage && !buildingIndex && (
          <p className="mt-2.5 flex items-start gap-1.5 text-xs leading-relaxed text-positive-ink">
            <Check size={13} className="mt-0.5 shrink-0" />
            {aiMessage}
          </p>
        )}
      </div>

      <div className="rounded-lg border border-rule bg-surface/70 p-4">
        <p className="text-[13px] font-medium text-ink">
          What leaves your computer
        </p>
        <p className="mt-0.5 text-xs leading-relaxed text-ink-faint">
          Only the one-time model download itself. The model then runs locally
          on your CPU — your workspaces, links, scripts and search queries are
          never uploaded anywhere. Remove model deletes the downloaded weights
          and clears the index whenever you want the space back.
        </p>
      </div>
    </div>
  );
}
