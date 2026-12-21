// Guards the plain-words rules for the English text people read.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { TIP_KEYS } from "./tips";

const en = JSON.parse(
  readFileSync(
    new URL("../i18n/locales/en/translation.json", import.meta.url),
    "utf8",
  ),
);

const walk = (o: unknown, path = ""): [string, string][] =>
  typeof o === "string"
    ? [[path, o]]
    : o && typeof o === "object"
      ? Object.entries(o).flatMap(([k, v]) =>
          walk(v, path ? `${path}.${k}` : k),
        )
      : [];
const all = walk(en);

// The old name never comes back in text people read (an environment variable name is not text).
for (const [path, text] of all) {
  if (text.includes("HANDY_")) continue;
  // The credit and licence lines must name Handy: the MIT licence requires it.
  if (path.startsWith("about.")) continue;
  assert.ok(!/handy/i.test(text), `"${path}" still says Handy: ${text}`);
}

// The jargon that confused first-time users is gone from labels.
const jargon = [
  "Transcribe Shortcut",
  "Shortcut Behavior",
  "Voice Activity Detection",
  "Long Audio Chunking",
  "Unload Model",
  "Input Channel",
  "Append Trailing Space",
  "Clipboard Handling",
];
for (const [path, text] of all) {
  if (
    path.startsWith("settings.debug.") &&
    !/muteWhileRecording|appendTrailing|historyLimit|recordingRetention/.test(
      path,
    )
  )
    continue;
  for (const word of jargon)
    assert.ok(
      !text.includes(word),
      `"${path}" still uses the jargon "${word}"`,
    );
}

// The talk key has its plain name everywhere it is introduced.
assert.equal(en.settings.general.shortcut.bindings.transcribe.name, "Talk key");
assert.equal(en.settings.general.shortcutActivation.title, "Hold or tap");

// Every tip on Home exists, and so does every sidebar label and every help fix.
for (const key of TIP_KEYS) assert.ok(en.home.tips[key], `tip ${key} has text`);
const sidebar = readFileSync(
  new URL("../components/Sidebar.tsx", import.meta.url),
  "utf8",
);
for (const [, key] of sidebar.matchAll(/labelKey: "sidebar\.(\w+)"/g))
  assert.ok(en.sidebar[key], `sidebar label ${key} has text`);
const help = readFileSync(
  new URL("../components/help/HelpPage.tsx", import.meta.url),
  "utf8",
);
const fixes = /const FIXES = \[([^\]]+)\]/
  .exec(help)![1]
  .match(/"(\w+)"/g)!
  .map((s) => s.replace(/"/g, ""));
assert.ok(fixes.length >= 5, "the help page covers the common failures");
for (const key of fixes) {
  assert.ok(
    en.help.fix[key].q && en.help.fix[key].a,
    `help fix ${key} has a question and an answer`,
  );
}

// Every error that stops a dictation says what to do next (an action word or a place to go).
const mustSayWhatNext = [
  "errors.noInputDevice",
  "errors.microphoneSilent",
  "errors.micPermissionDenied.windows",
  "errors.modelLoadFailed",
  "errors.noModelSelected",
  "errors.pasteFailed",
  "errors.pasteBlockedElevated",
  "errors.shortcutInUse",
];
const get = (p: string) =>
  p.split(".").reduce((o: any, k) => o[k], en) as string;
for (const path of mustSayWhatNext)
  assert.ok(
    /\b(open|plug|check|choose|try|press|turn)\b/i.test(get(path)),
    `${path} says what to do next`,
  );

// The tray has its How to use entry.
assert.equal(en.tray.howToUse, "How to use Sotto");

// Ages 13 and up: no sentence in the help page is a wall of words.
for (const [path, text] of walk(en.help).map(
  ([p, t]) => ["help." + p, t] as [string, string],
))
  assert.ok(text.split(/\s+/).length <= 60, `${path} is over 60 words`);

// Dictionary: the "sounds like" example must not teach a mistake. "cloud code"
// as a Claude form turned "open cloud code" into "open Claude" (it is Claude Code).
assert.ok(
  !/cloud/i.test(en.dictionary.formsPlaceholder),
  "the sounds-like example must not use cloud",
);
assert.equal(en.dictionary.formsPlaceholder, "clawed, claud, clod");

// One obvious place to add words: the Advanced row only points to the Dictionary.
assert.equal(en.settings.advanced.customWords.open, "Open Dictionary");
assert.ok(
  !("placeholder" in en.settings.advanced.customWords),
  "the old list has no add box any more",
);

// No settings section is called "Standard settings" (the speech model's name).
assert.ok(!("modelSettings" in en.settings), "no model-named settings group");
for (const [path, text] of all)
  assert.ok(
    !/standard settings/i.test(text),
    `"${path}" says Standard settings`,
  );

// Words that are only right on one computer: each string must be right on a Mac too.
// "laptop" is fine only for a drawing alt text, the speed test machine and the
// closed-lid microphone (Mac laptops only); "Windows" only where the text says
// it is for Windows; "Ctrl" only on Windows-only option labels; "the clock" needs
// a Mac wording (key + "_mac") that says the menu bar.
const laptopOk = /screenLabel|speedNote|clamshell|fix\.noMic/;
const windowsOk =
  /on Windows|Windows asks|Windows Settings|Windows is blocking|Windows does not|macOS and Windows/;
for (const [path, text] of all) {
  // Developer-only switches (debug) are not shown in the public build.
  if (path.startsWith("settings.debug.")) continue;
  if (/laptop/i.test(text))
    assert.ok(laptopOk.test(path), `"${path}" says laptop: ${text}`);
  if (/\bWindows\b/.test(text))
    assert.ok(windowsOk.test(text), `"${path}" talks about Windows: ${text}`);
  if (/Ctrl/.test(text))
    assert.ok(
      /autoSubmit\.options|pasteMethod\.options/.test(path),
      `"${path}" says Ctrl: ${text}`,
    );
  if (/\bclock\b/i.test(text)) {
    assert.ok(
      !path.endsWith("_mac"),
      `"${path}" is for the Mac but says clock`,
    );
    const hasMac = get(path.replace(/(\.[^.]+)$/, "$1_mac")) !== undefined;
    // Shown on Windows and Linux only (the Mac has its own text, or the row is hidden).
    const winOnly =
      /showTrayIcon\.description$|startHidden\.needsTray$|subTray$/;
    assert.ok(
      hasMac || winOnly.test(path),
      `"${path}" says clock but has no Mac wording`,
    );
  }
}

console.log("uxStrings: ok");
