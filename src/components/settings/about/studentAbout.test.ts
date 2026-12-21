// Standalone assert check. Run with: bun run test:about
import assert from "node:assert";
import { readFileSync } from "node:fs";
import {
  CREDIT_TEXT,
  FEEDBACK_EMAIL,
  NOTICE_RESOURCE,
  feedbackHref,
} from "./StudentAbout";

// The credit names the upstream project, its author and the licence.
for (const part of ["Handy", "CJ Pais", "MIT", "Nathan"]) {
  assert.ok(CREDIT_TEXT.includes(part), `credit mentions ${part}`);
}

// No invented feedback address: empty until Nathan fills it in, else a real-looking one.
assert.ok(
  FEEDBACK_EMAIL === "" || /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(FEEDBACK_EMAIL),
);
assert.equal(feedbackHref("a@b.co"), "mailto:a@b.co?subject=Sotto%20feedback");

// The About page has no donate link and no link to Handy's GitHub except the credit.
const about = readFileSync(
  new URL("./AboutSettings.tsx", import.meta.url),
  "utf8",
);
assert.ok(!about.includes("donate"), "no donate link");
assert.ok(!about.includes("cjpais"), "no upstream link outside the credit");
assert.ok(about.includes("<StudentAbout />"), "the credit is always shown");

// The notice file shipped for the installer holds Handy's MIT text.
const notice = readFileSync(
  new URL("../../../../src-tauri/student/" + NOTICE_RESOURCE, import.meta.url),
  "utf8",
);
assert.ok(notice.includes("Copyright (c) 2025 CJ Pais"));
assert.ok(notice.includes("Permission is hereby granted"));

console.log("studentAbout.test.ts: ok");
