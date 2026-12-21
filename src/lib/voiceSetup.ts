import { invoke } from "@tauri-apps/api/core";

// The guided voice recording commands (src-tauri/src/commands/voice.rs).
// Written by hand: bindings.ts is regenerated only by a debug build.

export type TakeIssue =
  | "silent"
  | "too_short"
  | "too_quiet"
  | "clipped"
  | "wrong_length";

export interface Take {
  round: string;
  /** Sentence number, from 1. */
  index: number;
  text: string;
  file: string;
  role: string;
  duration_s: number;
  peak: number;
  loudness_db: number;
  noise_db: number;
  issues: TakeIssue[];
  accepted: boolean;
  kept_despite_issues: boolean;
  recorded_at: string;
  microphone: string;
}

export interface TakePosition {
  round: string;
  index: number;
}

export interface VoiceSetupStatus {
  rounds: string[];
  sentences: string[];
  profile_sentences: number;
  capture_mode: boolean;
  takes: Take[];
  /** The first sentence with no accepted take; null when all are done. */
  next: TakePosition | null;
  total: number;
  done: number;
  seconds_left: number;
}

const ERRORS = [
  "bad_request",
  "busy",
  "microphone",
  "no_take",
  "cancelled",
  "storage",
  "internal",
] as const;

export type VoiceSetupError = (typeof ERRORS)[number];

/** The backend rejects with a short code; anything else is "internal". */
export const errorCode = (error: unknown): VoiceSetupError =>
  ERRORS.find((code) => code === error) ?? "internal";

/** 16 level bars, 0 to 1, sent while a take is being recorded. */
export const LEVEL_EVENT = "voice-setup-level";

export const voiceSetup = {
  status: () => invoke<VoiceSetupStatus>("voice_setup_status"),
  /** The second script: new sentences, every clip a test clip. */
  checkStatus: () => invoke<VoiceSetupStatus>("voice_setup_check_status"),
  /** Open the microphone and hold it between takes. */
  begin: () => invoke<null>("voice_setup_begin"),
  /** Discard any take in progress and release the microphone. */
  end: () => invoke<null>("voice_setup_end"),
  /** Resolves once audio is arriving. */
  startTake: (round: string, index: number) =>
    invoke<null>("voice_setup_start_take", { round, index }),
  finishTake: () => invoke<Take>("voice_setup_finish_take"),
  cancelTake: () => invoke<null>("voice_setup_cancel_take"),
  /** Keep a take although one of its checks failed. */
  acceptTake: (round: string, index: number) =>
    invoke<VoiceSetupStatus>("voice_setup_accept_take", { round, index }),
};
