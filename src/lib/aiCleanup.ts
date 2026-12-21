import type { AiCleanupModelInfo, AiCleanupStatus } from "@/bindings";

/** Emitted by the backend when anything on the AI cleanup card changed. */
export const AI_CLEANUP_STATUS_EVENT = "ai-cleanup-status-changed";
/** Emitted with {@link AiCleanupProgress} while the model downloads. */
export const AI_CLEANUP_PROGRESS_EVENT = "ai-cleanup-download-progress";

export interface AiCleanupProgress {
  model_id: string;
  downloaded: number;
  total: number;
}

/** The model that runs: the saved choice, or the recommendation for "auto". */
export const activeModelInfo = (
  status: AiCleanupStatus,
): AiCleanupModelInfo | undefined =>
  status.models.find((m) => m.id === status.active_model);

/** Whole percent for the progress bar; resumes from a partial file. */
export const downloadPercent = (
  progress: AiCleanupProgress | null,
  model: AiCleanupModelInfo | undefined,
): number => {
  const total = progress?.total || model?.size_bytes || 0;
  const done = progress?.downloaded ?? model?.partial_bytes ?? 0;
  if (total <= 0) return 0;
  return Math.min(100, Math.floor((done / total) * 100));
};

/** "812 MB" or "1.3 GB" (decimal units, like the download itself). */
export const formatDownloadSize = (bytes: number): string =>
  bytes >= 1_000_000_000
    ? `${(bytes / 1_000_000_000).toFixed(1)} GB`
    : `${Math.round(bytes / 1_000_000)} MB`;

/** OpenWhispr's page for the cleanup model, where the licence is. */
export const OPENWHISPR_MODEL_PAGE =
  "https://huggingface.co/OpenWhispr/openwhispr-text-edit-0.8b-GGUF";
