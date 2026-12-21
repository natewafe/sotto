// Standalone assert check. Run with: bun run test:about
import assert from "node:assert";
import { readFileSync } from "node:fs";
import {
  CREDIT_TEXT,
  ISSUES_URL,
  NOTICE_RESOURCE,
  PROJECT_URL,
  UPSTREAM_URL,
} from "./StudentAbout";

// The credit names the upstream project, its author and the licence.
for (const part of ["Handy", "CJ Pais", "MIT"]) {
  assert.ok(CREDIT_TEXT.includes(part), `credit mentions ${part}`);
}
assert.equal(UPSTREAM_URL, "https://github.com/cjpais/Handy");

// "Report a problem" opens a new GitHub issue, and nothing asks for an email.
assert.equal(ISSUES_URL, "https://github.com/natewafe/sotto/issues/new");
assert.equal(PROJECT_URL, "https://github.com/natewafe/sotto");
const source = readFileSync(
  new URL("./StudentAbout.tsx", import.meta.url),
  "utf8",
);
assert.ok(!source.includes("mailto:"), "no email link");
assert.ok(!source.includes("FEEDBACK_EMAIL"), "the feedback email is gone");

// The About page has no donate link and no link to Handy's GitHub except the credit.
const about = readFileSync(
  new URL("./AboutSettings.tsx", import.meta.url),
  "utf8",
);
assert.ok(!about.includes("donate"), "no donate link");
assert.ok(!about.includes("cjpais"), "no upstream link outside the credit");
assert.ok(about.includes("<StudentAbout />"), "the credit is always shown");
// It still shows the version.
assert.ok(
  about.includes("settings.about.version.title"),
  "the version is shown",
);

// The notice file shipped for the installer holds Handy's MIT text.
const notice = readFileSync(
  new URL("../../../../src-tauri/student/" + NOTICE_RESOURCE, import.meta.url),
  "utf8",
);
assert.ok(notice.includes("Copyright (c) 2025 CJ Pais"));
assert.ok(notice.includes("Permission is hereby granted"));

console.log("studentAbout.test.ts: ok");
