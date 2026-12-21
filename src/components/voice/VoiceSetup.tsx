import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { Check, Mic, Square, TriangleAlert } from "lucide-react";
import { Button } from "../ui/Button";
import {
  LEVEL_EVENT,
  errorCode,
  voiceSetup,
  type Take,
  type TakePosition,
  type VoiceSetupError,
  type VoiceSetupStatus,
} from "@/lib/voiceSetup";

type Phase =
  | "loading"
  | "intro"
  | "ready"
  | "starting"
  | "recording"
  | "checking"
  | "review"
  | "saved"
  | "finished";

/** Phases in which another sentence may be picked. */
/** How a round is spoken; the second script's rounds are "check-<style>". */
const styleOf = (round: string) => round.replace(/^check-/, "");

const CAN_MOVE: Phase[] = ["intro", "ready", "review", "saved", "finished"];
const SAVED_PAUSE_MS = 650;
const WHISPER_TIPS = ["throat", "distance", "pace"] as const;

// Clicking a control must not leave it focused, or Space would press it again.
const keepFocus = (event: React.MouseEvent) => event.preventDefault();

/**
 * Guided voice recording (PLAN.md 10.5): three rounds, one sentence on screen
 * at a time, each saved as its own clip. Progress lives in the backend, so
 * closing the app and coming back resumes at the same sentence.
 */
export const VoiceSetup: React.FC = () => {
  const { t } = useTranslation();
  const [status, setStatus] = useState<VoiceSetupStatus | null>(null);
  const [pos, setPos] = useState<TakePosition | null>(null);
  const [phase, setPhase] = useState<Phase>("loading");
  const [review, setReview] = useState<Take | null>(null);
  const [error, setError] = useState<VoiceSetupError | null>(null);
  const [levels, setLevels] = useState<number[]>([]);
  const [elapsed, setElapsed] = useState(0);
  // The second script (new sentences, test clips only) follows the first in
  // capture mode. `check` is its progress; null when it is not offered.
  const [script, setScript] = useState<"setup" | "check">("setup");
  const [check, setCheck] = useState<VoiceSetupStatus | null>(null);
  const scriptRef = useRef<"setup" | "check">("setup");
  // Rounds whose explanation was shown in this visit.
  const introSeen = useRef(new Set<string>());
  const advanceTimer = useRef<number | null>(null);
  const startedAt = useRef(0);

  const clearAdvance = () => {
    if (advanceTimer.current !== null) {
      window.clearTimeout(advanceTimer.current);
      advanceTimer.current = null;
    }
  };

  /** Show `to`, or the finished view when nothing is left. */
  const place = useCallback((s: VoiceSetupStatus, to: TakePosition | null) => {
    clearAdvance();
    setStatus(s);
    setReview(null);
    if (!to) {
      setPos((p) => p ?? { round: s.rounds[0], index: 1 });
      setPhase("finished");
      return;
    }
    setPos(to);
    setPhase(introSeen.current.has(to.round) ? "ready" : "intro");
  }, []);

  useEffect(() => {
    (async () => {
      const s = await voiceSetup.status();
      if (!s.next && s.capture_mode) {
        const c = await voiceSetup.checkStatus();
        setCheck(c);
        // Already started: carry on where it stopped.
        if (c.next && c.done > 0) {
          scriptRef.current = "check";
          setScript("check");
          place(c, c.next);
          return;
        }
      }
      place(s, s.next);
    })().catch((e) => setError(errorCode(e)));
    let gone = false;
    let unlisten: (() => void) | undefined;
    listen<number[]>(LEVEL_EVENT, (event) => setLevels(event.payload)).then(
      (un) => {
        if (gone) un();
        else unlisten = un;
      },
    );
    return () => {
      gone = true;
      unlisten?.();
      clearAdvance();
      // Leaving the page drops any take in progress and frees the microphone.
      voiceSetup.end().catch(() => {});
    };
  }, [place]);

  useEffect(() => {
    if (phase !== "recording") return;
    const timer = window.setInterval(
      () => setElapsed((Date.now() - startedAt.current) / 1000),
      250,
    );
    return () => window.clearInterval(timer);
  }, [phase]);

  const jump = (round: string, index: number) => {
    if (!status || !CAN_MOVE.includes(phase)) return;
    clearAdvance();
    setError(null);
    setReview(null);
    setPos({ round, index });
    setPhase(introSeen.current.has(round) ? "ready" : "intro");
  };

  /** Switch between the first script and the second one. */
  const openScript = async (which: "setup" | "check") => {
    if (!CAN_MOVE.includes(phase)) return;
    try {
      const s =
        which === "check"
          ? await voiceSetup.checkStatus()
          : await voiceSetup.status();
      if (which === "check") setCheck(s);
      scriptRef.current = which;
      setScript(which);
      setError(null);
      setPos(null);
      place(s, s.next);
    } catch (e) {
      setError(errorCode(e));
    }
  };

  const startRound = () => {
    if (!pos) return;
    introSeen.current.add(pos.round);
    setError(null);
    setPhase("ready");
    // Opens the microphone now, so the first take starts at once.
    voiceSetup.begin().catch((e) => setError(errorCode(e)));
  };

  const record = async () => {
    if (!pos) return;
    setError(null);
    setReview(null);
    setPhase("starting");
    try {
      await voiceSetup.startTake(pos.round, pos.index);
      setLevels([]);
      startedAt.current = Date.now();
      setElapsed(0);
      setPhase("recording");
    } catch (e) {
      setError(errorCode(e));
      setPhase("ready");
    }
  };

  const stop = async () => {
    setPhase("checking");
    try {
      const take = await voiceSetup.finishTake();
      const s =
        scriptRef.current === "check"
          ? await voiceSetup.checkStatus()
          : await voiceSetup.status();
      if (scriptRef.current === "check") setCheck(s);
      setStatus(s);
      if (take.accepted) {
        setPhase("saved");
        advanceTimer.current = window.setTimeout(
          () => place(s, s.next),
          SAVED_PAUSE_MS,
        );
      } else {
        setReview(take);
        setPhase("review");
      }
    } catch (e) {
      setError(errorCode(e));
      setPhase("ready");
    }
  };

  const cancel = async () => {
    await voiceSetup.cancelTake().catch(() => {});
    setPhase("ready");
  };

  const keep = async () => {
    if (!pos) return;
    try {
      const s = await voiceSetup.acceptTake(pos.round, pos.index);
      place(s, s.next);
    } catch (e) {
      setError(errorCode(e));
    }
  };

  const redo = () => {
    setReview(null);
    setPhase("ready");
  };

  // Space drives the whole flow, so both hands can stay off the mouse.
  const keys = useRef({ space: () => {}, escape: () => {} });
  keys.current = {
    space: () => {
      if (phase === "intro") startRound();
      else if (phase === "ready") void record();
      else if (phase === "recording") void stop();
      else if (phase === "review") redo();
    },
    escape: () => {
      if (phase === "recording") void cancel();
    },
  };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.repeat || event.ctrlKey || event.metaKey || event.altKey)
        return;
      const tag = (event.target as HTMLElement | null)?.tagName ?? "";
      // A focused control handles its own keys.
      if (["BUTTON", "INPUT", "TEXTAREA", "SELECT"].includes(tag)) return;
      if (event.code === "Space") {
        event.preventDefault();
        keys.current.space();
      } else if (event.code === "Escape") {
        keys.current.escape();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const errorBox = error && (
    <div
      role="alert"
      className="flex items-start gap-2 rounded-lg border border-error bg-error-wash px-3 py-2 text-sm"
    >
      <TriangleAlert className="mt-0.5 h-4 w-4 shrink-0 text-error" />
      <p>{t(`voiceSetup.errors.${error}`)}</p>
    </div>
  );

  if (!status || !pos) {
    return (
      <div className="max-w-3xl w-full mx-auto space-y-4">
        <h1 className="text-lg font-semibold">{t("voiceSetup.title")}</h1>
        {errorBox}
      </div>
    );
  }

  const count = status.sentences.length;
  const takeAt = (round: string, index: number) =>
    status.takes.find((x) => x.round === round && x.index === index);
  const roundDone = (round: string) =>
    status.takes.filter((x) => x.round === round && x.accepted).length;
  const current = takeAt(pos.round, pos.index);
  const minutesLeft = Math.max(1, Math.ceil(status.seconds_left / 60));
  const busy = !CAN_MOVE.includes(phase);
  const roundNumber = status.rounds.indexOf(pos.round) + 1;

  return (
    <div className="max-w-3xl w-full mx-auto space-y-4">
      <div className="space-y-1 px-1">
        <h1 className="text-lg font-semibold">{t("voiceSetup.title")}</h1>
        {script === "check" && (
          <p className="text-xs font-medium uppercase tracking-wide text-ink-3">
            {t("voiceSetup.check.label")}
          </p>
        )}
        <p className="text-sm text-ink-3">{t("voiceSetup.lead")}</p>
      </div>

      <div className="space-y-1 px-1">
        <div className="flex justify-between text-xs text-ink-3">
          <span>
            {t("voiceSetup.progress", {
              done: status.done,
              total: status.total,
            })}
          </span>
          {status.done < status.total && (
            <span>{t("voiceSetup.timeLeft", { count: minutesLeft })}</span>
          )}
        </div>
        <div
          className="h-1.5 w-full overflow-hidden rounded-full bg-line"
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={status.total}
          aria-valuenow={status.done}
        >
          <div
            className="h-full rounded-full bg-logo-primary transition-[width]"
            style={{ width: `${(status.done / status.total) * 100}%` }}
          />
        </div>
      </div>

      <div className="grid grid-cols-3 gap-2">
        {status.rounds.map((round) => {
          const active = round === pos.round;
          const done = roundDone(round);
          return (
            <button
              key={round}
              type="button"
              disabled={busy}
              onMouseDown={keepFocus}
              onClick={() => {
                const first =
                  status.sentences.findIndex(
                    (_, i) => !takeAt(round, i + 1)?.accepted,
                  ) + 1;
                jump(round, first || 1);
              }}
              className={`flex items-center justify-between rounded-lg border px-3 py-2 text-sm transition-colors disabled:cursor-not-allowed ${
                active
                  ? "border-logo-primary bg-logo-primary/20 font-medium"
                  : "border-line bg-background hover:border-line-strong"
              }`}
            >
              <span>{t(`voiceSetup.rounds.${styleOf(round)}.name`)}</span>
              <span className="flex items-center gap-1 text-xs text-ink-3">
                {done === count && <Check className="h-3.5 w-3.5" />}
                {t("voiceSetup.roundCount", { done, total: count })}
              </span>
            </button>
          );
        })}
      </div>

      <div className="flex flex-wrap gap-1.5 px-1">
        {status.sentences.map((_, i) => {
          const index = i + 1;
          const take = takeAt(pos.round, index);
          const here = index === pos.index && phase !== "finished";
          const look = take?.accepted
            ? take.kept_despite_issues
              ? "border-warning bg-warning-wash"
              : "border-transparent bg-logo-primary/40"
            : "border-line bg-background";
          return (
            <button
              key={index}
              type="button"
              disabled={busy}
              onMouseDown={keepFocus}
              onClick={() => jump(pos.round, index)}
              aria-label={t("voiceSetup.sentenceLabel", { index })}
              aria-current={here ? "step" : undefined}
              className={`h-7 w-7 rounded-full border text-xs tabular-nums transition-colors disabled:cursor-not-allowed ${look} ${
                here ? "ring-2 ring-logo-primary ring-offset-1" : ""
              }`}
            >
              {index}
            </button>
          );
        })}
      </div>

      {errorBox}

      <div className="rounded-lg border border-line bg-background p-6">
        {phase === "finished" && (
          <div className="space-y-2 text-center" data-testid="voice-finished">
            <Check className="mx-auto h-8 w-8" />
            <h2 className="text-base font-semibold">
              {t(
                script === "check"
                  ? "voiceSetup.check.finishedTitle"
                  : "voiceSetup.finished.title",
              )}
            </h2>
            <p className="text-sm">
              {script === "check"
                ? t("voiceSetup.check.finishedBody", { total: status.done })
                : t(
                    status.capture_mode
                      ? "voiceSetup.finished.savedCapture"
                      : "voiceSetup.finished.saved",
                    {
                      total: status.done,
                      profile: status.profile_sentences * status.rounds.length,
                    },
                  )}
            </p>
            {script === "setup" && (
              <p className="text-sm text-ink-3">
                {t("voiceSetup.finished.purpose")}
              </p>
            )}
            <p className="text-sm text-ink-3">
              {t("voiceSetup.finished.body")}
            </p>
            {script === "setup" && check?.next && (
              <div className="space-y-2 border-t border-line pt-3">
                <p className="text-sm">{t("voiceSetup.check.offer")}</p>
                <Button
                  size="lg"
                  onMouseDown={keepFocus}
                  onClick={() => openScript("check")}
                >
                  {t(
                    check.done > 0
                      ? "voiceSetup.check.resume"
                      : "voiceSetup.check.start",
                  )}
                </Button>
              </div>
            )}
            {script === "setup" && check && !check.next && (
              <p className="text-sm text-ink-3">{t("voiceSetup.check.done")}</p>
            )}
            {script === "check" && (
              <Button
                variant="secondary"
                size="sm"
                onMouseDown={keepFocus}
                onClick={() => openScript("setup")}
              >
                {t("voiceSetup.check.back")}
              </Button>
            )}
          </div>
        )}

        {phase === "intro" && (
          <div className="space-y-3">
            <p className="text-xs font-medium uppercase tracking-wide text-ink-3">
              {t("voiceSetup.roundOf", {
                number: roundNumber,
                count: status.rounds.length,
              })}
            </p>
            <h2 className="text-xl font-semibold">
              {t(`voiceSetup.rounds.${styleOf(pos.round)}.title`)}
            </h2>
            <p className="text-sm">
              {t(`voiceSetup.rounds.${styleOf(pos.round)}.body`)}
            </p>
            {styleOf(pos.round) === "whisper" && (
              <ul className="list-disc space-y-1 ps-5 text-sm">
                {WHISPER_TIPS.map((tip) => (
                  <li key={tip}>
                    {t(`voiceSetup.rounds.whisper.tips.${tip}`)}
                  </li>
                ))}
              </ul>
            )}
            <div className="flex items-center gap-3 pt-2">
              <Button size="lg" onMouseDown={keepFocus} onClick={startRound}>
                {t("voiceSetup.startRound")}
              </Button>
              <span className="text-xs text-ink-3">
                {t("voiceSetup.hints.space")}
              </span>
            </div>
          </div>
        )}

        {phase !== "finished" && phase !== "intro" && (
          <div className="space-y-4">
            <p className="text-xs font-medium uppercase tracking-wide text-ink-3">
              {t("voiceSetup.sentenceOf", {
                index: pos.index,
                count,
                round: t(`voiceSetup.rounds.${styleOf(pos.round)}.name`),
              })}
            </p>
            <p className="min-h-16 select-text text-2xl font-medium leading-snug">
              {status.sentences[pos.index - 1]}
            </p>

            {phase === "recording" && (
              <div
                className="flex h-10 items-end gap-1"
                aria-hidden="true"
                data-testid="voice-levels"
              >
                {Array.from({ length: 16 }, (_, i) => (
                  <div
                    key={i}
                    className="flex-1 rounded-sm bg-logo-primary"
                    style={{
                      height: `${Math.max(6, Math.min(1, levels[i] ?? 0) * 100)}%`,
                    }}
                  />
                ))}
              </div>
            )}

            {phase === "review" && review && (
              <div
                role="status"
                className="space-y-1 rounded-lg border border-warning bg-warning-wash px-3 py-2 text-sm"
              >
                {review.issues.map((issue) => (
                  <p key={issue} className="flex items-start gap-2">
                    <TriangleAlert className="mt-0.5 h-4 w-4 shrink-0 text-warning" />
                    <span>
                      {t(
                        issue === "too_quiet" &&
                          styleOf(pos.round) === "whisper"
                          ? "voiceSetup.issues.too_quiet_whisper"
                          : `voiceSetup.issues.${issue}`,
                      )}
                    </span>
                  </p>
                ))}
              </div>
            )}

            <div className="flex min-h-10 items-center gap-3">
              {phase === "ready" && (
                <>
                  <Button
                    size="lg"
                    onMouseDown={keepFocus}
                    onClick={() => void record()}
                    className="flex items-center gap-2"
                  >
                    <Mic className="h-4 w-4" />
                    {t("voiceSetup.record")}
                  </Button>
                  {current?.accepted && status.next && (
                    <Button
                      variant="outline"
                      size="lg"
                      onMouseDown={keepFocus}
                      onClick={() =>
                        status.next &&
                        jump(status.next.round, status.next.index)
                      }
                    >
                      {t("voiceSetup.resume")}
                    </Button>
                  )}
                  <span className="text-xs text-ink-3">
                    {t(
                      current?.accepted
                        ? "voiceSetup.hints.alreadySaved"
                        : "voiceSetup.hints.ready",
                    )}
                  </span>
                </>
              )}
              {phase === "starting" && (
                <span className="text-sm text-ink-3">
                  {t("voiceSetup.state.starting")}
                </span>
              )}
              {phase === "recording" && (
                <>
                  <Button
                    size="lg"
                    variant="danger"
                    onMouseDown={keepFocus}
                    onClick={() => void stop()}
                    className="flex items-center gap-2"
                  >
                    <Square className="h-4 w-4" />
                    {t("voiceSetup.done")}
                  </Button>
                  <Button
                    variant="ghost"
                    size="lg"
                    onMouseDown={keepFocus}
                    onClick={() => void cancel()}
                  >
                    {t("voiceSetup.cancel")}
                  </Button>
                  <span className="text-xs text-ink-3" role="status">
                    {t("voiceSetup.state.recording", {
                      seconds: Math.floor(elapsed),
                    })}
                    {" · "}
                    {t("voiceSetup.hints.recording")}
                  </span>
                </>
              )}
              {phase === "checking" && (
                <span className="text-sm text-ink-3">
                  {t("voiceSetup.state.checking")}
                </span>
              )}
              {phase === "saved" && (
                <span
                  className="flex items-center gap-2 text-sm font-medium"
                  role="status"
                >
                  <Check className="h-4 w-4" />
                  {t("voiceSetup.state.saved")}
                </span>
              )}
              {phase === "review" && (
                <>
                  <Button size="lg" onMouseDown={keepFocus} onClick={redo}>
                    {t("voiceSetup.tryAgain")}
                  </Button>
                  <Button
                    variant="outline"
                    size="lg"
                    onMouseDown={keepFocus}
                    onClick={() => void keep()}
                  >
                    {t("voiceSetup.keepAnyway")}
                  </Button>
                </>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
