// What Sotto is doing right now, in three words a person understands:
// ready, listening, working. Kept free of app imports so a plain `bun` test
// can load it.

export type DictationPhase = "ready" | "listening" | "working";

/** What the app tells the window (the same events the practice screen uses). */
export type DictationSignal =
  | { kind: "recording"; phase: string }
  | { kind: "complete" };

/**
 * The next phase after a signal. Unknown recording phases count as "working",
 * the same way the practice screen reads them: only a key press starts
 * listening, a cancel returns to ready, and a finished dictation returns to
 * ready whatever came before it.
 */
export const nextPhase = (
  _previous: DictationPhase,
  signal: DictationSignal,
): DictationPhase => {
  if (signal.kind === "complete") return "ready";
  switch (signal.phase) {
    case "started":
    case "locked":
      return "listening";
    case "cancelled":
      return "ready";
    default:
      return "working";
  }
};
