// After a dependency upgrade (SQLite, Tauri, updater): reopen a sandbox that
// has already been through first run, with the history.db written by the
// v0.11.0 code, and check that History reads it and that "Check now" reaches
// the real GitHub update endpoint.
//
//   UX_RELEASE=... UX_RESOURCES=... UX_SANDBOX=... UX_PORT=...
//   bun tests/ui/deps_walk.ts <shots folder>
//
// Run it after int_walk.ts on the same sandbox (it does not reset it).

import { copyFileSync } from "node:fs";
import { join } from "node:path";
import {
  bodyText,
  check,
  click,
  failures,
  js,
  launch,
  prepareSandbox,
  quit,
  SANDBOX,
  setShotsDir,
  shot,
  step,
  waitText,
} from "./harness";

const [shots] = process.argv.slice(2);
if (!shots) throw new Error("usage: bun tests/ui/deps_walk.ts <shots>");
setShotsDir(shots);

const goTo = async (label: string) => {
  const ok = await js<boolean>(
    `(() => { const b = [...document.querySelectorAll('nav button, nav [role=button], nav a')].find(e => e.innerText.trim() === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`,
  );
  await Bun.sleep(700);
  return ok;
};

try {
  step("history.db from v0.11.0 in place, app reopened");
  prepareSandbox(false);
  copyFileSync(
    join(import.meta.dir, "../../src-tauri/tests/fixtures/history-v0.11.0.db"),
    join(SANDBOX, "Data/history.db"),
  );
  await launch();
  check(await waitText("Ready", 40_000), "Home says Ready");

  step("History reads the old database");
  check(await goTo("History"), "History opens");
  const history = await bodyText();
  check(
    /hello from version 0\.11\.0/.test(history),
    "the plain entry from v0.11.0 is listed",
  );
  check(/saved one/i.test(history), "the saved entry from v0.11.0 is listed");
  await shot("10-history-old-db");

  step("About: Check now against the real endpoint");
  check(await goTo("About"), "About opens");
  check(await click("Check now"), "Check now");
  const answered = await waitText(
    /You have the latest version\.|Sotto [\d.]+ is ready|couldn.t|failed/i,
    30_000,
  );
  const about = await bodyText();
  const line =
    about.match(/You have the latest version\.|Sotto [\d.]+ is ready/)?.[0] ??
    "(no answer)";
  check(answered && line !== "(no answer)", `update check answers: ${line}`);
  check(!/couldn.t|failed|error/i.test(line), "no update error");
  await shot("20-about-update-check");
} catch (e) {
  console.log("ERROR", String(e));
  check(false, "the walk ran to the end");
} finally {
  await quit();
}
console.log(failures === 0 ? "\nALL PASSED" : `\n${failures} FAILED`);
process.exit(failures === 0 ? 0 : 1);
