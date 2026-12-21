// Walks the student edition's first run in an ISOLATED copy of the app.
//
//   bun tests/ui/student_first_run.ts <scenario> [--shots <folder>]
//
// Scenarios (run in this order; each keeps the sandbox's Data folder):
//   offline   fresh sandbox, bad download address: shows the failure screen
//   resume    same sandbox, normal address: Retry, real download, practice,
//             slow laptop, Light, Finish, landing page
//
// The copy lives in the sandbox folder (see harness.ts) with a `portable` marker,
// so everything it stores stays in its Data folder. Nothing is written to %APPDATA%.
// It talks to the app window over WebView2's debugging port (9333).

import {
  bodyText,
  check,
  click,
  fakeTake,
  finish,
  js,
  launch,
  note,
  prepareSandbox,
  quit,
  setShotsDir,
  shot,
  sidebarLabels,
  step,
  waitGone,
  waitText,
  SANDBOX,
} from "./harness";
import { cpSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const args = process.argv.slice(2);
const scenario = args[0];
// The one AI cleanup control in the public build: the Style card's "Clean up".
const CLEAN = 'document.querySelector("[data-testid=style-clean]")';
setShotsDir(
  args.includes("--shots") ? args[args.indexOf("--shots") + 1] : null,
);

// ---------------------------------------------------------------------------

async function offline() {
  step("OFFLINE: fresh sandbox, the download address is unreachable");
  prepareSandbox(true);
  const dead = "http://127.0.0.1:9";
  await launch({
    HTTPS_PROXY: dead,
    HTTP_PROXY: dead,
    ALL_PROXY: dead,
    https_proxy: dead,
    http_proxy: dead,
    NO_PROXY: "localhost,127.0.0.1",
  });
  check(
    await waitText("Talk instead of typing"),
    "screen 1 (Welcome) appears on a fresh install",
  );
  const text = await bodyText();
  check(/no account/i.test(text), "Welcome says there is no account / sign-in");
  check(
    !/sign in|log in|password|email/i.test(
      text.replace(/no account, no sign-in/i, ""),
    ),
    "Welcome asks for no sign-in, email or password",
  );
  check(text.includes("Standard"), "Welcome names the Standard model");
  check(
    text.includes("740 MB"),
    "Welcome says the real download size (740 MB)",
  );
  await shot("01-welcome");

  step("language side trip");
  check(
    await click("I speak another language"),
    "the language link opens the picker",
  );
  await Bun.sleep(600);
  await shot("02-other-language");
  check(await click("Continue"), "Continue from the picker returns");
  check(await waitText("Talk instead of typing"), "back on Welcome");

  step("Set me up (the download will fail)");
  check(
    await click("Set me up"),
    "Set me up is clickable once the model list loaded",
  );
  check(await waitText("shortcut", 15_000), "screen 2 (learn the key) appears");
  const failed = await waitText("The download stopped", 40_000);
  check(failed, "a failed download says so in plain words");
  const t2 = await bodyText();
  check(/Retry/i.test(t2), "Retry is offered");
  check(/Wi-Fi/i.test(t2), "the message tells them to check Wi-Fi");
  await shot("03-download-failed");
  await quit();
}

async function resume() {
  step("RESUME: normal address; the saved screen comes back");
  prepareSandbox(false);
  await launch();
  const back = await waitText("shortcut", 20_000);
  check(
    back,
    "after a restart the app is back on the learn-the-key screen (not Welcome)",
  );
  check(
    await waitText("The download stopped", 20_000),
    "the interrupted download is flagged",
  );
  await shot("04-after-restart");
  check(await click("Retry"), "Retry download is clickable");

  step("honest progress");
  const sawProgress = await waitText(" of ", 60_000);
  check(sawProgress, "progress shows megabytes done of total");
  await Bun.sleep(8_000);
  const prog = (await bodyText())
    .split("\n")
    .filter((l) => /\bof\b.*(MB|GB)/.test(l) || /Downloading/.test(l));
  note("progress lines: " + prog.join(" | "));
  check(
    prog.some((l) => /MB|GB/.test(l)),
    "progress text has sizes",
  );
  await shot("05-downloading");
  const continueDisabled = await js<boolean>(
    `!![...document.querySelectorAll('button')].find((b) => /Try it/.test(b.innerText) && b.disabled)`,
  );
  check(continueDisabled, "Continue stays locked while the model downloads");

  step("wait for the Standard model (real download)");
  const ready = await js<boolean>(`new Promise((resolve) => {
    const start = Date.now();
    const tick = () => {
      const b = [...document.querySelectorAll('button')].find((x) => /Try it/.test(x.innerText));
      if (b && !b.disabled) return resolve(true);
      if (Date.now() - start > 1500000) return resolve(false);
      setTimeout(tick, 1000);
    };
    tick();
  })`);
  check(ready, "Continue unlocks when the model is on disk");
  await shot("06-demo-ready");
  check(await click("Try it"), "Continue to the practice sentence");
  check(await waitText("Your turn", 15_000), "screen 3 (practice) appears");
  const p = await bodyText();
  check(
    p.includes("I can write a whole paragraph"),
    "the practice sentence is on screen",
  );
  check(
    /Your microphone/.test(p),
    "the practice screen has a live microphone meter",
  );
  check(
    await js<boolean>(
      `!!document.querySelector('[role=meter][aria-label="Your microphone"]')`,
    ),
    "the meter is a labelled meter for screen readers",
  );
  await shot("07-practice");
  step("practice: help appears if the key does nothing");
  check(
    await waitText("Nothing happens when you press the keys?", 25_000),
    "after 15 seconds of nothing, help says what to try",
  );
  check(
    /Choose different keys/.test(await bodyText()),
    "the help has a button to choose other keys",
  );
  await shot("07b-key-does-nothing");

  step("practice: a slow first take is not trusted");
  await fakeTake(6.2, 5.0);
  check(
    await waitText("That one was slow", 5_000),
    "a slow FIRST take asks to read it again, no Light offer yet",
  );
  check(
    !(await bodyText()).includes("Switch to Light"),
    "no Light offer after only the first (cold) take",
  );
  await shot("08-recheck");

  step("practice: a slow second take offers Light");
  await fakeTake(6.2, 4.0);
  check(
    await waitText("Switch to Light", 5_000),
    "second slow take offers Switch to Light",
  );
  check(
    await waitText("Keep Standard", 1_000),
    "Keep Standard sits next to it",
  );
  const finishLocked = await js<boolean>(
    `!![...document.querySelectorAll('button')].find((b) => /Skip|Finish/.test(b.innerText) && b.disabled)`,
  );
  check(finishLocked, "Finish/Skip is locked until they choose");
  await shot("09-slow-card");

  step("switch to Light (real 135 MB download)");
  check(await click("Switch to Light"), "Switch to Light clicks");
  await Bun.sleep(4_000);
  await shot("10-light-downloading");
  check(
    await waitText("Light is ready", 300_000),
    "Light finishes and the practice restarts on Light",
  );
  await shot("11-light-ready");
  const cur = await js<string>(
    `(async () => { const r = await window.__TAURI_INTERNALS__.invoke("get_current_model"); return JSON.stringify(r); })()`,
  ).catch(() => "?");
  note("current model after switch: " + cur);
  await fakeTake(6.2, 0.5);
  check(
    await waitText("That worked", 5_000),
    "a fast take on Light says it worked",
  );
  await shot("12-light-worked");

  step("Finish and the landing page");
  check(await click("Finish"), "Finish clicks");
  await landingChecks();
  await quit();
}

/** Everything after Finish: Home, Settings (AI cleanup switch), Models, Advanced, Help, About. */
async function landingChecks() {
  step("Home");
  check(
    await waitText("You're all set", 15_000),
    "the 'You're all set' card is on Home",
  );
  check(await waitText("Ready", 10_000), "Home says Ready");
  const home = await bodyText();
  check(
    /Click where you want to type\. Hold/.test(home) && /let go/.test(home),
    "Home says what to press, in words",
  );
  check(
    await js<boolean>(
      `!![...document.querySelectorAll('[role=img]')].find((k) => /ctrl/i.test(k.getAttribute('aria-label') || ''))`,
    ),
    "the talk key is shown as keys",
  );
  check(
    /small \^ arrow/.test(home),
    "the card says where the app lives (tray arrow)",
  );
  check(
    /Your last dictations/.test(home) && /Nothing yet/.test(home),
    "an empty history has a friendly message",
  );
  check(/Tip/.test(home), "Home has a tip");
  await shot("13-home");

  step("sidebar");
  const labels = await sidebarLabels();
  note("sidebar: " + labels.join(", "));
  check(!labels.some((l) => /voice/i.test(l)), "no My Voice in the sidebar");
  check(!labels.some((l) => /debug/i.test(l)), "no Debug in the sidebar");
  for (const want of [
    "Home",
    "Settings",
    "History",
    "Speech models",
    "Advanced",
    "How to use",
    "About",
  ])
    check(labels.includes(want), `the sidebar has ${want}`);
  // The Dictionary page shipped in 0.11.0, so the sidebar must show it.
  check(labels.includes("Dictionary"), "the sidebar has Dictionary");
  check(
    await js<boolean>(
      `document.querySelectorAll('nav button[data-section]').length >= 7 && !!document.querySelector('nav[aria-label] button[aria-current="page"]')`,
    ),
    "sidebar entries are real buttons and the open page is marked",
  );
  const landing = await bodyText();
  check(
    !/Update Checking Disabled/i.test(landing),
    "the footer does not say 'Update Checking Disabled'",
  );
  check(
    /Speech model:/.test(landing),
    "the footer says 'Speech model:' before the model name",
  );
  check(
    await js<boolean>(
      `!document.querySelector('svg[viewBox*="handy"], img[alt*="andy"]') && document.body.innerText.slice(0, 40).includes("Sotto")`,
    ),
    "sidebar shows 'Sotto' text, no Handy logo",
  );
  check(await click("Got it"), "the card closes with Got it");
  check(await waitGone("You're all set", 3_000), "the card is gone");

  step("Settings: plain words and the AI cleanup switch");
  check(await click("Settings"), "open Settings");
  check(await waitText("Talk key", 5_000), "the talk key is called 'Talk key'");
  await waitText("never leave", 8_000);
  const settings = await bodyText();
  check(
    /Hold or tap/.test(settings),
    "'Hold or tap' replaces 'Shortcut Behavior'",
  );
  check(
    !/Transcribe Shortcut|Shortcut Behavior|Input Channel/.test(settings),
    "no jargon labels on Settings",
  );
  check(
    /Start Sotto when I turn on my computer/.test(settings),
    "start-with-the-computer is on Settings",
  );
  check(/Light or dark/.test(settings), "light or dark is on Settings");
  check(
    /Languages I speak/.test(settings),
    "'Languages I speak' is on Settings",
  );
  check(
    /Throws? the recording away|throw the recording away/i.test(settings),
    "the cancel key explains itself without a hover",
  );
  await shot("14-settings");
  const cleanupCount = () =>
    js<number>(`document.querySelectorAll('[data-testid=style-clean]').length`);
  check(
    (await cleanupCount()) === 1,
    "exactly one AI cleanup control (the Style card)",
  );
  check(
    /Clean up/.test(settings) && /Nothing is sent anywhere/.test(settings),
    "plain explanation says the words never leave this computer",
  );
  check(
    await js<boolean>(`${CLEAN}?.getAttribute("aria-checked") !== "true"`),
    "AI cleanup is OFF by default",
  );
  await js(`${CLEAN}.click()`);
  check(
    await waitText("one-time download of 812 MB", 5_000),
    "turning it on asks before downloading, and says 812 MB",
  );
  const ask = await bodyText();
  check(
    /OpenWhispr Text Edit 0\.8B/.test(ask) &&
      /AGPL-3\.0/.test(ask) &&
      /non-commercial/.test(ask),
    "the question names OpenWhispr, the AGPL-3.0 licence and non-commercial use",
  );
  check(
    await js<boolean>(
      `[...document.querySelectorAll('button')].some((b)=>/Read the licence/.test(b.innerText))`,
    ),
    "a 'Read the licence' link is there",
  );
  check(
    await js<boolean>(`${CLEAN}?.getAttribute("aria-checked") !== "true"`),
    "it stays off until they agree",
  );
  check(
    !/Downloading the AI model/.test(await bodyText()),
    "nothing is downloading yet",
  );
  await shot("14b-cleanup-asks");
  check(await click("Cancel"), "Cancel on the question");
  await Bun.sleep(600);
  check(!/one-time download/.test(await bodyText()), "the question goes away");
  check(
    await js<boolean>(`${CLEAN}?.getAttribute("aria-checked") !== "true"`),
    "still off after Cancel",
  );

  step("debug shortcut is dead");
  await js(
    `document.dispatchEvent(new KeyboardEvent('keydown', { key: 'D', ctrlKey: true, shiftKey: true, bubbles: true }))`,
  );
  await Bun.sleep(800);
  check(
    !(await sidebarLabels()).some((l) => /debug/i.test(l)),
    "Ctrl+Shift+D does not open a Debug page",
  );

  step("Speech models lists only two");
  check(await click("Speech models"), "open Speech models");
  await Bun.sleep(1200);
  const models = await bodyText();
  note("Models page text: " + models.replace(/\n+/g, " | ").slice(0, 700));
  for (const banned of [
    "Whisper",
    "Qwen",
    "Unified",
    "Moonshine",
    "Canary",
    "Cohere",
    "SenseVoice",
  ]) {
    check(!models.includes(banned), `Models page does not list ${banned}`);
  }
  check(
    !models.includes("Parakeet"),
    "Models page uses plain names, not Parakeet catalog names",
  );
  check(
    /Standard/.test(models) && /Light/.test(models),
    "Models page lists Standard and Light",
  );
  check(
    /740 MB/.test(models) && /135 MB/.test(models),
    "Models page shows the real sizes (740 MB, 135 MB)",
  );
  await shot("15-models-page");

  step("Advanced");
  check(await click("Advanced"), "open Advanced");
  await Bun.sleep(800);
  const adv = await bodyText();
  check(!/post.?process/i.test(adv), "Advanced has no post-processing toggle");
  check(
    /Skip the quiet parts/.test(adv) && /Free up memory when idle/.test(adv),
    "Advanced uses plain labels",
  );
  check(
    !/Voice Activity Detection|Unload Model/.test(adv),
    "Advanced has no jargon labels",
  );
  await shot("16-advanced");

  step("How to use");
  check(await click("How to use"), "open How to use");
  await Bun.sleep(600);
  const help = await bodyText();
  check(
    /Your first dictation/.test(help) &&
      /Hold or tap/.test(help) &&
      /AI cleanup/.test(help),
    "the help page has the basics",
  );
  check(
    /If something does not work/.test(help) && /microphone/i.test(help),
    "the help page has the fixes",
  );
  check(
    await js<boolean>(`document.querySelectorAll('details').length >= 5`),
    "the fixes open and close",
  );
  check(await click("Report a problem"), "Report a problem is clickable");
  await shot("17-help");

  step("About");
  check(await click("About"), "open About");
  await Bun.sleep(600);
  const about = await bodyText();
  check(
    /Based on Handy by CJ Pais|based on Handy by CJ Pais/.test(about),
    "About credits Handy and CJ Pais",
  );
  check(
    /Licences/.test(about) && /Report a problem/.test(about),
    "About has Licences and Report a problem",
  );
  check(/v\d+\.\d+\.\d+/.test(about), "About shows the version");
  check(
    !/Send feedback|Email feedback|mailto/i.test(about),
    "no email feedback row",
  );
  await shot("18-about");

  step("no page says Handy except the credit");
  for (const label of [
    "Home",
    "Settings",
    "History",
    "Speech models",
    "Advanced",
    "How to use",
  ]) {
    await click(label);
    await Bun.sleep(500);
    const text = await bodyText();
    check(!/handy/i.test(text), `${label} never says Handy`);
  }

  step("keyboard: the sidebar can be reached and used");
  check(
    await js<boolean>(
      `(() => { const b = document.querySelector('nav button[data-section="help"]'); b.focus(); return document.activeElement === b; })()`,
    ),
    "a sidebar entry takes keyboard focus",
  );
}

/** Re-run only the landing checks against the sandbox as it is (first run already done). */
async function tail() {
  step("TAIL: landing checks on the finished sandbox");
  prepareSandbox(false);
  await launch();
  check(await waitText("Home", 30_000), "app opens on the main page");
  // The card was closed in an earlier run: show it again, as right after first-run setup.
  await js(`localStorage.setItem("sotto.allSetCard", "1"); location.reload()`);
  await Bun.sleep(3000);
  await landingChecks();
  await quit();
}

/** After a finished first run: the Models page and the sidebar. */
async function landing() {
  step("LANDING: Models page and sidebar on a finished sandbox");
  prepareSandbox(false);
  await launch();
  check(await waitText("Home", 30_000), "app opens on the main page");
  const labels = await sidebarLabels();
  note("sidebar: " + labels.join(", "));
  const brand = await js<string>(`document.body.innerText.slice(0, 80)`);
  check(
    await js<boolean>(
      `!document.querySelector('svg[viewBox*="handy"], img[alt*="andy"]')`,
    ),
    "no Handy logo image in the sidebar",
  );
  check(await click("Speech models"), "open Speech models");
  await Bun.sleep(1500);
  const models = await bodyText();
  note("Models page text: " + models.replace(/\n+/g, " | ").slice(0, 900));
  for (const banned of [
    "Whisper",
    "Qwen",
    "Unified",
    "Moonshine",
    "Canary",
    "Cohere",
    "SenseVoice",
    "Gemma",
  ]) {
    check(!models.includes(banned), `Models page does not list ${banned}`);
  }
  check(models.includes("Standard"), "Standard is listed");
  check(models.includes("Light"), "Light is listed");
  await shot("14-models-page");
  await quit();
}

/**
 * AI cleanup in the finished sandbox: no cloud way in, and with the model file
 * in the sandbox's own folder the switch turns on without asking again.
 */
async function cleanup() {
  step("CLEANUP: switch, no cloud, model already on disk");
  prepareSandbox(false);
  await launch();
  check(await waitText("Home", 30_000), "app opens on the main page");
  const labels = await sidebarLabels();
  note("sidebar: " + labels.join(", "));
  check(
    !labels.some((l) => /post.?process/i.test(l)),
    "no Post Process page in the sidebar",
  );
  const status = await js<string>(
    `window.__TAURI_INTERNALS__.invoke("get_ai_cleanup_status").then((r) => JSON.stringify(r))`,
  );
  note("status: " + status);
  const st = JSON.parse(status);
  check(
    st.runtime_available === true,
    "llama-server is inside the app (runtime_available)",
  );
  check(
    st.models.length === 1 && st.models[0].id === "openwhispr-text-edit-0.8b",
    "students are offered the OpenWhispr model only",
  );
  check(
    st.models[0].size_bytes === 811843616,
    "its size is the real 811,843,616 bytes",
  );
  check(
    st.active_model === "openwhispr-text-edit-0.8b" &&
      st.recommended_model === "openwhispr-text-edit-0.8b",
    "OpenWhispr is the pick",
  );
  check(st.enabled === false, "cleanup is off");
  const settings = await js<string>(
    `window.__TAURI_INTERNALS__.invoke("get_app_settings").then((r) => JSON.stringify(r))`,
  );
  const s = JSON.parse(settings);
  const providers = (s.post_process_providers ?? []).map((p: any) => p.id);
  note("providers: " + providers.join(","));
  check(
    providers.length === 1 && providers[0] === "local",
    "the only provider is 'This computer'",
  );
  check(
    await js<boolean>(
      `window.__TAURI_INTERNALS__.invoke("change_post_process_enabled_setting", { enabled: false }).then(() => true).catch(() => false)`,
    ),
    "commands still answer",
  );

  step("copy the model file into the sandbox's own folder (no re-download)");
  // A copy of the 812 MB cleanup model, so the test does not download it again.
  const SRC_MODEL = process.env.UX_CLEANUP_MODEL ?? "";
  if (!SRC_MODEL)
    throw new Error(
      "set UX_CLEANUP_MODEL to the openwhispr-text-edit-0.8b-v1-Q8_0.gguf file for this scenario",
    );
  const DEST_DIR = join(SANDBOX, "Data", "ai_cleanup");
  mkdirSync(DEST_DIR, { recursive: true });
  const dest = join(DEST_DIR, "openwhispr-text-edit-0.8b-v1-Q8_0.gguf");
  if (!existsSync(dest)) cpSync(SRC_MODEL, dest);
  check(existsSync(dest), "model file is in the sandbox folder");
  await js("location.reload()");
  await Bun.sleep(3000);
  await click("Settings");
  check(
    await waitText("AI cleanup", 10_000),
    "AI cleanup (the Style card) is on Settings",
  );
  await shot("17-cleanup-model-present");
  await js(`${CLEAN}.click()`);
  await Bun.sleep(2500);
  check(
    !/one-time download/.test(await bodyText()),
    "no download question: the model is already there",
  );
  check(
    await js<boolean>(`${CLEAN}?.getAttribute("aria-checked") === "true"`),
    "the switch is now ON",
  );
  check(
    /first cleanup after a break can take a few seconds/.test(await bodyText()),
    "with Clean up on, a plain note says the first cleanup after a break can take a few seconds",
  );
  const after = JSON.parse(
    await js<string>(
      `window.__TAURI_INTERNALS__.invoke("get_ai_cleanup_status").then((r) => JSON.stringify(r))`,
    ),
  );
  check(
    after.enabled === true && after.uses_local_model === true,
    "enabled, and on the local model",
  );
  const keys = JSON.parse(
    await js<string>(
      `window.__TAURI_INTERNALS__.invoke("get_app_settings").then((r) => JSON.stringify(r))`,
    ),
  );
  check(
    keys.post_process_provider_id === "local",
    "provider is 'This computer'",
  );
  await shot("18-cleanup-on");
  // Back to As spoken so the sandbox stays tidy.
  await js(`document.querySelector("[data-testid=style-spoken]").click()`);
  await Bun.sleep(1500);
  await quit();
}

try {
  if (scenario === "cleanup") await cleanup();
  else if (scenario === "tail") await tail();
  else if (scenario === "landing") await landing();
  else if (scenario === "offline") await offline();
  else if (scenario === "resume") await resume();
  else
    throw new Error(
      "usage: bun tests/ui/student_first_run.ts offline|resume|tail|landing|cleanup [--shots <folder>]",
    );
} catch (e) {
  check(false, "the test itself stopped: " + (e as Error).message);
  await quit();
  process.exitCode = 1;
}
finish();
