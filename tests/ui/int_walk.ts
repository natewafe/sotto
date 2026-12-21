// The integrator's walk through the finished public build, with every
// feature merged: first run to Home, every sidebar page in light and dark,
// the Style card (Clean up, Prompt, Spoken Edits), the Dictionary page
// (add, Try it, export), the How to use page, About > Updates.
//
//   UX_RELEASE=... UX_RESOURCES=... UX_SANDBOX=... UX_PORT=...
//   bun tests/ui/int_walk.ts <seed folder> <shots folder>
//
// <seed folder> holds `huggingface/` (speech models) and `ai_cleanup/`
// (cleanup and Prompt models), copied into the sandbox's Data folder so
// nothing is downloaded. See harness.ts for the other settings.

import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
} from "node:fs";
import { join } from "node:path";
import {
  bodyText,
  cdp,
  check,
  click,
  failures,
  fakeTake,
  js,
  launch,
  note,
  prepareSandbox,
  quit,
  SANDBOX,
  setShotsDir,
  setTheme,
  shot,
  step,
  tallShot,
  waitText,
} from "./harness";

const [seed, shots] = process.argv.slice(2);
if (!seed || !shots)
  throw new Error("usage: bun tests/ui/int_walk.ts <seed> <shots>");
setShotsDir(shots);

const PAGES = [
  ["Home", "Ready"],
  ["Settings", "Talk key"],
  ["History", "History"],
  ["Dictionary", "Dictionary"],
  ["Speech models", "Standard"],
  ["Advanced", "Advanced"],
  ["How to use", "Taking words back"],
  ["About", "Updates"],
] as const;

const radio = (s: string) =>
  js<string>(
    `document.querySelector("[data-testid=style-${s}]")?.getAttribute("aria-checked") ?? ""`,
  );
const clickRadio = (s: string) =>
  js<boolean>(
    `(() => { const b = document.querySelector("[data-testid=style-${s}]"); if (!b || b.disabled) return false; b.click(); return true; })()`,
  );
const typeInto = (placeholder: string, value: string) =>
  js<boolean>(
    `(() => { const el = [...document.querySelectorAll('input, textarea')].find(i => (i.placeholder || '') === ${JSON.stringify(placeholder)}); if (!el) return false; const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, ${JSON.stringify(value)}); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`,
  );
const goTo = async (label: string) => {
  const ok = await js<boolean>(
    `(() => { const b = [...document.querySelectorAll('nav button, nav [role=button], nav a')].find(e => e.innerText.trim() === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`,
  );
  await Bun.sleep(700);
  return ok;
};

try {
  step("fresh sandbox, models seeded (no download)");
  prepareSandbox(true);
  const data = join(SANDBOX, "Data");
  mkdirSync(data, { recursive: true });
  for (const dir of ["huggingface", "ai_cleanup"])
    if (existsSync(join(seed, dir)))
      cpSync(join(seed, dir), join(data, dir), { recursive: true });
  note("seeded: " + readdirSync(data).join(", "));

  // CSP errors anywhere in the page are reported at the end.
  await launch();
  await cdp("Runtime.enable");
  await js(
    `window.__cspErrors = []; document.addEventListener('securitypolicyviolation', e => window.__cspErrors.push(e.violatedDirective + ' ' + e.blockedURI));`,
  );

  step("first run");
  check(await waitText("Talk instead of typing", 40_000), "Welcome screen");
  await shot("01-welcome");
  check(await click("Set me up"), "Set me up");
  const ready = await js<boolean>(`new Promise((resolve) => {
    const start = Date.now();
    const tick = () => {
      const b = [...document.querySelectorAll('button')].find((x) => /Try it/.test(x.innerText));
      if (b && !b.disabled) return resolve(true);
      if (Date.now() - start > 180000) return resolve(false);
      setTimeout(tick, 1000);
    };
    tick();
  })`);
  check(ready, "the seeded Standard model is found (Try it unlocks)");
  await shot("02-learn-key");
  check(await click("Try it"), "Try it");
  check(await waitText("Your turn", 15_000), "practice screen");
  await fakeTake(3.0, 0.6);
  check(await waitText("That worked", 8_000), "a quick take works");
  await shot("03-practice-worked");
  check(await click("Finish"), "Finish");
  check(await waitText("Ready", 20_000), "Home says Ready");
  await shot("04-home-first");
  await click("Got it");
  await js(
    `document.addEventListener('securitypolicyviolation', e => (window.__cspErrors ||= []).push(e.violatedDirective + ' ' + e.blockedURI));`,
  );

  for (const theme of ["dark", "light"] as const) {
    step(`every sidebar page opens (${theme})`);
    await setTheme(theme);
    for (const [label, expect] of PAGES) {
      const opened = await goTo(label);
      const ok = opened && (await waitText(expect, 8_000));
      check(ok, `${label} opens and shows "${expect}" (${theme})`);
      await tallShot(
        `10-${theme}-${label.toLowerCase().replace(/\s+/g, "-")}`,
        2400,
      );
    }
  }
  await setTheme("light");

  step("Settings: one AI control, Spoken Edits inside it");
  await goTo("Settings");
  const settings = await bodyText();
  check(
    !(await js<boolean>(
      `!!document.querySelector('input[aria-label="AI cleanup"]')`,
    )),
    "the old AI cleanup switch card is not shown in the public build",
  );
  check(/style/i.test(settings), "the Style card is on Settings");
  check(
    /Spoken Edits/.test(settings),
    "the Spoken Edits switch is on Settings",
  );
  check(
    !/Spoken Edits/.test(
      await (async () => {
        await goTo("Advanced");
        return bodyText();
      })(),
    ),
    "Spoken Edits is no longer duplicated on Advanced",
  );
  await goTo("Settings");

  step("Style: Clean up (model on disk, no ask)");
  check(await clickRadio("clean"), "choose Clean up");
  await Bun.sleep(2500);
  check((await radio("clean")) === "true", "Clean up is selected");
  check(
    !(await js<boolean>(
      `!!document.querySelector("[data-testid=style-download-ask]")`,
    )),
    "no download question (model already here)",
  );
  await tallShot("20-style-clean", 2000);

  step("Style: Prompt (model on disk)");
  check(await clickRadio("prompt"), "choose Prompt");
  await Bun.sleep(3000);
  check((await radio("prompt")) === "true", "Prompt is selected");
  check(
    /prompt mode/i.test(await bodyText()),
    "the 'say prompt mode' switch shows",
  );
  check(
    !/keeps every instruction/.test(await bodyText()),
    "the Prompt card promises nothing it cannot guarantee",
  );
  await tallShot("21-style-prompt", 2000);
  check(await clickRadio("clean"), "back to Clean up");
  await Bun.sleep(2500);

  step("Dictionary: add a word, Try it, export");
  await goTo("Dictionary");
  check(await typeInto("Claude", "Claude"), "type the word");
  check(
    await typeInto("clawed, claud, clod", "clawed, claud"),
    "type what it sounds like",
  );
  await Bun.sleep(300);
  check(
    await js<boolean>(
      `(() => { const b = [...document.querySelectorAll('button')].find(x => /^Add( word)?$/.test(x.innerText.trim()) && !x.disabled); if (!b) return false; b.click(); return true; })()`,
    ),
    "press Add",
  );
  await Bun.sleep(1000);
  // A risky everyday word asks for confirmation; confirm if it does.
  await js(
    `(() => { const b = [...document.querySelectorAll('button')].find(x => /Add anyway|Save anyway/.test(x.innerText)); if (b) b.click(); })()`,
  );
  await Bun.sleep(800);
  const tryBox = await js<string>(
    `(() => { const t = [...document.querySelectorAll('input, textarea')].find(i => i.placeholder && !['Claude','clawed, claud, clod'].includes(i.placeholder) && /\\s/.test(i.placeholder)); return t ? t.placeholder : ''; })()`,
  );
  note("Try it placeholder: " + tryBox);
  if (tryBox) {
    await typeInto(tryBox, "I asked clawed to help.");
    await Bun.sleep(700);
  }
  const tried = await js<string>(
    'document.querySelector("[data-testid=dictionary-try-result]")?.innerText ?? ""',
  );
  check(/Claude/.test(tried), `Try it fixes the spelling: ${tried}`);
  await tallShot("30-dictionary", 2200);
  // Export: the page builds a file in the page and downloads it. Send the
  // download into the sandbox, never the user's Downloads folder.
  await cdp("Page.setDownloadBehavior", {
    behavior: "allow",
    downloadPath: SANDBOX.replace(/\//g, "\\"),
  }).catch(() => note("Page.setDownloadBehavior not supported"));
  const exported = await click("Export");
  check(exported, "an Export button is there");
  await Bun.sleep(2000);
  note(
    "files in sandbox after export: " +
      readdirSync(SANDBOX)
        .filter((f) => /\.(txt|csv)$/i.test(f))
        .join(", "),
  );

  step("How to use: the four new sections");
  await goTo("How to use");
  const help = await bodyText();
  for (const s of [
    "Taking words back",
    "Dictionary: names spelled right",
    "Prompt mode: talk to an AI assistant",
    "Updates",
  ])
    check(help.includes(s), `help has "${s}"`);
  check(!/Handy/.test(help), "help never says Handy");
  await tallShot("40-help", 4200);

  step("About: Updates group");
  await goTo("About");
  const about = await bodyText();
  check(/Check for updates automatically/.test(about), "auto-check switch");
  // The version this build was made from (not a fixed number).
  const version = JSON.parse(
    readFileSync(join(import.meta.dir, "../../package.json"), "utf8"),
  ).version as string;
  check(about.includes(version), `About shows ${version}`);
  check(
    (about.match(/Checking only asks github\.com/g) ?? []).length === 1,
    "the update privacy note is printed once",
  );
  await tallShot("50-about", 2600);

  const csp = await js<string[]>("window.__cspErrors || []");
  check(csp.length === 0, `no CSP violations (${csp.join("; ")})`);
} catch (e) {
  console.log("ERROR", String(e));
  check(false, "the walk ran to the end");
} finally {
  await quit();
}
console.log(failures === 0 ? "\nALL PASSED" : `\n${failures} FAILED`);
process.exit(failures === 0 ? 0 : 1);
