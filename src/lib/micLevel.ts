// The microphone meter on the practice screen. The app sends 16 frequency
// buckets many times a second while recording; these helpers turn them into
// one smooth 0 to 1 number, and say when the microphone seems to be dead.
// Kept free of app imports so a plain `bun` test can load it.

/** Buckets that carry speech (the low ones); the rest is mostly hiss. */
const SPEECH_BUCKETS = 9;

/** Loudness 0 to 1 from one frame of buckets. Bad input counts as silence. */
export const levelFromBuckets = (buckets: readonly number[]): number => {
  const used = buckets.slice(0, SPEECH_BUCKETS);
  if (used.length === 0) return 0;
  let total = 0;
  for (const value of used)
    total += Number.isFinite(value) ? Math.max(0, value) : 0;
  // Speech sits well below 1 in these buckets: lift it so normal talking
  // moves the meter most of the way.
  return Math.min(1, (total / used.length) * 2.2);
};

/** Move toward the new level, falling slower than rising so it reads calmly. */
export const smoothLevel = (previous: number, next: number): number => {
  const weight = next > previous ? 0.5 : 0.15;
  return previous + (next - previous) * weight;
};

/** Below this the microphone is effectively silent. */
export const SILENT_LEVEL = 0.02;

/**
 * Whether it has been listening for `listeningMs` with no sound at all:
 * `lastLoudAt` is when the level was last above SILENT_LEVEL (or when
 * listening began).
 */
export const looksDead = (
  now: number,
  lastLoudAt: number,
  thresholdMs = 2500,
): boolean => now - lastLoudAt >= thresholdMs;
