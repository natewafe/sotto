import assert from "node:assert/strict";
import { TIP_KEYS, dayNumber, nextTip, tipForDay } from "./tips";

// The tip stays the same all day and changes the next day.
const morning = new Date(2026, 11, 20, 8, 0, 0);
const evening = new Date(2026, 11, 20, 22, 30, 0);
const tomorrow = new Date(2026, 11, 21, 8, 0, 0);
assert.equal(tipForDay(dayNumber(morning)), tipForDay(dayNumber(evening)));
assert.notEqual(tipForDay(dayNumber(morning)), tipForDay(dayNumber(tomorrow)));
// It never points outside the list, even for odd days.
for (const day of [-5, 0, 1, 19_000, 19_999_999])
  assert.ok(tipForDay(day) >= 0 && tipForDay(day) < TIP_KEYS.length);
// "Next tip" walks the list and wraps.
assert.equal(nextTip(0), 1);
assert.equal(nextTip(TIP_KEYS.length - 1), 0);

console.log("tips: ok");
