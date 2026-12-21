import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Check } from "lucide-react";
import type { OSType } from "@/lib/utils/keyboard";
import { useSettings } from "@/hooks/useSettings";
import { Button } from "../../ui/Button";
import { Keycaps } from "../../shared/Keycaps";
import { MicrophoneDropdown } from "../../settings/MicrophoneSelector";
import { OnboardingShell, ScreenHeader } from "../OnboardingShell";
import { MicMeter } from "./MicMeter";
import { PRACTICE_SENTENCE } from "./practiceJudge";
import { usePracticeTakes } from "./usePracticeTakes";

/** How long the keys can do nothing before the help card appears. */
const STUCK_AFTER_MS = 15_000;

/** What the slow-laptop card needs to offer the Light model. */
export interface LightOffer {
  /** Light's size in MB. */
  sizeMb: number | undefined;
  /** Light is being downloaded or checked right now. */
  busy: boolean;
  /** The download of Light stopped. */
  failed: boolean;
  /** Progress line while it downloads (already worded), else null. */
  progress: React.ReactNode;
  onSwitch: () => void;
}

interface PracticeProps {
  progress: { index: number; count: number };
  os: OSType;
  /** The model in use: changes when Light replaces Standard. */
  modelKey: string;
  /** The model in use is Light, so there is nothing smaller to offer. */
  onLight: boolean;
  /** Present only when Light can be offered (English, not yet chosen). */
  light: LightOffer | null;
  onBack: () => void;
  onFinish: () => void;
}

/** Screen 3: read one sentence; the speed check decides if Light is offered. */
export const Practice: React.FC<PracticeProps> = ({
  progress,
  os,
  modelKey,
  onLight,
  light,
  onBack,
  onFinish,
}) => {
  const { t, i18n } = useTranslation();
  const { getSetting, refreshAudioDevices } = useSettings();
  const shortcut = getSetting("bindings")?.transcribe?.current_binding ?? "";
  const takes = usePracticeTakes(modelKey);
  const { result } = takes;
  /** They chose to stay on Standard after the slow warning. */
  const [kept, setKept] = useState(false);
  useEffect(() => setKept(false), [modelKey]);

  // The microphone heard nothing while listening (live, from the meter).
  const [micDead, setMicDead] = useState(false);
  const onDead = useCallback((dead: boolean) => setMicDead(dead), []);
  // The keys did nothing for a while: say what to try instead of leaving
  // someone staring at an empty box.
  const [waited, setWaited] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setWaited(true), STUCK_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);
  const stuck = waited && !takes.heardKey;

  const silent = result.kind === "silent";
  useEffect(() => {
    if (silent) refreshAudioDevices();
  }, [silent, refreshAudioDevices]);

  const seconds = (s: number) =>
    t("onboarding.try.seconds", {
      value: new Intl.NumberFormat(i18n.language, {
        minimumFractionDigits: 1,
        maximumFractionDigits: 1,
      }).format(s),
    });

  const verdict = result.kind === "typed" ? result.verdict.kind : null;
  const slowOffer = verdict === "slow" && !!light && !kept && !onLight;
  // Finish opens once a take worked and no choice is waiting.
  const worked =
    verdict === "fast" || verdict === "short" || verdict === "slow";
  const canFinish = worked && !slowOffer;

  const status = ((): React.ReactNode => {
    if (takes.phase === "listening")
      return <Line tone="quiet">{t("student.practice.listening")}</Line>;
    if (takes.phase === "typing")
      return <Line tone="quiet">{t("student.practice.typing")}</Line>;
    switch (result.kind) {
      case "typed": {
        const sentence = {
          wait: seconds(result.waitSeconds),
          audio: Math.round(result.audioSeconds),
        };
        switch (result.verdict.kind) {
          case "fast":
            return (
              <>
                <Line tone="good">
                  <strong>{t("student.practice.worked")}</strong>{" "}
                  {t("student.practice.took", sentence)}
                </Line>
                <p className="m-0 mt-[6px] text-small text-ink-3">
                  {t("student.practice.tip")}
                </p>
              </>
            );
          case "short":
            return (
              <>
                <Line tone="good">
                  <strong>{t("student.practice.worked")}</strong>
                </Line>
                <p className="m-0 mt-[6px] text-small text-ink-3">
                  {t("student.practice.tip")}
                </p>
              </>
            );
          case "recheck":
            return (
              <Line tone="warning">
                <strong>{t("student.practice.recheck")}</strong>{" "}
                {t("student.practice.recheckSub", sentence)}
              </Line>
            );
          case "slow":
            return slowOffer ? null : (
              <Line tone={onLight ? "quiet" : "warning"}>
                {onLight
                  ? t("student.practice.slowLight", sentence)
                  : t("student.practice.slowKept", sentence)}
              </Line>
            );
        }
        return null;
      }
      case "silent":
        return (
          <Problem
            title={t("onboarding.try.silent")}
            sub={t("onboarding.try.silentSub")}
          >
            <div
              className="mt-[8px] inline-block"
              onMouseDown={(ev) => ev.preventDefault()}
            >
              <MicrophoneDropdown
                placement="above"
                tone="neutral"
                onPicked={() => {
                  takes.dismiss();
                  takes.field.current?.focus({ preventScroll: true });
                }}
              />
            </div>
          </Problem>
        );
      case "noWords":
      case "nothingTyped":
        return (
          <Problem
            title={t(`onboarding.try.${result.kind}`)}
            sub={t(`onboarding.try.${result.kind}Sub`)}
          />
        );
      default:
        return (
          <Line tone="quiet">
            {t(
              onLight
                ? "student.practice.lightReady"
                : "student.practice.waiting",
            )}
          </Line>
        );
    }
  })();

  return (
    <OnboardingShell
      progress={progress}
      onBack={onBack}
      hint={t(
        canFinish ? "student.practice.later" : "student.practice.skipHint",
      )}
      primary={
        canFinish ? (
          <Button variant="primary" size="lg" onClick={onFinish}>
            {t("student.practice.finish")}
          </Button>
        ) : (
          <Button
            variant="outline"
            size="lg"
            disabled={slowOffer}
            onClick={onFinish}
          >
            {t("student.practice.skip")}
          </Button>
        )
      }
    >
      <div className="flex h-full min-h-0 flex-col items-center px-gutter pt-[6px] text-center">
        <ScreenHeader
          title={t("student.practice.title")}
          sub={
            <span className="inline-flex flex-wrap items-center justify-center gap-[6px]">
              {t("student.practice.hold")}
              {/* The comma belongs to the keys: no gap between them. */}
              <span className="inline-flex items-center">
                <Keycaps binding={shortcut} osType={os} size="line" />
                {t("student.practice.readAloud")}
              </span>
            </span>
          }
        />
        <p
          className="mt-lead m-0 w-full rounded-panel border-[1.5px] border-line-strong bg-background px-[20px] py-[14px] font-display text-[20px] font-[600] leading-[1.4] text-text"
          data-testid="practice-sentence"
        >
          “{PRACTICE_SENTENCE}”
        </p>
        <textarea
          ref={takes.field}
          aria-label={t("student.practice.boxLabel")}
          placeholder={t("student.practice.placeholder")}
          spellCheck={false}
          rows={2}
          className={`mt-[12px] w-full resize-none rounded-panel border-[1.5px] bg-background px-[16px] py-[10px] text-body text-text focus:outline-none ${
            verdict === "fast" || verdict === "short"
              ? "border-moss"
              : "border-line-strong"
          }`}
        />
        <MicMeter listening={takes.phase === "listening"} onDead={onDead} />
        {micDead && takes.phase === "listening" && (
          <div className="mt-[8px] w-full text-start">
            <Problem
              title={t("student.practice.deadTitle")}
              sub={t("student.practice.deadSub")}
            >
              <div
                className="mt-[8px] inline-block"
                onMouseDown={(ev) => ev.preventDefault()}
              >
                <MicrophoneDropdown placement="above" tone="neutral" />
              </div>
            </Problem>
          </div>
        )}
        <div
          className="mt-[12px] w-full text-start"
          role="status"
          aria-live="polite"
        >
          {status}
        </div>
        {stuck && (
          <div className="mt-[8px] w-full rounded-panel border-[1.5px] border-warning bg-warning-wash p-[14px] text-start">
            <div className="font-semibold">
              {t("student.practice.stuckTitle")}
            </div>
            <p className="m-0 mt-[4px] text-small text-ink-2">
              {t("student.practice.stuckBody")}
            </p>
            <Button
              className="mt-[10px]"
              variant="outline"
              size="md"
              onClick={onBack}
            >
              {t("student.practice.stuckButton")}
            </Button>
          </div>
        )}
        {slowOffer && light && (
          <SlowCard
            light={light}
            took={
              result.kind === "typed"
                ? {
                    wait: seconds(result.waitSeconds),
                    audio: Math.round(result.audioSeconds),
                  }
                : null
            }
            onKeep={() => setKept(true)}
          />
        )}
      </div>
    </OnboardingShell>
  );
};

type Tone = "good" | "warning" | "quiet";

const TONES: Record<Tone, string> = {
  good: "text-text",
  warning: "text-text",
  quiet: "text-ink-2",
};

/** One status line, with a round mark for a good result. */
const Line: React.FC<{ tone: Tone; children: React.ReactNode }> = ({
  tone,
  children,
}) => (
  <div className={`flex items-start gap-[10px] ${TONES[tone]}`}>
    {tone === "good" && (
      <span
        aria-hidden="true"
        className="mt-[2px] grid size-[22px] shrink-0 place-items-center rounded-full bg-moss text-background"
      >
        <Check size={14} strokeWidth={3} />
      </span>
    )}
    {tone === "warning" && (
      <span
        aria-hidden="true"
        className="mt-[2px] grid size-[22px] shrink-0 place-items-center rounded-full bg-warning text-[13px] font-bold leading-none text-background"
      >
        !
      </span>
    )}
    <div className="min-w-0">{children}</div>
  </div>
);

const Problem: React.FC<{
  title: string;
  sub: string;
  children?: React.ReactNode;
}> = ({ title, sub, children }) => (
  <Line tone="warning">
    <strong>{title}</strong> {sub}
    {children}
  </Line>
);

/** The slow-laptop choice: Light in one click, or stay on Standard. */
const SlowCard: React.FC<{
  light: LightOffer;
  took: { wait: string; audio: number } | null;
  onKeep: () => void;
}> = ({ light, took, onKeep }) => {
  const { t } = useTranslation();
  const size = light.sizeMb ? `${Math.round(light.sizeMb)} MB` : "";
  return (
    <div
      role="group"
      aria-label={t("student.practice.slowTitle")}
      className="mt-[8px] w-full rounded-panel border-[1.5px] border-warning bg-warning-wash p-[14px] text-start"
    >
      <div className="font-semibold">
        {took
          ? t("student.practice.slowTook", took)
          : t("student.practice.slowTitle")}
      </div>
      <p className="m-0 mt-[4px] text-small text-ink-2">
        {t("student.practice.slowBody", { size })}
      </p>
      {light.failed && (
        <p className="m-0 mt-[4px] text-small font-medium text-warning">
          {t("student.practice.lightFailed")}
        </p>
      )}
      {light.busy && (
        <div className="mt-[8px] text-small text-ink-2">{light.progress}</div>
      )}
      <div className="mt-[10px] flex gap-[8px]">
        <Button
          variant="primary"
          size="md"
          disabled={light.busy}
          onClick={light.onSwitch}
        >
          {t(
            light.failed
              ? "student.practice.retryLight"
              : "student.practice.switchLight",
            { size },
          )}
        </Button>
        <Button
          variant="outline"
          size="md"
          disabled={light.busy}
          onClick={onKeep}
        >
          {t("student.practice.keep")}
        </Button>
      </div>
    </div>
  );
};
