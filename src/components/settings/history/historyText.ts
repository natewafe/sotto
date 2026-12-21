import type { HistoryEntry } from "../../../bindings";

/**
 * The text a dictation produced: the AI-cleaned version when cleanup ran,
 * otherwise the raw transcript. History shows and copies this, so copying
 * gives back what was pasted.
 */
export const historyText = (
  entry: Pick<HistoryEntry, "transcription_text" | "post_processed_text">,
): string =>
  entry.post_processed_text?.trim()
    ? entry.post_processed_text
    : entry.transcription_text;

/**
 * Whether an entry still has its recording. Mirrors the backend's
 * `recording_should_exist`: where audio is not kept (student edition) a
 * recording lives only while the entry has no text, so Re-transcribe has
 * something to work on. Everywhere else the recording stays.
 */
export const entryHasAudio = (
  entry: Pick<HistoryEntry, "transcription_text">,
  student: boolean,
): boolean => !student || entry.transcription_text.trim().length === 0;
