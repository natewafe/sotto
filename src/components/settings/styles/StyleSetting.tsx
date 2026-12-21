import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { SpokenEdits } from "../SpokenEdits";
import { listen } from "@tauri-apps/api/event";
import {
  commands,
  type AiCleanupStatus,
  type PromptModeStatus,
} from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import {
  AI_CLEANUP_PROGRESS_EVENT,
  AI_CLEANUP_STATUS_EVENT,
  activeModelInfo,
  downloadPercent,
  formatDownloadSize,
  OPENWHISPR_MODEL_PAGE,
  type AiCleanupProgress,
} from "@/lib/aiCleanup";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Alert } from "../../ui/Alert";
import { Button } from "../../ui/Button";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { ToggleSwitch } from "../../ui/ToggleSwitch";

export type Style = "spoken" | "clean" | "prompt";

const STYLES: Style[] = ["spoken", "clean", "prompt"];

/** What the settings call for: Prompt wins over Clean up, which wins over As spoken. */
export const currentStyle = (promptOn: boolean, cleanupOn: boolean): Style =>
  promptOn ? "prompt" : cleanupOn ? "clean" : "spoken";

/**
 * The Style setting: As spoken, Clean up, or Prompt. Self-contained; it drives
 * the existing AI cleanup switch and Prompt mode together so only one is on.
 * Prompt mode downloads its model only after asking (size and licence shown).
 */
export const StyleSetting: React.FC = () => {
  const { t } = useTranslation();
  const { refreshSettings } = useSettings();
  const [cleanup, setCleanup] = useState<AiCleanupStatus | null>(null);
  const [prompt, setPrompt] = useState<PromptModeStatus | null>(null);
  const [asking, setAsking] = useState<Style | null>(null);
  const [progress, setProgress] = useState<AiCleanupProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const [c, p] = await Promise.all([
      commands.getAiCleanupStatus(),
      commands.getPromptModeStatus(),
    ]);
    if (c.status === "ok") setCleanup(c.data);
    if (p.status === "ok") setPrompt(p.data);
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

  if (!cleanup || !prompt) return null;

  const style = currentStyle(prompt.enabled, cleanup.enabled);
  const cleanupModel = activeModelInfo(cleanup);
  const downloading = cleanup.downloading !== null || prompt.downloading;
  const runtimeMissing = !prompt.runtime_available;

  const apply = async (target: Style) => {
    setBusy(true);
    setError(null);
    if (target !== "prompt" && prompt.enabled) {
      await commands.setPromptMode(false);
    }
    if (target === "spoken" && cleanup.enabled) {
      await commands.setAiCleanupEnabled(false);
    }
    if (target === "clean") {
      await commands.setAiCleanupEnabled(true);
    }
    if (target === "prompt") {
      if (cleanup.enabled) await commands.setAiCleanupEnabled(false);
      const r = await commands.setPromptMode(true);
      if (r.status === "error") setError(r.error);
    }
    await refreshSettings();
    await load();
    setBusy(false);
  };

  const choose = (target: Style) => {
    if (target === style || busy || downloading) return;
    const needsModel =
      (target === "clean" && !cleanupModel?.downloaded) ||
      (target === "prompt" && !prompt.model.downloaded);
    if (needsModel) {
      setAsking(target);
      setError(null);
    } else {
      setAsking(null);
      apply(target);
    }
  };

  const download = async (target: Style) => {
    setAsking(null);
    setProgress(null);
    setError(null);
    const result =
      target === "prompt"
        ? await commands.downloadPromptModel()
        : await commands.downloadAiCleanupModel(cleanupModel?.id ?? "");
    setProgress(null);
    if (result.status === "error") setError(result.error);
    else if (result.data) await apply(target);
    await load();
  };

  const askModel =
    asking === "prompt"
      ? { size: prompt.model.size_bytes, id: prompt.model.id }
      : cleanupModel
        ? { size: cleanupModel.size_bytes, id: cleanupModel.id }
        : null;
  const activeDownload = prompt.downloading
    ? prompt.model
    : cleanupModel && cleanup.downloading
      ? cleanupModel
      : undefined;

  return (
    <SettingsGroup
      title={t("styles.title")}
      description={t("styles.description")}
    >
      <div
        className="grid grid-cols-1 sm:grid-cols-3 gap-2 px-4 py-3"
        role="radiogroup"
        aria-label={t("styles.title")}
      >
        {STYLES.map((s) => (
          <button
            key={s}
            type="button"
            role="radio"
            aria-checked={style === s}
            data-testid={`style-${s}`}
            disabled={busy || downloading || (s === "prompt" && runtimeMissing)}
            onClick={() => choose(s)}
            className={`text-start rounded-lg border px-3 py-2 transition-colors disabled:opacity-60 ${
              style === s
                ? "border-logo-primary bg-logo-primary/10"
                : "border-line hover:border-logo-primary"
            }`}
          >
            <span className="block text-sm font-medium">
              {t(`styles.${s}.name`)}
            </span>
            <span className="block text-xs text-mid-gray">
              {t(`styles.${s}.short`)}
            </span>
          </button>
        ))}
      </div>

      <div className="px-4 pb-3 space-y-2 text-sm">
        <p>{t(`styles.${style}.explain`)}</p>
        <div className="rounded-md border border-line bg-wash px-3 py-2 space-y-1">
          <p className="text-xs uppercase tracking-wide text-ink-3">
            {t("styles.example")}
          </p>
          <p>
            <span className="text-mid-gray">{t("styles.youSay")}</span>{" "}
            {t(`styles.${style}.before`)}
          </p>
          <p className="whitespace-pre-line">
            <span className="text-mid-gray">{t("styles.youGet")}</span>{" "}
            {t(`styles.${style}.after`)}
          </p>
        </div>
        {runtimeMissing && (
          <Alert variant="info" contained>
            {t("styles.runtimeMissing")}
          </Alert>
        )}
        {style === "prompt" && (
          <ToggleSwitch
            checked={prompt.spoken_trigger}
            onChange={async (on) => {
              await commands.setPromptModeTrigger(on);
              await load();
            }}
            label={t("styles.trigger")}
            description={t("styles.triggerDescription")}
            descriptionMode="inline"
            grouped={false}
          />
        )}
        {style !== "prompt" && prompt.spoken_trigger && (
          <p className="text-xs text-mid-gray">{t("styles.triggerHint")}</p>
        )}

        {asking && askModel && (
          <div className="space-y-2" data-testid="style-download-ask">
            <p>
              {t(
                asking === "prompt"
                  ? "styles.prompt.downloadNeeded"
                  : "settings.aiCleanup.downloadNeeded",
                { size: formatDownloadSize(askModel.size) },
              )}
            </p>
            <p className="text-xs text-mid-gray">
              {asking === "prompt" ? (
                t("styles.prompt.licence", {
                  licence: prompt.license,
                  model: prompt.model_name,
                })
              ) : (
                <>
                  {t("settings.aiCleanup.licence")}{" "}
                  <button
                    type="button"
                    className="underline hover:text-text"
                    onClick={() => openUrl(OPENWHISPR_MODEL_PAGE)}
                  >
                    {t("settings.aiCleanup.licenceLink")}
                  </button>
                </>
              )}
            </p>
            <div className="flex gap-2">
              <Button size="sm" onClick={() => download(asking)}>
                {t("settings.aiCleanup.downloadButton")}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => setAsking(null)}
              >
                {t("settings.aiCleanup.cancel")}
              </Button>
            </div>
          </div>
        )}

        {activeDownload && (
          <div className="space-y-2">
            <p>
              {t("settings.aiCleanup.downloading", {
                percent: downloadPercent(progress, activeDownload),
              })}
            </p>
            <div className="h-2 w-full rounded border border-mid-gray/40 bg-background">
              <div
                className="h-2 rounded bg-logo-primary"
                style={{
                  width: `${downloadPercent(progress, activeDownload)}%`,
                }}
              />
            </div>
            <Button
              size="sm"
              variant="secondary"
              onClick={() =>
                prompt.downloading
                  ? commands.cancelPromptModelDownload()
                  : commands.cancelAiCleanupDownload()
              }
            >
              {t("settings.aiCleanup.cancel")}
            </Button>
          </div>
        )}
        {error && !downloading && (
          <Alert variant="error" contained>
            {error}
          </Alert>
        )}
        {style !== "spoken" && (
          <p className="text-xs text-mid-gray">
            {t("settings.aiCleanup.breakNote")}
          </p>
        )}
        <p className="text-xs text-mid-gray">{t("styles.private")}</p>
      </div>
      {/* "Scratch that" works in every style, with or without AI cleanup. */}
      <SpokenEdits descriptionMode="inline" grouped={true} />
    </SettingsGroup>
  );
};
