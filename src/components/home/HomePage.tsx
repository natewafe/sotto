import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, Copy, Lightbulb, Loader2, Mic } from "lucide-react";
import { commands, events, type HistoryEntry } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useOsType } from "@/hooks/useOsType";
import { useDictationStatus } from "@/hooks/useDictationStatus";
import { useModelStore } from "@/stores/modelStore";
import { Keycaps } from "../shared/Keycaps";
import { Button } from "../ui/Button";
import { navigate } from "@/lib/navigation";
import { TIP_KEYS, dayNumber, nextTip, tipForDay } from "@/lib/tips";
import { formatRelativeTime } from "@/utils/dateFormat";
import { copyToClipboard } from "../settings/history/clipboard";
import { historyText } from "../settings/history/historyText";
import { AllSetCard, useAllSetCardShown } from "../settings/general/AllSetCard";

const RECENT_COUNT = 3;

/** One recent dictation with a Copy button that says "Copied" for a moment. */
const RecentRow: React.FC<{ entry: HistoryEntry }> = ({ entry }) => {
  const { t, i18n } = useTranslation();
  const [copied, setCopied] = useState(false);
  const text = historyText(entry).trim();
  const copy = async () => {
    if (await copyToClipboard(text)) {
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    }
  };
  return (
    <li className="flex items-start gap-3 py-3">
      <div className="min-w-0 flex-1">
        <p className="m-0 line-clamp-2 select-text text-sm">{text}</p>
        <p className="m-0 mt-1 text-xs text-ink-3">
          {formatRelativeTime(String(entry.timestamp), i18n.language)}
        </p>
      </div>
      <Button
        variant="secondary"
        size="sm"
        onClick={copy}
        aria-label={t("home.recent.copyLabel", { text: text.slice(0, 40) })}
        className="shrink-0 inline-flex items-center gap-1.5"
      >
        {copied ? (
          <Check size={14} aria-hidden="true" />
        ) : (
          <Copy size={14} aria-hidden="true" />
        )}
        {copied ? t("home.recent.copied") : t("home.recent.copy")}
      </Button>
    </li>
  );
};

/** Home: is Sotto working, what do I press, what did I just say. */
export const HomePage: React.FC = () => {
  const { t } = useTranslation();
  const os = useOsType();
  const { settings } = useSettings();
  const phase = useDictationStatus();
  const { currentModel, models, loading } = useModelStore();
  const [recent, setRecent] = useState<HistoryEntry[] | null>(null);
  const [tip, setTip] = useState(() =>
    tipForDay(dayNumber(new Date()), TIP_KEYS.length),
  );
  // The "You're all set" card already says where Sotto lives: no second time.
  const allSetShown = useAllSetCardShown();
  const shownTip = allSetShown && TIP_KEYS[tip] === "tray" ? nextTip(tip) : tip;

  const loadRecent = useCallback(async () => {
    const result = await commands.getHistoryEntries(null, RECENT_COUNT + 2);
    if (result.status !== "ok") return setRecent([]);
    setRecent(
      result.data.entries
        .filter((e) => historyText(e).trim().length > 0)
        .slice(0, RECENT_COUNT),
    );
  }, []);

  useEffect(() => {
    loadRecent();
    const off = events.historyUpdatePayload.listen(() => loadRecent());
    return () => {
      off.then((fn) => fn());
    };
  }, [loadRecent]);

  const binding = settings?.bindings?.transcribe?.current_binding ?? "";
  const activation = settings?.shortcut_activation ?? "hold_or_toggle";
  const modelInfo = models.find((m) => m.id === currentModel);
  const haveModel = !!modelInfo?.is_downloaded;
  const cleanupOn = settings?.post_process_enabled ?? false;
  const modelMissing = !loading && !haveModel;

  const statusText = modelMissing
    ? t("home.status.noModel")
    : t(`home.status.${phase}`);
  const dot =
    phase === "listening"
      ? "bg-logo-primary animate-pulse motion-reduce:animate-none"
      : phase === "working"
        ? "bg-warning"
        : modelMissing
          ? "bg-warning"
          : "bg-moss";

  return (
    <div className="max-w-3xl w-full mx-auto space-y-4">
      <AllSetCard />

      <section
        aria-labelledby="home-status"
        className="rounded-panel border-[1.5px] border-line-strong bg-background p-5"
      >
        <div className="flex items-center gap-3">
          <span
            aria-hidden="true"
            className={`size-3 shrink-0 rounded-full ${dot}`}
          />
          <h1
            id="home-status"
            role="status"
            className="m-0 text-xl font-semibold"
          >
            {statusText}
          </h1>
          {phase === "working" && (
            <Loader2
              size={18}
              aria-hidden="true"
              className="animate-spin motion-reduce:animate-none text-ink-2"
            />
          )}
        </div>

        {modelMissing ? (
          <div className="mt-3">
            <p className="m-0 text-ink-2">{t("home.noModel.body")}</p>
            <Button
              className="mt-3"
              variant="primary"
              onClick={() => navigate("models")}
            >
              {t("home.noModel.button")}
            </Button>
          </div>
        ) : (
          <>
            <p className="m-0 mt-3 leading-8 text-base">
              {t("home.how.before")}{" "}
              <Keycaps binding={binding} osType={os} size="line" />
              {t("home.how.after")}
            </p>
            {activation !== "push_to_talk" && (
              <p className="m-0 mt-1 text-sm text-ink-2">{t("home.how.tap")}</p>
            )}
            <p className="m-0 mt-3 text-sm text-ink-2">
              {t("home.summary", {
                model: modelInfo?.name ?? "",
                cleanup: cleanupOn ? t("home.on") : t("home.off"),
              })}{" "}
              <button
                type="button"
                onClick={() => navigate("general")}
                className="cursor-pointer border-0 bg-transparent p-0 text-sm font-medium text-text underline underline-offset-[3px] hover:text-ink-2"
              >
                {t("home.changeSettings")}
              </button>
            </p>
          </>
        )}
      </section>

      <section
        aria-labelledby="home-recent"
        className="rounded-panel border border-line bg-background px-5 py-4"
      >
        <div className="flex items-center justify-between">
          <h2 id="home-recent" className="m-0 text-base font-semibold">
            {t("home.recent.title")}
          </h2>
          {recent && recent.length > 0 && (
            <button
              type="button"
              onClick={() => navigate("history")}
              className="cursor-pointer border-0 bg-transparent p-0 text-sm text-ink-2 underline underline-offset-[3px] hover:text-text"
            >
              {t("home.recent.seeAll")}
            </button>
          )}
        </div>
        {recent === null ? null : recent.length === 0 ? (
          <div className="flex items-start gap-3 pt-3 text-ink-2">
            <Mic size={20} aria-hidden="true" className="mt-0.5 shrink-0" />
            <p className="m-0 text-sm">
              {t("home.recent.empty.before")}{" "}
              <Keycaps binding={binding} osType={os} size="line" />
              {t("home.recent.empty.after")}
            </p>
          </div>
        ) : (
          <ul className="m-0 mt-1 list-none divide-y divide-line p-0">
            {recent.map((entry) => (
              <RecentRow key={entry.id} entry={entry} />
            ))}
          </ul>
        )}
      </section>

      <section
        aria-labelledby="home-tip"
        className="flex items-start gap-3 rounded-panel border border-line bg-wash px-5 py-4"
      >
        <Lightbulb
          size={20}
          aria-hidden="true"
          className="mt-0.5 shrink-0 text-ink-2"
        />
        <div className="min-w-0 flex-1">
          <h2 id="home-tip" className="m-0 text-sm font-semibold">
            {t("home.tip.title")}
          </h2>
          <p className="m-0 mt-1 text-sm text-ink-2">
            {t(`home.tips.${TIP_KEYS[shownTip]}`, {
              context: os === "macos" ? "mac" : undefined,
            })}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setTip(() => nextTip(shownTip))}
          className="shrink-0 cursor-pointer border-0 bg-transparent p-0 text-sm text-ink-2 underline underline-offset-[3px] hover:text-text"
        >
          {t("home.tip.another")}
        </button>
      </section>

      <p className="m-0 px-1 text-sm text-ink-3">
        {t("home.help.before")}{" "}
        <button
          type="button"
          onClick={() => navigate("help")}
          className="cursor-pointer border-0 bg-transparent p-0 text-sm font-medium text-text underline underline-offset-[3px]"
        >
          {t("home.help.link")}
        </button>
        {t("home.help.after")}
      </p>
    </div>
  );
};
