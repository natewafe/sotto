// Brings every locale file in line with English: same keys, same order.
// - A key the locale already translates keeps its translation.
// - A key it lacks gets the English text as a placeholder.
// - A key English no longer has is dropped.
// - "Handy" in a translation becomes "Sotto", except where the English text
//   itself names Handy (the credit line).
//
// Run: bun scripts/sync-translations.ts   (then `bun run check:translations`)

import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LOCALES_DIR = path.join(__dirname, "..", "src", "i18n", "locales");

type Json = string | number | boolean | null | Json[] | { [k: string]: Json };
type Obj = { [k: string]: Json };

const isObj = (v: unknown): v is Obj =>
  typeof v === "object" && v !== null && !Array.isArray(v);

const read = (lang: string): Obj =>
  JSON.parse(
    fs.readFileSync(path.join(LOCALES_DIR, lang, "translation.json"), "utf8"),
  ) as Obj;

let added = 0;
let dropped = 0;
let rebranded = 0;

function countLeaves(v: Json | undefined): number {
  if (v === undefined) return 0;
  if (!isObj(v)) return 1;
  return Object.values(v).reduce<number>((n, c) => n + countLeaves(c), 0);
}

function sync(en: Obj, local: Obj | undefined): Obj {
  const out: Obj = {};
  for (const [key, enValue] of Object.entries(en)) {
    const value = local?.[key];
    if (isObj(enValue)) {
      out[key] = sync(enValue, isObj(value) ? value : undefined);
      continue;
    }
    if (
      value === undefined ||
      isObj(value) ||
      typeof value !== typeof enValue
    ) {
      out[key] = enValue;
      added++;
      continue;
    }
    if (
      typeof value === "string" &&
      typeof enValue === "string" &&
      value.includes("Handy") &&
      !enValue.includes("Handy")
    ) {
      out[key] = value.replace(/Handy/g, "Sotto");
      rebranded++;
      continue;
    }
    out[key] = value;
  }
  for (const [key, value] of Object.entries(local ?? {})) {
    if (!(key in en)) dropped += countLeaves(value);
  }
  return out;
}

const en = read("en");
const langs = fs
  .readdirSync(LOCALES_DIR, { withFileTypes: true })
  .filter((d) => d.isDirectory() && d.name !== "en")
  .map((d) => d.name)
  .sort();

for (const lang of langs) {
  const file = path.join(LOCALES_DIR, lang, "translation.json");
  const before = { added, dropped, rebranded };
  const synced = sync(en, read(lang));
  fs.writeFileSync(file, JSON.stringify(synced, null, 2) + "\n", "utf8");
  console.log(
    `${lang}: +${added - before.added} English placeholders, -${dropped - before.dropped} old keys, ${rebranded - before.rebranded} rebranded`,
  );
}
console.log(
  `\n${langs.length} locales: ${added} placeholders, ${dropped} dropped, ${rebranded} rebranded`,
);
