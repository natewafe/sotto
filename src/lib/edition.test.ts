// Standalone assert check (no JS unit-test runner in this repo). Run with:
//   bun src/lib/edition.test.ts
import assert from "node:assert";
import {
  canAutoOpenVoiceSetup,
  isEditionFlagOn,
  isSectionAvailable,
} from "./edition";

// The flag only counts when it is exactly "1" or "true".
assert.equal(isEditionFlagOn("1"), true);
assert.equal(isEditionFlagOn("true"), true);
assert.equal(isEditionFlagOn(undefined), false);
assert.equal(isEditionFlagOn(""), false);
assert.equal(isEditionFlagOn("0"), false);

// Student edition: My Voice is closed, everything else stays open.
assert.equal(isSectionAvailable("voice", true), false);
assert.equal(isSectionAvailable("debug", true), false);
assert.equal(canAutoOpenVoiceSetup(true), false);
for (const id of ["general", "history", "models", "advanced", "about"]) {
  assert.equal(isSectionAvailable(id, true), true, id);
}

// Default build: nothing is hidden, the auto-open still works.
assert.equal(isSectionAvailable("voice", false), true);
assert.equal(isSectionAvailable("debug", false), true);
assert.equal(canAutoOpenVoiceSetup(false), true);

console.log("edition.test.ts: ok");
