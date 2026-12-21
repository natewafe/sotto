import assert from "node:assert/strict";
import { NAVIGATE_EVENT, sectionFromEvent } from "./navigation";

assert.equal(NAVIGATE_EVENT, "sotto:navigate");
// A page name comes through.
assert.equal(
  sectionFromEvent(new CustomEvent("x", { detail: "help" })),
  "help",
);
// Anything else is ignored, never a crash.
assert.equal(sectionFromEvent(new CustomEvent("x", { detail: "" })), null);
assert.equal(sectionFromEvent(new CustomEvent("x", { detail: 42 })), null);
assert.equal(sectionFromEvent(new CustomEvent("x")), null);

console.log("navigation: ok");
