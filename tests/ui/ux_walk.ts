// Walks every screen of a FINISHED sandbox (first run already done) and saves a
// screenshot of each page and state. Used for the before/after pictures.
//
//   bun tests/ui/ux_walk.ts <shots folder>
//
// See harness.ts for the environment variables that choose the app copy.

import {
  bodyText,
  cdp,
  check,
  click,
  fakeTake,
  finish,
  js,
  launch,
  note,
  overlayShot,
  prepareSandbox,
  quit,
  setShotsDir,
  setTheme,
  shot,
  step,
  tallShot,
  waitText,
} from "./harness";

const shots = process.argv[2];
if (!shots) throw new Error("usage: bun tests/ui/ux_walk.ts <shots folder>");
setShotsDir(shots);

const emit = (event: string, payload: unknown) =>
  js(
    `window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: ${JSON.stringify(event)}, payload: ${JSON.stringify(payload)} })`,
  );

const raise = (
  code: string,
  source: string,
  level: string,
  detail: string | null = null,
) =>
  emit("notices-changed", {
    notices: [{ code, level, source, detail }],
    raised: { code, level, source, detail },
  });

try {
  step("launch the finished sandbox");
  prepareSandbox(false);
  await launch();
  check(await waitText("Ready", 40_000), "the main window opens");
  await js(`localStorage.setItem("sotto.allSetCard", "1"); location.reload()`);
  await Bun.sleep(2500);

  step("pages, dark");
  await setTheme("dark");
  await tallShot("19-home-dark");
  await click("Settings");
  await Bun.sleep(700);
  await tallShot("20-settings-dark");
  for (const [label, name] of [
    ["History", "21-history-dark"],
    ["Speech models", "22-models-dark"],
    ["Advanced", "23-advanced-dark"],
    ["About", "24-about-dark"],
    ["How to use", "25-help-dark"],
  ] as const) {
    if (await click(label)) {
      await Bun.sleep(900);
      await tallShot(name);
    } else note(`no sidebar entry called ${label}`);
  }

  step("pages, light");
  await setTheme("light");
  for (const [label, name] of [
    ["Home", "29-home-light"],
    ["Settings", "30-settings-light"],
    ["History", "31-history-light"],
    ["Speech models", "32-models-light"],
    ["How to use", "35-help-light"],
    ["Advanced", "33-advanced-light"],
    ["About", "34-about-light"],
  ] as const) {
    if (await click(label)) {
      await Bun.sleep(900);
      await tallShot(name);
    }
  }
  await setTheme("dark");

  step("small window");
  const small = { width: 720, height: 600 };
  await cdp("Emulation.setDeviceMetricsOverride", {
    ...small,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await click("Settings");
  await Bun.sleep(600);
  await shot("40-small-window");
  await cdp("Emulation.clearDeviceMetricsOverride");

  step("text size 200%");
  await js(`document.documentElement.style.fontSize = "32px"`);
  await Bun.sleep(500);
  await shot("41-big-text");
  await js(`document.documentElement.style.fontSize = ""`);

  step("notices");
  await click("Settings");
  for (const [code, source, level, detail, name] of [
    ["NoMicrophone", "dictation", "error", null, "50-notice-no-mic"],
    [
      "MicPermissionDenied",
      "dictation",
      "error",
      null,
      "51-notice-mic-blocked",
    ],
    ["NoModelSelected", "dictation", "error", null, "52-notice-no-model"],
    ["PasteFailed", "dictation", "error", null, "53-notice-paste-failed"],
    [
      "PasteBlockedElevated",
      "dictation",
      "warning",
      null,
      "54-notice-paste-admin",
    ],
    ["MicrophoneSilent", "dictation", "error", null, "55-notice-silent"],
    [
      "AiCleanupNotReady",
      "dictation",
      "warning",
      null,
      "56-notice-cleanup-starting",
    ],
    [
      "ModelLoadFailed",
      "model",
      "error",
      "model file is damaged",
      "57-notice-model-load",
    ],
  ] as const) {
    await raise(code, source, level, detail);
    await Bun.sleep(500);
    await shot(name);
  }
  await emit("notices-changed", { notices: [], raised: null });

  step("overlay");
  await overlayShot("60-overlay-listening", { state: "recording" });
  await overlayShot("61-overlay-working", { state: "transcribing" });
  await overlayShot("62-overlay-processing", { state: "processing" });

  step("keyboard only");
  const focusReport = await js<string[]>(`(async () => {
    const seen = [];
    document.body.focus();
    for (let i = 0; i < 40; i++) {
      const ev = new KeyboardEvent("keydown", { key: "Tab", bubbles: true });
      document.dispatchEvent(ev);
      seen.push(document.activeElement?.tagName + ":" + (document.activeElement?.getAttribute("aria-label") || (document.activeElement?.textContent || "").trim().slice(0, 24)));
    }
    return seen;
  })()`);
  note(
    "synthetic tab sequence (not authoritative): " +
      focusReport.slice(0, 8).join(" | "),
  );
  const sidebarFocusable = await js<number>(
    `[...document.querySelectorAll('div.cursor-pointer p.text-sm')].filter((p) => p.closest('button, a, [tabindex]')).length`,
  );
  note("sidebar entries that a keyboard can reach: " + sidebarFocusable);
  const bad = await js<string[]>(
    `[...document.querySelectorAll('button')].filter((b) => !b.innerText.trim() && !b.getAttribute('aria-label') && !b.getAttribute('aria-labelledby') && !b.title).map((b) => b.outerHTML.slice(0, 80))`,
  );
  note("buttons with no name for a screen reader: " + bad.length);
  for (const b of bad.slice(0, 8)) note("  " + b);
  const text = await bodyText();
  note(
    "words on the Settings page: " + text.replace(/\n+/g, " | ").slice(0, 600),
  );
  await fakeTake(1, 0.5);
  await quit();
} catch (e) {
  console.log("ERROR " + (e as Error).message);
  await quit();
}
finish();
