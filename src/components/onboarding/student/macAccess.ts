/**
 * What the Mac setup step knows about the two permissions Sotto needs, in
 * plain functions (tested by macAccess.test.ts). The macOS calls are in
 * macAccessApi.ts.
 *
 * macOS asks the user once per permission and then only shows the answer in
 * System Settings. An unsigned app can also lose its Accessibility permission
 * after an update, so the same screen is used for "set up" and "lost".
 */
export type Access = "checking" | "needed" | "waiting" | "granted";
export type MacPermission = "microphone" | "accessibility";

export interface MacAccess {
  microphone: Access;
  accessibility: Access;
}

export const PERMISSIONS: readonly MacPermission[] = [
  "microphone",
  "accessibility",
];

export const allAllowed = (a: MacAccess): boolean =>
  a.microphone === "granted" && a.accessibility === "granted";

/** Both answers are in. */
export const isChecked = (a: MacAccess): boolean =>
  a.microphone !== "checking" && a.accessibility !== "checking";

/** Folds a fresh answer from macOS into what the screen shows. */
export const withAnswer = (
  current: Access,
  granted: boolean,
  asked: boolean,
): Access => {
  if (granted) return "granted";
  // Switched off again after being on: back to asking.
  if (current === "granted") return "needed";
  return asked ? "waiting" : "needed";
};

/** Which permissions are missing, in the order the screen lists them. */
export const missing = (a: MacAccess): MacPermission[] =>
  PERMISSIONS.filter((p) => a[p] !== "granted");

/** Whether an app that was set up has lost something since. */
export const lostSince = (before: MacAccess, now: MacAccess): boolean =>
  PERMISSIONS.some(
    (p) =>
      before[p] === "granted" && now[p] !== "granted" && now[p] !== "checking",
  );
