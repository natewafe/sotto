// Standalone assert check. Run with:
//   bun src/components/onboarding/student/practiceJudge.test.ts
import assert from "node:assert";
import {
  judgeTake,
  MIN_JUDGED_SECONDS,
  PRACTICE_SENTENCE,
  type SlowRule,
} from "./practiceJudge";

// A stand-in for the catalog rule: slow means under 2x real time.
const slow: SlowRule = (speech, wait) => speech / Math.max(wait, 0.05) < 2;

// The sentence is long enough to be judged: ~19 words, 2.5 words a second.
const words = PRACTICE_SENTENCE.split(/\s+/).length;
assert.ok(words / 2.5 >= MIN_JUDGED_SECONDS, `only ${words} words`);

// Fast take: fine, first or not.
assert.deepEqual(judgeTake(6, 0.4, 0, slow), { kind: "fast" });
assert.deepEqual(judgeTake(6, 0.4, 3, slow), { kind: "fast" });

// A short take is accepted and never judged.
assert.deepEqual(judgeTake(3, 9, 0, slow), { kind: "short" });
assert.deepEqual(judgeTake(4.9, 9, 2, slow), { kind: "short" });

// A slow FIRST take is not trusted (cold model): read it again.
assert.deepEqual(judgeTake(6, 10.7, 0, slow), { kind: "recheck" });

// A slow take after that is trusted.
assert.deepEqual(judgeTake(6, 4, 1, slow), { kind: "slow" });

console.log("practiceJudge.test.ts: ok");
