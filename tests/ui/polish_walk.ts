// Checks the wording and layout fixes of the "polish" pass in the real public
// build: the Language rows on Settings (no "Standard settings" group), the one
// place for words (Advanced points to the Dictionary), the Dictionary example,
// the first-run card, and what the two Export buttons write.
//
//   UX_RELEASE=... UX_RESOURCES=... UX_SANDBOX=... UX_PORT=...
//   bun tests/ui/polish_walk.ts <seed folder> <shots folder>
//
// <seed folder> holds `huggingface/` (speech models), copied into the
// sandbox's Data folder so nothing is downloaded. See harness.ts.

import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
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
  throw new Error("usage: bun tests/ui/polish_walk.ts <seed> <shots>");
setShotsDir(shots);

// A value written into the page's code: escaped so no character can end it early.
const lit = (v: unknown): string =>
  JSON.stringify(v).replace(
    /[<>\u2028\u2029]/g,
    (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"),
  );
const typeInto = (placeholder: string, value: string) =>
  js<boolean>(
    `(() => { const el = [...document.querySelectorAll('input, textarea')].find(i => (i.placeholder || '') === ${lit(placeholder)}); if (!el) return false; const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, ${lit(value)}); el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`,
  );
const goTo = async (label: string) => {
  const ok = await js<boolean>(
    `(() => { const b = [...document.querySelectorAll('nav button, nav [role=button], nav a')].find(e => e.innerText.trim() === ${lit(label)}); if (!b) return false; b.click(); return true; })()`,
  );
  await Bun.sleep(700);
  return ok;
};
const pressButton = (pattern: RegExp) =>
  js<boolean>(
    `(() => { const b = [...document.querySelectorAll('button')].find(x => new RegExp(${lit(pattern.source)}).test(x.innerText.trim()) && !x.disabled); if (!b) return false; b.click(); return true; })()`,
  );
/** Section titles on the page in order, and the rows under each. */
const sections = () =>
  js<{ title: string; text: string }[]>(
    `[...document.querySelectorAll('h2')].map(h => ({ title: h.innerText.trim(), text: (h.closest('.space-y-2')?.innerText ?? '') }))`,
  );

try {
  step("fresh sandbox, speech model seeded (no download)");
  prepareSandbox(true);
  const data = join(SANDBOX, "Data");
  mkdirSync(data, { recursive: true });
  for (const dir of ["huggingface"])
    if (existsSync(join(seed, dir)))
      cpSync(join(seed, dir), join(data, dir), { recursive: true });
  note("seeded: " + readdirSync(data).join(", "));
  await launch();
  await cdp("Runtime.enable");

  step("first run to the Home card");
  check(await waitText("Talk instead of typing", 40_000), "Welcome screen");
  const welcome = await bodyText();
  check(!/laptop/i.test(welcome), "setup says computer, not laptop");
  await shot("01-welcome");
  check(await click("Set me up"), "Set me up");
  await js(`new Promise((resolve) => {
    const start = Date.now();
    const tick = () => {
      const b = [...document.querySelectorAll('button')].find((x) => /Try it/.test(x.innerText));
      if (b && !b.disabled) return resolve(true);
      if (Date.now() - start > 180000) return resolve(false);
      setTimeout(tick, 1000);
    };
    tick();
  })`);
  check(await click("Try it"), "Try it");
  check(await waitText("Your turn", 15_000), "practice screen");
  await shot("03-practice");
  await fakeTake(3.0, 0.6);
  check(await waitText("That worked", 8_000), "a quick take works");
  check(await click("Finish"), "Finish");
  check(await waitText("Ready", 20_000), "Home says Ready");
  const home = await bodyText();
  check(
    /next to the clock, bottom right/.test(home),
    "first-run card says where the icon is: next to the clock, bottom right",
  );
  check(/small \^ arrow/.test(home), "...and where to look if it is hidden");
  check(!/lives by the clock/.test(home), 'no "lives by the clock" any more');
  await shot("04-home-first-run");
  await click("Got it");

  for (const theme of ["dark", "light"] as const) {
    step(`Settings (${theme})`);
    await setTheme(theme);
    await goTo("Settings");
    check(await waitText("Talk key", 8_000), "Settings opens");
    const text = await bodyText();
    check(
      !/standard settings/i.test(text),
      'no section called "Standard settings"',
    );
    const secs = await sections();
    note("sections: " + secs.map((s) => s.title).join(" | "));
    const lang = secs.find((s) => /^language$/i.test(s.title));
    check(!!lang, "there is a Language section");
    check(
      !!lang &&
        /Languages I speak/.test(lang.text) &&
        /Language to listen for/.test(lang.text),
      "the Language section holds both language rows",
    );
    check(!!lang && /Auto/.test(lang.text), "the picker still shows Auto");
    check(
      /follows the choice in your computer/.test(text),
      "microphone help no longer says Windows",
    );
    await shot(`10-${theme}-settings`);
    await tallShot(`11-${theme}-settings-tall`, 1900);
  }
  await setTheme("dark");

  step("Advanced: one place for words");
  await goTo("Advanced");
  check(await waitText("Names and special words", 8_000), "Advanced opens");
  let adv = await bodyText();
  check(/Open Dictionary/.test(adv), 'the row has an "Open Dictionary" button');
  check(!/Add a word/.test(adv), "no second place to type words");
  check(/next to the clock/.test(adv), "Advanced says next to the clock");
  // A word saved in the older list is still listed (and still works).
  await js(
    `window.__TAURI_INTERNALS__.invoke("update_custom_words", { words: ["Siobhan"] })`,
  );
  // The page reads settings when it loads, so load it again.
  await js("location.reload()");
  await Bun.sleep(2500);
  await waitText("Home", 15_000);
  await goTo("Advanced");
  await waitText("Names and special words", 8_000);
  await Bun.sleep(500);
  adv = await bodyText();
  check(/Siobhan/.test(adv), "a word from the older list is still shown");
  check(/older list/i.test(adv), "...with a line that says what it is");
  await tallShot("20-advanced-with-old-word", 1500);
  check(await pressButton(/^Siobhan/), "an old word can be removed");
  await Bun.sleep(500);
  check(!/Siobhan/.test(await bodyText()), "...and it is gone");
  check(await pressButton(/^Open Dictionary$/), "press Open Dictionary");
  check(
    await waitText("Spell my words my way", 8_000),
    "the Dictionary page opens",
  );

  step("Dictionary: the example cannot teach a mistake");
  const placeholders = await js<string[]>(
    `[...document.querySelectorAll('input')].map(i => i.placeholder)`,
  );
  note("placeholders: " + placeholders.join(" | "));
  check(
    placeholders.includes("clawed, claud, clod"),
    'the "Sounds like" example is "clawed, claud, clod"',
  );
  check(
    !placeholders.some((p) => /cloud/i.test(p)),
    "no example uses the word cloud",
  );
  const how = await bodyText();
  check(
    /Claude Code, sounds like “?"?cloud code/.test(how) ||
      /cloud code/.test(how),
    "How it works still agrees (cloud code belongs to Claude Code)",
  );
  check(await typeInto("Claude", "Claude"), "type the word");
  check(
    await typeInto("clawed, claud, clod", "clawed, claud"),
    "type what it sounds like",
  );
  await Bun.sleep(300);
  check(await pressButton(/^Add( word)?$/), "press Add");
  await Bun.sleep(1000);
  await js(
    `(() => { const b = [...document.querySelectorAll('button')].find(x => /Add anyway|Save anyway/.test(x.innerText)); if (b) b.click(); })()`,
  );
  await Bun.sleep(600);
  // Claude Code as its own entry
  check(await typeInto("Claude", "Claude Code"), "type a second word");
  check(
    await typeInto("clawed, claud, clod", "cloud code"),
    "...heard as cloud code",
  );
  await Bun.sleep(300);
  check(await pressButton(/^Add( word)?$/), "press Add again");
  await Bun.sleep(1000);
  await js(
    `(() => { const b = [...document.querySelectorAll('button')].find(x => /Add anyway|Save anyway/.test(x.innerText)); if (b) b.click(); })()`,
  );
  await Bun.sleep(600);
  const tryBox = await js<string>(
    `(() => { const t = [...document.querySelectorAll('input, textarea')].find(i => /Type something/.test(i.placeholder || '')); return t ? t.placeholder : ''; })()`,
  );
  check(!!tryBox, "the Try it box is there");
  await typeInto(tryBox, "open cloud code and ask clawed");
  await Bun.sleep(700);
  const tried = await js<string>(
    'document.querySelector("[data-testid=dictionary-try-result]")?.innerText ?? ""',
  );
  note("Try it: " + tried);
  check(
    /open Claude Code and ask Claude/.test(tried),
    '"open cloud code" becomes "open Claude Code", not "open Claude"',
  );
  await tallShot("30-dictionary", 1700);

  step("Dictionary: Export writes correct files");
  await cdp("Page.setDownloadBehavior", {
    behavior: "allow",
    downloadPath: SANDBOX.replace(/\//g, "\\"),
  }).catch(() => note("Page.setDownloadBehavior not supported"));
  check(await pressButton(/^Export as text$/), "press Export as text");
  await Bun.sleep(1500);
  check(await pressButton(/^Export as CSV$/), "press Export as CSV");
  await Bun.sleep(1500);
  const files = readdirSync(SANDBOX).filter((f) => /\.(txt|csv)$/i.test(f));
  note("files after export: " + files.join(", "));
  const txt = join(SANDBOX, "sotto-dictionary.txt");
  const csv = join(SANDBOX, "sotto-dictionary.csv");
  check(existsSync(txt), "sotto-dictionary.txt was written");
  check(existsSync(csv), "sotto-dictionary.csv was written");
  if (existsSync(txt)) {
    const body = readFileSync(txt, "utf8");
    note("TXT:\n" + body);
    check(
      body ===
        "# Sotto dictionary: right spelling <- sounds like, sounds like\nClaude <- clawed, claud\nClaude Code <- cloud code\n",
      "the text file has the header and one line per word",
    );
  }
  if (existsSync(csv)) {
    const body = readFileSync(csv, "utf8");
    note("CSV:\n" + body);
    check(
      body ===
        "word,sounds_like\nClaude,clawed;claud\nClaude Code,cloud code\n",
      "the CSV file has the header and one row per word",
    );
  }

  step("the other pages, light and dark, at the window's smallest size");
  // 720x600 is the window's minimum size, so the plain shots are the smallest case.
  for (const theme of ["dark", "light"] as const) {
    await setTheme(theme);
    for (const page of [
      "Home",
      "History",
      "Dictionary",
      "Speech models",
      "Advanced",
      "How to use",
      "About",
    ]) {
      await goTo(page);
      await Bun.sleep(500);
      const slug = page.toLowerCase().replace(/\s+/g, "-");
      await shot(`40-${theme}-${slug}-small`);
      await tallShot(`41-${theme}-${slug}-tall`, 1900);
    }
  }
  await setTheme("dark");
  await goTo("Speech models");
  const models = await bodyText();
  check(
    (await js<string>("document.querySelector('h1')?.innerText ?? ''")) ===
      "Speech models",
    "the models page is titled Speech models",
  );
  check(!/laptop/i.test(models), "model descriptions say computers");
  await goTo("How to use");
  const help = await bodyText();
  check(
    /next to the clock, bottom right/.test(help),
    "How to use says where the icon is",
  );
  check(
    !/by the clock/.test(help),
    "no old 'by the clock' wording left on Help",
  );

  note("done");
} catch (e) {
  console.log("FAIL  script error: " + (e as Error).message);
  process.exitCode = 1;
} finally {
  await quit().catch(() => {});
}
console.log(failures === 0 ? "\nALL PASSED" : `\n${failures} FAILED`);
process.exit(failures === 0 && !process.exitCode ? 0 : 1);
