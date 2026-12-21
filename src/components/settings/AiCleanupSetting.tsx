import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { commands, type AiCleanupStatus } from "@/bindings";
import { Alert } from "../ui/Alert";
import { Button } from "../ui/Button";
import { Dropdown, SettingContainer, SettingsGroup } from "../ui";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";
import {
  AI_CLEANUP_PROGRESS_EVENT,
  AI_CLEANUP_STATUS_EVENT,
  activeModelInfo,
  downloadPercent,
  formatDownloadSize,
  OPENWHISPR_MODEL_PAGE,
  type AiCleanupProgress,
} from "@/lib/aiCleanup";

/**
 * The "AI cleanup" switch: off by default, explained in plain words. Turning
 * it on for the first time asks before downloading the model, then shows the
 * download. Everything runs on this computer.
 */
export const AiCleanupSetting: React.FC<{
  /** Sits flat inside another card (no box of its own). */
  flat?: boolean;
}> = ({ flat = false }) => {
  const { t } = useTranslation();
  const { refreshSettings } = useSettings();
  const [status, setStatus] = useState<AiCleanupStatus | null>(null);
  const [asking, setAsking] = useState(false);
  const [progress, setProgress] = useState<AiCleanupProgress | null>(null);
  const [downloadError, setDownloadError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const result = await commands.getAiCleanupStatus();
    if (result.status === "ok") setStatus(result.data);
  }, []);

  useEffect(() => {
    load();
    const unlisten = [
      listen(AI_CLEANUP_STATUS_EVENT, () => load()),
      listen<AiCleanupProgress>(AI_CLEANUP_PROGRESS_EVENT, (event) =>
        setProgress(event.payload),
      ),
    ];
    return () => {
      unlisten.forEach((p) => p.then((stop) => stop()));
    };
  }, [load]);

  const setEnabled = async (enabled: boolean) => {
    setBusy(true);
    await commands.setAiCleanupEnabled(enabled);
    await refreshSettings();
    await load();
    setBusy(false);
  };

  const downloadAndEnable = async (modelId: string) => {
    setAsking(false);
    setDownloadError(null);
    setProgress(null);
    const result = await commands.downloadAiCleanupModel(modelId);
    setProgress(null);
    if (result.status === "error") {
      setDownloadError(result.error);
    } else if (result.data) {
      await setEnabled(true);
    }
    await load();
  };

  if (!status) return null;

  const model = activeModelInfo(status);
  const downloading = status.downloading !== null;
  const needsDownload = !model?.downloaded;
  // Also asks when the switch is on but the chosen model is not on disk yet
  // (another model was picked, or the file was removed).
  const showAsk =
    asking ||
    (status.enabled &&
      status.uses_local_model &&
      needsDownload &&
      !downloading &&
      !downloadError);

  const onToggle = (on: boolean) => {
    if (!on) {
      setAsking(false);
      setEnabled(false);
    } else if (needsDownload) {
      setAsking(true);
    } else {
      setEnabled(true);
    }
  };

  const statusLine = () => {
    if (!status.enabled) return t("settings.aiCleanup.offNote");
    if (!status.uses_local_model) return t("settings.aiCleanup.usesService");
    if (status.server === "starting") return t("settings.aiCleanup.starting");
    if (status.server === "failed") return t("settings.aiCleanup.failed");
    return t("settings.aiCleanup.ready");
  };

  const modelLabel = (id: string) =>
    t(`settings.aiCleanup.model.${id}`, { defaultValue: id });

  const content = (
    <>
      <ToggleSwitch
        checked={status.enabled}
        onChange={onToggle}
        isUpdating={busy}
        disabled={downloading || (!status.runtime_available && !status.enabled)}
        label={t("settings.aiCleanup.label")}
        description={t("settings.aiCleanup.description")}
        descriptionMode="inline"
        grouped={true}
      />
      <div className="px-4 pb-3 space-y-2 text-sm">
        {!status.runtime_available ? (
          <Alert variant="info" contained>
            {t("settings.aiCleanup.runtimeMissing")}
          </Alert>
        ) : (
          !downloading && <p className="text-mid-gray">{statusLine()}</p>
        )}
        <p className="text-xs text-mid-gray">
          {t("settings.aiCleanup.breakNote")}
        </p>

        {showAsk && model && (
          <div className="space-y-2">
            <p>
              {t("settings.aiCleanup.downloadNeeded", {
                size: formatDownloadSize(model.size_bytes),
              })}
            </p>
            {model.id.startsWith("openwhispr-") && (
              <p className="text-xs text-mid-gray">
                {t("settings.aiCleanup.licence")}{" "}
                <button
                  type="button"
                  className="underline hover:text-text"
                  onClick={() => openUrl(OPENWHISPR_MODEL_PAGE)}
                >
                  {t("settings.aiCleanup.licenceLink")}
                </button>
              </p>
            )}
            <div className="flex gap-2">
              <Button
                variant="primary"
                size="sm"
                onClick={() => downloadAndEnable(model.id)}
              >
                {t("settings.aiCleanup.downloadButton")}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => setAsking(false)}
              >
                {t("settings.aiCleanup.cancel")}
              </Button>
            </div>
          </div>
        )}

        {downloading && (
          <div className="space-y-2">
            <p>
              {t("settings.aiCleanup.downloading", {
                percent: downloadPercent(progress, model),
              })}
            </p>
            <div className="h-2 w-full rounded border border-mid-gray/40 bg-background">
              <div
                className="h-2 rounded bg-logo-primary"
                style={{ width: `${downloadPercent(progress, model)}%` }}
              />
            </div>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => commands.cancelAiCleanupDownload()}
            >
              {t("settings.aiCleanup.cancel")}
            </Button>
          </div>
        )}

        {downloadError && !downloading && model && (
          <Alert variant="error" contained>
            <div className="space-y-2">
              <p>{t("settings.aiCleanup.downloadFailed")}</p>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => downloadAndEnable(model.id)}
              >
                {t("settings.aiCleanup.retry")}
              </Button>
            </div>
          </Alert>
        )}
      </div>
      {status.runtime_available && status.models.length > 1 && (
        <SettingContainer
          title={t("settings.aiCleanup.model.title")}
          description={t("settings.aiCleanup.model.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Dropdown
            selectedValue={status.choice}
            disabled={downloading}
            onSelect={async (choice) => {
              await commands.setAiCleanupModel(choice);
              await load();
            }}
            options={[
              {
                value: "auto",
                label: t("settings.aiCleanup.model.auto", {
                  model: modelLabel(status.recommended_model),
                }),
              },
              ...status.models.map((m) => ({
                value: m.id,
                label: modelLabel(m.id),
              })),
            ]}
          />
        </SettingContainer>
      )}
    </>
  );

  return flat ? (
    <div className="-mx-4 border-t border-moss/40 pt-2">{content}</div>
  ) : (
    <SettingsGroup title={t("settings.aiCleanup.title")}>
      {content}
    </SettingsGroup>
  );
};
