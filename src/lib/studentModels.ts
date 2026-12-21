// The only two speech models a student can see or download (student edition).
//
// Why these two: they are the best speed/accuracy pair for ordinary laptops (see models.md in the class notes).
// Standard (Parakeet TDT 0.6B v3) is the default. Light (Parakeet TDT-CTC 110M)
// is the one-click fallback for slow laptops. Both are CC-BY-4.0, credited in
// THIRD-PARTY-NOTICES.txt. No Whisper, no Qwen3-ASR, no Unified English.
//
// Kept free of app imports so a plain `bun` test can load it.

/** Hugging Face repo of the default model (740 MB, English + 24 languages). */
export const STANDARD_MODEL_REPO = "handy-computer/parakeet-tdt-0.6b-v3-gguf";

/** Hugging Face repo of the small model for slow laptops (135 MB, English). */
export const LIGHT_MODEL_REPO = "handy-computer/parakeet-tdt_ctc-110m-gguf";

export const STUDENT_MODEL_REPOS: readonly string[] = [
  STANDARD_MODEL_REPO,
  LIGHT_MODEL_REPO,
];

/**
 * Keeps only the student models when `student` is true; returns the list
 * untouched otherwise. `repoOf` reads a model's Hugging Face repo (null if it
 * has none, such as a custom model, which a student never gets either).
 */
export const filterModelsForEdition = <T>(
  models: T[],
  repoOf: (model: T) => string | null,
  student: boolean,
): T[] =>
  student
    ? models.filter((m) => STUDENT_MODEL_REPOS.includes(repoOf(m) ?? ""))
    : models;

/**
 * What a student sees for each model: a plain name, a plain line, and the
 * real file size in bytes. Sizes are shown in decimal megabytes (1 MB =
 * 1,000,000 bytes), the way Hugging Face and the Welcome screen count, so the
 * number a student reads is the number that downloads. Byte counts are the
 * published files; if a file ever changes size the progress bar still uses
 * the real total, only this label is off.
 */
export const STUDENT_MODEL_FACTS: Record<
  string,
  { name: string; description: string; sizeBytes: number }
> = {
  [STANDARD_MODEL_REPO]: {
    name: "Standard",
    description: "Most accurate. English and 24 other European languages.",
    sizeBytes: 739_508_576,
  },
  [LIGHT_MODEL_REPO]: {
    name: "Light",
    description: "Faster on slow laptops. English only.",
    sizeBytes: 135_373_280,
  },
};

/** Decimal megabytes, as shown to students (see STUDENT_MODEL_FACTS). */
export const BYTES_PER_MB_STUDENT = 1_000_000;

/**
 * Gives a student model its plain name, description and decimal size. Other
 * models, and every model in the default build, come back untouched.
 */
export const presentModelForEdition = <
  T extends { name: string; description: string; size_mb: number },
>(
  model: T,
  repo: string | null,
  student: boolean,
): T => {
  const facts = student && repo ? STUDENT_MODEL_FACTS[repo] : undefined;
  if (!facts) return model;
  return {
    ...model,
    name: facts.name,
    description: facts.description,
    size_mb: facts.sizeBytes / BYTES_PER_MB_STUDENT,
  };
};
