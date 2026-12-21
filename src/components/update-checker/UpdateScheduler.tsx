import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useSettings } from "../../hooks/useSettings";
import { useUpdateStore } from "../../stores/updateStore";
import { CHECK_INTERVAL_MS, FIRST_CHECK_DELAY_MS } from "../../lib/updates";

/**
 * Asks GitHub for the version file a few seconds after launch and then every
 * 6 hours while Sotto is open. Renders nothing. Quiet on failure: a failed
 * background check shows no message (offline is normal).
 */
export function UpdateScheduler() {
  const { settings, isLoading, updateChecksLocked } = useSettings();
  const ready = !isLoading && settings !== null && updateChecksLocked !== null;
  const enabled =
    ready &&
    (settings?.update_checks_enabled ?? false) &&
    updateChecksLocked === false;

  useEffect(() => {
    if (!enabled) return;
    const checkNow = useUpdateStore.getState().checkNow;
    const first = setTimeout(() => void checkNow(false), FIRST_CHECK_DELAY_MS);
    const every = setInterval(() => void checkNow(false), CHECK_INTERVAL_MS);
    // The tray's "Check for Updates..." item.
    const unlisten = listen("check-for-updates", () => void checkNow(true));
    return () => {
      clearTimeout(first);
      clearInterval(every);
      void unlisten.then((fn) => fn());
    };
  }, [enabled]);

  return null;
}
