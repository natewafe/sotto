/** The macOS calls behind the Mac setup step (see macAccess.ts for the rules). */
import {
  checkAccessibilityPermission,
  checkMicrophonePermission,
  requestAccessibilityPermission,
  requestMicrophonePermission,
} from "tauri-plugin-macos-permissions-api";
import { commands } from "@/bindings";
import type { MacPermission } from "./macAccess";

/** macOS's answers right now. */
export const readMacAccess = async (): Promise<{
  microphone: boolean;
  accessibility: boolean;
}> => {
  const [accessibility, microphone] = await Promise.all([
    checkAccessibilityPermission(),
    checkMicrophonePermission(),
  ]);
  return { microphone, accessibility };
};

/** Shows macOS's own question (first time), which also lists Sotto in Settings. */
export const askMac = (permission: MacPermission): Promise<unknown> =>
  permission === "microphone"
    ? requestMicrophonePermission()
    : requestAccessibilityPermission();

export const openPane = async (permission: MacPermission): Promise<void> => {
  const result = await commands.openMacPrivacyPane(permission);
  if (result.status === "error") throw new Error(result.error);
};
