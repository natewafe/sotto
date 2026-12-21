// Pure rules and wording for in-app updates. No Tauri calls here, so
// `bun src/lib/updates.test.ts` can check them.
//
// Wording is English on purpose (like StudentAbout): the other locale files
// stay identical to upstream, which keeps later merges easy.

/** How often an open app asks GitHub for the version file. */
export const CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;
/** Wait a little after launch so the check never competes with start-up. */
export const FIRST_CHECK_DELAY_MS = 4000;

export type UpdateProblem =
  | "offline"
  | "check_failed"
  | "download_failed"
  | "not_verified"
  | "install_failed";

export const UPDATE_TEXT = {
  ready: (version: string) => `Sotto ${version} is ready`,
  readyDetail:
    "It installs in a moment and Sotto restarts. Your settings stay.",
  updateNow: "Update now",
  later: "Later",
  downloading: (percent: number) => `Downloading… ${percent}%`,
  preparing: "Getting the update…",
  installing: "Installing. Sotto restarts when it is done.",
  checking: "Checking for updates…",
  upToDate: "You have the latest version.",
  checkNow: "Check now",
  tryAgain: "Try again",
  dismiss: "Dismiss",
  autoLabel: "Check for updates automatically",
  autoDescription:
    "Checks at launch and every 6 hours while Sotto is open. Updates are never installed without you pressing Update now.",
  versionLabel: "Version",
  privacy:
    "Checking only asks github.com for a small version file. Nothing about you or your dictation is sent.",
  lockedDescription: "Update checks are turned off in this build.",
  portableTitle: "Update by hand",
  portableBody:
    "This copy of Sotto runs from a folder and cannot update itself. Download the new installer from GitHub and run it. Your settings stay.",
  portableButton: "Open the download page",
  problem: {
    offline: "No internet connection. Check your connection and try again.",
    check_failed: "Could not check for updates right now. Try again later.",
    download_failed: "The download did not finish. Try again.",
    not_verified:
      "This update could not be verified, so Sotto did not install it. Your current version is fine.",
    install_failed: "The update could not be installed. Try again.",
  } satisfies Record<UpdateProblem, string>,
} as const;

/** The page people can always fall back to. */
export const DOWNLOAD_PAGE_URL =
  "https://github.com/natewafe/sotto/releases/latest";

const parse = (v: string): number[] | null => {
  const m = /^v?(\d+)\.(\d+)\.(\d+)/.exec(v.trim());
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
};

/**
 * True only when `remote` is strictly newer than `current`. Unreadable
 * versions are never newer: Sotto never "updates" on a guess, and never
 * downgrades.
 */
export function isNewerVersion(remote: string, current: string): boolean {
  const r = parse(remote);
  const c = parse(current);
  if (!r || !c) return false;
  for (let i = 0; i < 3; i++) {
    if (r[i] !== c[i]) return r[i] > c[i];
  }
  return false;
}

const OFFLINE_HINTS = [
  "error sending request",
  "network",
  "dns",
  "connect",
  "connection",
  "timed out",
  "timeout",
  "offline",
  "tcp",
  "unreachable",
  "failed to fetch",
];

const SIGNATURE_HINTS = [
  "signature",
  "minisign",
  "verify",
  "verification",
  "pubkey",
];

/**
 * Turns whatever the updater threw into one of our plain-words problems.
 * `phase` says what we were doing when it failed.
 */
export function classifyUpdateError(
  error: unknown,
  phase: "check" | "download",
  online: boolean = true,
): UpdateProblem {
  const text = String(
    error instanceof Error ? error.message : (error ?? ""),
  ).toLowerCase();
  if (SIGNATURE_HINTS.some((h) => text.includes(h))) return "not_verified";
  if (!online || OFFLINE_HINTS.some((h) => text.includes(h))) return "offline";
  return phase === "check" ? "check_failed" : "download_failed";
}

/** Whether the calm banner should be on screen. */
export function shouldShowBanner(s: {
  phase: string;
  version: string | null;
  dismissedVersion: string | null;
  problem: UpdateProblem | null;
  problemFromManualAction: boolean;
}): boolean {
  if (s.phase === "downloading" || s.phase === "installing") return true;
  // A failed install attempt is shown; a failed background check is not.
  if (s.problem !== null && s.problemFromManualAction && s.version !== null) {
    return true;
  }
  if (s.phase === "available") return s.version !== s.dismissedVersion;
  return false;
}
