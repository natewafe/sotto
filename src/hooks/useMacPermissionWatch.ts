import { useEffect, useRef } from "react";
import { platform } from "@tauri-apps/plugin-os";
import { readMacAccess } from "@/components/onboarding/student/macAccessApi";

const CHECK_EVERY_MS = 30_000;

/**
 * macOS only: while the app is in use, notice when Microphone or
 * Accessibility has been switched off (it can happen after an update of an
 * unsigned app) and call `onLost`, so the same guidance as in setup is shown
 * instead of dictation failing silently. Checks when the window comes to the
 * front, and every 30 seconds while it is in front.
 */
export function useMacPermissionWatch(active: boolean, onLost: () => void) {
  const onLostRef = useRef(onLost);
  onLostRef.current = onLost;

  useEffect(() => {
    if (!active || platform() !== "macos") return;
    let checking = false;
    const check = async () => {
      if (checking) return;
      checking = true;
      try {
        const answer = await readMacAccess();
        if (!answer.accessibility || !answer.microphone) onLostRef.current();
      } catch (error) {
        console.warn("Could not check macOS permissions:", error);
      } finally {
        checking = false;
      }
    };
    const onFocus = () => void check();
    window.addEventListener("focus", onFocus);
    const timer = setInterval(() => {
      if (document.hasFocus()) void check();
    }, CHECK_EVERY_MS);
    return () => {
      window.removeEventListener("focus", onFocus);
      clearInterval(timer);
    };
  }, [active]);
}
