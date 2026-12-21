import assert from "node:assert/strict";
import {
  SILENT_LEVEL,
  levelFromBuckets,
  looksDead,
  smoothLevel,
} from "./micLevel";

// Silence and junk read as zero, never as an error.
assert.equal(levelFromBuckets([]), 0);
assert.equal(levelFromBuckets(Array(16).fill(0)), 0);
assert.equal(levelFromBuckets([Number.NaN, -3, Infinity]), 0);
// Talking moves it, and it never goes past 1.
const talking = levelFromBuckets([0.3, 0.5, 0.4, 0.3, 0.2, 0.2, 0.1, 0.1, 0.1]);
assert.ok(talking > 0.3 && talking <= 1, `talking is ${talking}`);
assert.equal(levelFromBuckets(Array(16).fill(5)), 1);
// Rising is quick, falling is slow.
const up = smoothLevel(0, 1);
const down = 1 - smoothLevel(1, 0);
assert.ok(up > down, "rises faster than it falls");
assert.ok(smoothLevel(0.5, 0.5) === 0.5);
// A dead microphone is noticed after a few seconds, not at once.
assert.equal(looksDead(1000, 0, 2500), false);
assert.equal(looksDead(2600, 0, 2500), true);
assert.ok(SILENT_LEVEL > 0 && SILENT_LEVEL < 0.1);

console.log("micLevel: ok");
