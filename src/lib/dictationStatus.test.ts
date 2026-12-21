import assert from "node:assert/strict";
import { nextPhase } from "./dictationStatus";

// Pressing the key starts listening, in either way of using it.
assert.equal(
  nextPhase("ready", { kind: "recording", phase: "started" }),
  "listening",
);
assert.equal(
  nextPhase("ready", { kind: "recording", phase: "locked" }),
  "listening",
);
// Letting go means Sotto is turning the sound into words.
assert.equal(
  nextPhase("listening", { kind: "recording", phase: "stopped" }),
  "working",
);
// Cancel throws the recording away.
assert.equal(
  nextPhase("listening", { kind: "recording", phase: "cancelled" }),
  "ready",
);
// A finished dictation always ends at ready, even after a failure.
assert.equal(nextPhase("working", { kind: "complete" }), "ready");
assert.equal(nextPhase("listening", { kind: "complete" }), "ready");
// A phase the app adds later is treated as work, never as "ready".
assert.equal(
  nextPhase("ready", { kind: "recording", phase: "something-new" }),
  "working",
);

console.log("dictationStatus: ok");
