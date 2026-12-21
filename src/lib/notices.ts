import type { TFunction } from "i18next";
import { platform } from "@tauri-apps/plugin-os";
import { commands, type NoticeCode } from "@/bindings";
import { navigate } from "@/lib/navigation";

interface NoticeDisplay {
  title: string;
  // Without one, the Live overlay shows the notice's detail instead.
  explanation?: (t: TFunction) => string;
  // A button that does the obvious next step ("what to do next").
  action?: { labelKey: string; run: () => void };
}

const openSettings = {
  labelKey: "notices.actions.openSettings",
  run: () => navigate("general"),
};
const openHistory = {
  labelKey: "notices.actions.openHistory",
  run: () => navigate("history"),
};
const openModels = {
  labelKey: "notices.actions.openModels",
  run: () => navigate("models"),
};

// See "Error notices" in AGENTS.md for how to add a code.
const NOTICE_DISPLAY: Record<NoticeCode, NoticeDisplay> = {
  TranscriptionFailed: {
    title: "errors.transcriptionFailedTitle",
  },
  PasteFailed: {
    title: "errors.pasteFailedTitle",
    explanation: (t) => t("errors.pasteFailed"),
    action: openHistory,
  },
  PasteBlockedElevated: {
    title: "errors.pasteBlockedElevatedTitle",
    explanation: (t) => t("errors.pasteBlockedElevated"),
    action: openHistory,
  },
  AccessibilityLost: {
    title: "errors.accessibilityLostTitle",
    explanation: (t) => t("errors.accessibilityLost"),
  },
  NoMicrophone: {
    title: "errors.noInputDeviceTitle",
    explanation: (t) => t("errors.noInputDevice"),
    action: openSettings,
  },
  MicrophoneSilent: {
    title: "errors.microphoneSilentTitle",
    explanation: (t) => t("errors.microphoneSilent"),
    action: openSettings,
  },
  MicPermissionDenied: {
    title: "errors.micPermissionDeniedTitle",
    explanation: (t) =>
      t(`errors.micPermissionDenied.${platform()}`, {
        defaultValue: t("errors.micPermissionDenied.generic"),
      }),
    action: {
      labelKey: "notices.actions.openMicSettings",
      run: () => {
        commands.openMicrophonePrivacySettings();
      },
    },
  },
  RecordingFailed: {
    title: "errors.recordingFailedTitle",
  },
  ModelLoadFailed: {
    title: "errors.modelLoadFailedTitle",
    explanation: (t) => t("errors.modelLoadFailed"),
    action: openModels,
  },
  NoModelSelected: {
    title: "errors.noModelSelectedTitle",
    explanation: (t) => t("errors.noModelSelected"),
    action: openModels,
  },
  PostProcessFailed: {
    title: "errors.postProcessFailedTitle",
    explanation: (t) => t("errors.postProcessFailed"),
  },
  FileTranscriptionFailed: {
    title: "errors.fileTranscriptionFailedTitle",
  },
  FilePostProcessFailed: {
    title: "errors.filePostProcessFailedTitle",
    explanation: (t) => t("errors.filePostProcessFailed"),
  },
  AiCleanupNotReady: {
    title: "errors.aiCleanupNotReadyTitle",
    explanation: (t) => t("errors.aiCleanupNotReady"),
  },
  AiCleanupTooSlow: {
    title: "errors.aiCleanupTooSlowTitle",
    explanation: (t) => t("errors.aiCleanupTooSlow"),
  },
  AiCleanupSkipped: {
    title: "errors.aiCleanupSkippedTitle",
    explanation: (t) => t("errors.aiCleanupSkipped"),
  },
  ShortcutInUse: {
    title: "errors.shortcutInUseTitle",
    explanation: (t) => t("errors.shortcutInUse"),
    action: openSettings,
  },
  AiCleanupUnavailable: {
    title: "errors.aiCleanupUnavailableTitle",
    explanation: (t) => t("errors.aiCleanupUnavailable"),
    action: openSettings,
  },
  AiCleanupTooLong: {
    title: "errors.aiCleanupTooLongTitle",
    explanation: (t) => t("errors.aiCleanupTooLong"),
  },
  PromptModeFallback: {
    title: "errors.promptModeFallbackTitle",
    explanation: (t) => t("errors.promptModeFallback"),
  },
};

export const noticeDisplay = (code: NoticeCode) => NOTICE_DISPLAY[code];
