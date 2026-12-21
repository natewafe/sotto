// Standalone assert check. Run with:
//   bun src/lib/studentModels.test.ts
import assert from "node:assert";
import {
  filterModelsForEdition,
  LIGHT_MODEL_REPO,
  presentModelForEdition,
  STANDARD_MODEL_REPO,
} from "./studentModels";

interface Fake {
  id: string;
  repo: string | null;
}
const repoOf = (m: Fake) => m.repo;
const all: Fake[] = [
  { id: "std", repo: STANDARD_MODEL_REPO },
  { id: "light", repo: LIGHT_MODEL_REPO },
  { id: "unified", repo: "handy-computer/parakeet-unified-en-0.6b-gguf" },
  { id: "qwen", repo: "handy-computer/qwen3-asr-1.7b-gguf" },
  { id: "whisper", repo: "handy-computer/whisper-small-gguf" },
  { id: "custom", repo: null },
];

// Student edition: exactly Standard and Light, in the original order.
assert.deepEqual(
  filterModelsForEdition(all, repoOf, true).map((m) => m.id),
  ["std", "light"],
);

// Plain names and real decimal sizes for students; untouched otherwise.
const fake = { name: "Parakeet TDT 0.6B v3", description: "x", size_mb: 705 };
const std = presentModelForEdition(fake, STANDARD_MODEL_REPO, true);
assert.equal(std.name, "Standard");
assert.equal(Math.round(std.size_mb), 740);
const light = presentModelForEdition(fake, LIGHT_MODEL_REPO, true);
assert.equal(light.name, "Light");
assert.equal(Math.round(light.size_mb), 135);
assert.equal(presentModelForEdition(fake, STANDARD_MODEL_REPO, false), fake);
assert.equal(presentModelForEdition(fake, "other/repo", true), fake);

// Default build: nothing is removed.
assert.equal(filterModelsForEdition(all, repoOf, false), all);

console.log("studentModels.test.ts: ok");
