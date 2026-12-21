// The practice sentence on the last setup screen, and how a take is judged.
//
// No app imports: `bun src/components/onboarding/student/practice.test.ts`
// runs this on its own.

/**
 * The sentence the student reads. About 19 words: 6 to 7 seconds at a normal
 * pace. It must stay over 5 seconds, because the speed check ignores anything
 * shorter (a short take says little about speed).
 */
export const PRACTICE_SENTENCE =
  "I can write a whole paragraph just by talking, and the words appear when I let go of the key.";

/** Speech shorter than this says nothing about speed (same rule as isTooSlow). */
export const MIN_JUDGED_SECONDS = 5;

/**
 * Slower than this many seconds of speech per second of waiting is "slow".
 * Same budget as the catalog's `isTooSlow`: dictationSeconds / overallMaxWait.
 * Passed in so this file needs no catalog.
 */
export type SlowRule = (speechSeconds: number, waitSeconds: number) => boolean;

export type Verdict =
  /** Fast enough. */
  | { kind: "fast" }
  /** Under 5 s of speech: accepted, but the speed was not judged. */
  | { kind: "short" }
  /**
   * Slow, but it was the first take since the model loaded. A first take also
   * pays for loading the model into memory, so it is not trusted: read the
   * sentence once more.
   */
  | { kind: "recheck" }
  /** Slow on a take that was not the first one. */
  | { kind: "slow" };

/**
 * Judge one take that typed its words.
 * @param takesBefore how many takes already typed words with this model
 */
export const judgeTake = (
  speechSeconds: number,
  waitSeconds: number,
  takesBefore: number,
  isSlow: SlowRule,
): Verdict => {
  if (speechSeconds < MIN_JUDGED_SECONDS) return { kind: "short" };
  if (!isSlow(speechSeconds, waitSeconds)) return { kind: "fast" };
  return takesBefore === 0 ? { kind: "recheck" } : { kind: "slow" };
};
