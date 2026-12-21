import React from "react";
import { useTranslation } from "react-i18next";
import { useSettings } from "../../hooks/useSettings";
import { useUpdateStore } from "../../stores/updateStore";

interface UpdateCheckerProps {
  className?: string;
}

/**
 * The footer's small update line. All the work (checking every 6 hours,
 * downloading, installing) is in the update store and UpdateScheduler; this
 * only shows the state and lets the user check or install from the footer.
 */
const UpdateChecker: React.FC<UpdateCheckerProps> = ({ className = "" }) => {
  const { t } = useTranslation();
  const { settings, updateChecksLocked } = useSettings();
  const s = useUpdateStore();
  const enabled =
    (settings?.update_checks_enabled ?? false) && updateChecksLocked === false;

  let text = t("footer.checkForUpdates");
  let action: (() => void) | undefined = () => void s.checkNow(true);
  if (!enabled) {
    text = t("footer.updateCheckingDisabled");
    action = undefined;
  } else if (s.phase === "downloading") {
    text = t("footer.downloading", {
      progress: s.progress.toString().padStart(3),
    });
    action = undefined;
  } else if (s.phase === "installing") {
    text = t("footer.installing");
    action = undefined;
  } else if (s.phase === "checking") {
    text = t("footer.checkingUpdates");
    action = undefined;
  } else if (s.version) {
    text = t("footer.updateAvailableShort");
    action = () => void s.install();
  } else if (s.upToDate) {
    text = t("footer.upToDate");
    action = undefined;
  }

  return (
    <div className={`flex items-center gap-3 ${className}`}>
      {action ? (
        <button
          onClick={action}
          className={`transition-colors tabular-nums ${
            s.version
              ? "text-logo-primary hover:text-logo-primary font-medium"
              : "text-ink-2 hover:text-text"
          }`}
        >
          {text}
        </button>
      ) : (
        <span className="text-ink-2 tabular-nums">{text}</span>
      )}
    </div>
  );
};

export default UpdateChecker;
