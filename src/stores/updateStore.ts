import { create } from "zustand";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { getVersion } from "@tauri-apps/api/app";
import { commands } from "../bindings";
import {
  classifyUpdateError,
  isNewerVersion,
  type UpdateProblem,
} from "../lib/updates";

// One place that knows about updates: the banner, the footer and the About
// page all read this store. The scheduler (UpdateScheduler.tsx) calls
// `checkNow`; the Update now button calls `install`.

export type UpdatePhase =
  | "idle"
  | "checking"
  | "available"
  | "downloading"
  | "installing";

interface UpdateState {
  phase: UpdatePhase;
  /** Version offered by GitHub, when newer than this app. */
  version: string | null;
  /** 0 to 100 while downloading. */
  progress: number;
  problem: UpdateProblem | null;
  /** True when the problem came from something the user pressed. */
  problemFromManualAction: boolean;
  /** "Later" was pressed for this version (until the app restarts). */
  dismissedVersion: string | null;
  /** The last manual check found nothing newer. */
  upToDate: boolean;
  /** This copy runs from a folder and cannot update itself. */
  portable: boolean;
  checkNow: (manual: boolean) => Promise<void>;
  install: () => Promise<void>;
  later: () => void;
  clearProblem: () => void;
  clearUpToDate: () => void;
}

// Not in the store: not serialisable, and nothing renders from it.
let pendingUpdate: Update | null = null;
let checking = false;

const tellTray = (version: string | null) => {
  void commands.setPendingUpdate(version).catch(() => {});
};

export const useUpdateStore = create<UpdateState>()((set, get) => ({
  phase: "idle",
  version: null,
  progress: 0,
  problem: null,
  problemFromManualAction: false,
  dismissedVersion: null,
  upToDate: false,
  portable: false,

  checkNow: async (manual) => {
    const { phase } = get();
    if (checking || phase === "downloading" || phase === "installing") return;
    checking = true;
    // Keep the banner up while a background re-check runs.
    set({
      phase: get().version ? get().phase : "checking",
      problem: manual ? null : get().problem,
      upToDate: false,
    });
    try {
      const update = await check();
      const current = await getVersion();
      if (update && isNewerVersion(update.version, current)) {
        pendingUpdate = update;
        set({
          phase: "available",
          version: update.version,
          problem: null,
          problemFromManualAction: false,
          upToDate: false,
          // Pressing Check now means "show me": bring back a banner that
          // "Later" had hidden.
          dismissedVersion: manual ? null : get().dismissedVersion,
        });
        tellTray(update.version);
      } else {
        pendingUpdate = null;
        set({
          phase: "idle",
          version: null,
          problem: null,
          upToDate: manual,
        });
        tellTray(null);
      }
    } catch (error) {
      console.error("Update check failed:", error);
      const problem = classifyUpdateError(error, "check", navigator.onLine);
      set({
        phase: get().version ? "available" : "idle",
        problem: manual ? problem : null,
        problemFromManualAction: manual,
      });
    } finally {
      checking = false;
    }
  },

  install: async () => {
    const { version, phase } = get();
    if (phase === "downloading" || phase === "installing") return;
    // A copy that runs from a folder cannot be replaced by the installer.
    const portable = await commands.isPortable().catch(() => false);
    if (portable) {
      set({ portable: true });
      return;
    }
    if (!pendingUpdate || !version) return;
    let total = 0;
    let done = 0;
    set({ phase: "downloading", progress: 0, problem: null });
    try {
      await pendingUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          done = 0;
        } else if (event.event === "Progress") {
          done += event.data.chunkLength;
          const pct =
            total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
          set({ progress: pct });
        } else if (event.event === "Finished") {
          set({ phase: "installing", progress: 100 });
        }
      });
      set({ phase: "installing", progress: 100 });
      await relaunch();
    } catch (error) {
      console.error("Update install failed:", error);
      set({
        phase: "available",
        progress: 0,
        problem: classifyUpdateError(error, "download", navigator.onLine),
        problemFromManualAction: true,
        // Show the banner again even if "Later" was pressed before.
        dismissedVersion: null,
      });
    }
  },

  later: () => set({ dismissedVersion: get().version, problem: null }),
  clearProblem: () => set({ problem: null, problemFromManualAction: false }),
  clearUpToDate: () => set({ upToDate: false }),
}));
