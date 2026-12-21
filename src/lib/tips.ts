// The one tip shown on Home. Every tip describes something Sotto does today.
// Kept free of app imports so a plain `bun` test can load it.

/** Keys under `home.tips` in the English strings, in the order they rotate. */
export const TIP_KEYS = [
  "tapToTalk",
  "cancel",
  "history",
  "cleanup",
  "tray",
  "microphone",
  "private",
] as const;

export type TipKey = (typeof TIP_KEYS)[number];

/** Whole days since 1970 for a moment in time, in the local time zone. */
export const dayNumber = (when: Date): number =>
  Math.floor((when.getTime() - when.getTimezoneOffset() * 60_000) / 86_400_000);

/** The tip for a given day: the same all day, a new one tomorrow. */
export const tipForDay = (
  day: number,
  count: number = TIP_KEYS.length,
): number => ((day % count) + count) % count;

/** The tip after `index`, wrapping to the first. */
export const nextTip = (
  index: number,
  count: number = TIP_KEYS.length,
): number => (index + 1) % count;
