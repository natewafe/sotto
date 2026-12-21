/**
 * The practice screen's takes: recording events in, one judged result out.
 * Smaller than useTryEngine (no hold-versus-tap lessons): any way of using the
 * key counts, and what matters is whether the words landed and how fast.
 */
import { useEffect, useRef, useState } from "react";
import { commands, events } from "@/bindings";
import { isTooSlow } from "@/lib/models/catalog";
import { judgeTake, type Verdict } from "./practiceJudge";

export type PracticePhase = "idle" | "listening" | "typing";

export type PracticeResult =
  | { kind: "none" }
  /** It typed the words into the box. */
  | {
      kind: "typed";
      verdict: Verdict;
      audioSeconds: number;
      waitSeconds: number;
    }
  /** It transcribed, but the cursor was not in the box. */
  | { kind: "nothingTyped" }
  /** The microphone sent only digital silence. */
  | { kind: "silent" }
  /** Sound, but no words in it. */
  | { kind: "noWords" };

/**
 * @param resetKey changes when the speech model changes: the next take is a
 *   first take again (the new model loads cold) and the old result is dropped.
 */
export const usePracticeTakes = (resetKey: string) => {
  const field = useRef<HTMLTextAreaElement>(null);
  const [phase, setPhase] = useState<PracticePhase>("idle");
  /** The key has done something at least once on this screen. */
  const [heardKey, setHeardKey] = useState(false);
  const [result, setResult] = useState<PracticeResult>({ kind: "none" });
  /** Takes that typed their words with the current model. */
  const typedTakes = useRef(0);

  useEffect(() => {
    typedTakes.current = 0;
    setResult({ kind: "none" });
  }, [resetKey]);

  // Focus the box so the first take types there; coming back to it clears
  // "nothing landed".
  useEffect(() => {
    const box = field.current;
    box?.focus({ preventScroll: true });
    const fixed = () => {
      if (document.activeElement !== box) return;
      setResult((r) => (r.kind === "nothingTyped" ? { kind: "none" } : r));
    };
    box?.addEventListener("focus", fixed);
    window.addEventListener("focus", fixed);
    return () => {
      box?.removeEventListener("focus", fixed);
      window.removeEventListener("focus", fixed);
    };
  }, []);

  // Normally done on earlier screens; repeated in case they were skipped.
  useEffect(() => {
    commands.initializeEnigo().catch(console.error);
    commands.initializeShortcuts().catch(console.error);
  }, []);

  useEffect(() => {
    const offState = events.recordingStateEvent.listen(({ payload }) => {
      const p = payload.phase;
      setHeardKey(true);
      if (p === "started") {
        // A new take starts with an empty box.
        if (field.current) field.current.value = "";
        setResult({ kind: "none" });
        setPhase("listening");
      } else if (p === "locked") {
        setPhase("listening");
      } else if (p === "cancelled") {
        setPhase("idle");
      } else {
        setPhase("typing");
      }
    });
    const offDone = events.transcriptionCompleteEvent.listen(({ payload }) => {
      // Read focus now: it can change before the result is shown.
      const landed =
        document.activeElement === field.current && document.hasFocus();
      setPhase("idle");
      if (payload.outcome === "failed") {
        // The app already shows a notice for this.
        setResult({ kind: "none" });
      } else if (payload.outcome === "silent") {
        setResult({ kind: "silent" });
      } else if (payload.outcome === "empty") {
        setResult({ kind: "noWords" });
      } else if (!landed) {
        setResult({ kind: "nothingTyped" });
      } else {
        const verdict = judgeTake(
          payload.audio_seconds,
          payload.wait_seconds,
          typedTakes.current,
          isTooSlow,
        );
        typedTakes.current += 1;
        setResult({
          kind: "typed",
          verdict,
          audioSeconds: payload.audio_seconds,
          waitSeconds: payload.wait_seconds,
        });
      }
    });
    return () => {
      offState.then((off) => off());
      offDone.then((off) => off());
    };
  }, []);

  return {
    field,
    phase,
    result,
    heardKey,
    dismiss: () => setResult({ kind: "none" }),
  };
};
