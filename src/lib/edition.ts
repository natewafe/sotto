// Which edition of the app this frontend belongs to.
//
// The student edition is built by scripts/build-student.ps1, which sets
// VITE_STUDENT_EDITION=1 before `bun run build`. A normal build leaves it unset
// and keeps every feature; both editions are called Sotto.

/** True when the value of VITE_STUDENT_EDITION means "student build". */
export const isEditionFlagOn = (value: unknown): boolean =>
  value === "1" || value === "true";

export const isStudentEdition: boolean = isEditionFlagOn(
  import.meta.env?.VITE_STUDENT_EDITION,
);

/** Name shown to the user in place of "Handy" (every edition is Sotto). */
export const PRODUCT_NAME = "Sotto";

/**
 * Settings sections a student never sees. "voice" is the unfinished guided
 * recording screen (the "voice lock" is not built yet). "debug" reaches every
 * setting, including cloud AI providers, so it stays shut even if a saved
 * setting asks for it.
 */
const STUDENT_HIDDEN_SECTIONS: readonly string[] = ["voice", "debug"];

/** Whether a settings section may be shown in the given edition. */
export const isSectionAvailable = (
  section: string,
  student: boolean = isStudentEdition,
): boolean => !(student && STUDENT_HIDDEN_SECTIONS.includes(section));

/**
 * Whether the app may jump to the voice recording screen on its own (after
 * first-run setup, or in capture mode). Never in the student edition.
 */
export const canAutoOpenVoiceSetup = (
  student: boolean = isStudentEdition,
): boolean => isSectionAvailable("voice", student);
