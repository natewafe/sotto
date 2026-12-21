import React from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Button } from "../ui/Button";
import { useUpdateStore } from "../../stores/updateStore";
import {
  DOWNLOAD_PAGE_URL,
  shouldShowBanner,
  UPDATE_TEXT,
} from "../../lib/updates";

/**
 * The calm "Sotto X.Y is ready" bar at the top of the window, with Update now
 * and Later. While an update downloads it shows progress; if something goes
 * wrong it says so in plain words.
 */
export const UpdateBanner: React.FC = () => {
  const s = useUpdateStore();

  if (s.portable) {
    return (
      <div
        role="status"
        className="shrink-0 border-b border-line bg-wash px-4 py-2.5 flex items-center gap-3 text-sm"
      >
        <div className="flex-1">
          <div className="font-medium">{UPDATE_TEXT.portableTitle}</div>
          <div className="text-ink-2">{UPDATE_TEXT.portableBody}</div>
        </div>
        <Button size="sm" onClick={() => void openUrl(DOWNLOAD_PAGE_URL)}>
          {UPDATE_TEXT.portableButton}
        </Button>
      </div>
    );
  }

  if (!shouldShowBanner(s) || !s.version) return null;

  const busy = s.phase === "downloading" || s.phase === "installing";
  const headline = UPDATE_TEXT.ready(s.version);
  let detail: string = UPDATE_TEXT.readyDetail;
  if (s.phase === "downloading") {
    detail =
      s.progress > 0
        ? UPDATE_TEXT.downloading(s.progress)
        : UPDATE_TEXT.preparing;
  } else if (s.phase === "installing") {
    detail = UPDATE_TEXT.installing;
  } else if (s.problem) {
    detail = UPDATE_TEXT.problem[s.problem];
  }

  return (
    <div
      role="status"
      data-testid="update-banner"
      className="shrink-0 border-b border-line bg-logo-primary/10 px-4 py-2.5 flex items-center gap-3 text-sm"
    >
      <div className="flex-1 min-w-0">
        <div className="font-medium">{headline}</div>
        <div className={s.problem ? "text-error" : "text-ink-2"}>{detail}</div>
        {s.phase === "downloading" && (
          <div className="mt-1.5 h-1.5 w-full rounded-full bg-line overflow-hidden">
            <div
              className="h-full bg-logo-primary transition-[width]"
              style={{ width: `${s.progress}%` }}
            />
          </div>
        )}
      </div>
      {!busy && (
        <>
          <Button size="sm" onClick={() => void s.install()}>
            {s.problem ? UPDATE_TEXT.tryAgain : UPDATE_TEXT.updateNow}
          </Button>
          <Button size="sm" variant="ghost" onClick={s.later}>
            {UPDATE_TEXT.later}
          </Button>
        </>
      )}
    </div>
  );
};
