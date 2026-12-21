import assert from "node:assert/strict";
import { entryHasAudio, historyText } from "./historyText";

const raw = "um so the the meeting is at three";
const cleaned = "The meeting is at 3.";

// AI cleanup ran: History shows and copies what was pasted, not the raw words.
assert.equal(
  historyText({ transcription_text: raw, post_processed_text: cleaned }),
  cleaned,
);

// Cleanup off, or it failed: the raw transcript is all there is.
assert.equal(
  historyText({ transcription_text: raw, post_processed_text: null }),
  raw,
);

// A blank cleanup reply never hides the transcript.
assert.equal(
  historyText({ transcription_text: raw, post_processed_text: "  " }),
  raw,
);

// Student edition: only an entry with no text (failed, cancelled) has audio.
assert.equal(entryHasAudio({ transcription_text: "" }, true), true);
assert.equal(entryHasAudio({ transcription_text: "  " }, true), true);
assert.equal(entryHasAudio({ transcription_text: raw }, true), false);
// Default build: every entry has its audio.
assert.equal(entryHasAudio({ transcription_text: raw }, false), true);

console.log("historyText: all assertions passed");
