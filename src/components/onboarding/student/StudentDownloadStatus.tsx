import React from "react";
import { useTranslation } from "react-i18next";
import { DownloadStatus } from "../DownloadStatus";
import type { useOnboardingModels } from "../useOnboardingModels";
import type { CatalogModel } from "@/lib/models/catalog";

/**
 * The download line in the footer. Same as the normal one, except a stopped
 * download says what to do in plain words (most often there is no internet,
 * or the school Wi-Fi blocked it) and that nothing is lost.
 */
export const StudentDownloadStatus: React.FC<{
  models: ReturnType<typeof useOnboardingModels>;
  model: CatalogModel | undefined;
}> = ({ models, model }) => {
  const { t } = useTranslation();
  if (model && models.downloadState(model).state === "failed")
    return (
      <div className="flex min-w-0 items-center gap-[10px] text-start">
        <span
          aria-hidden="true"
          className="grid size-[16px] shrink-0 place-items-center rounded-full bg-warning text-[11px] font-bold leading-none text-background"
        >
          !
        </span>
        <div className="min-w-0 leading-[1.35]">
          <div role="status" className="text-small font-medium text-warning">
            {t("student.download.stopped")}
          </div>
          <div className="text-label text-ink-3">
            {t("student.download.retryHelp")}
          </div>
        </div>
      </div>
    );
  return <DownloadStatus models={models} model={model} />;
};
