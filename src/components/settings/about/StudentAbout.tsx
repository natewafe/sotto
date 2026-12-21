import React, { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { resolveResource } from "@tauri-apps/api/path";
import { readTextFile } from "@tauri-apps/plugin-fs";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { SettingContainer } from "../../ui/SettingContainer";
import { Button } from "../../ui/Button";

// About page rows (credit and licences). English only on purpose: the
// translation files stay identical to upstream Handy, so later upstream
// merges stay easy.

/** MIT requires keeping Handy's copyright notice; this credit says what Sotto is. */
export const CREDIT_TEXT =
  "Sotto is based on Handy by CJ Pais (MIT licence), with modifications by Nathan. Not affiliated with or endorsed by Handy or its author.";

/** Where the upstream project lives (credit link only, nothing is sent there). */
export const UPSTREAM_URL = "https://github.com/cjpais/Handy";

/** The licence file the installer ships next to the program. */
export const NOTICE_RESOURCE = "THIRD-PARTY-NOTICES.txt";

/**
 * Where students send feedback.
 * TODO: put the real address here. Left empty on purpose: while it is
 * empty the "Send feedback" row is not shown, so nobody emails a made-up address.
 */
export const FEEDBACK_EMAIL = "";

const ORIGINAL_PROJECT_LABEL = "Original project: Handy";
const FEEDBACK_BUTTON_LABEL = "Email feedback";
const NOTICE_ERROR_TEXT = `Could not open the licence file. It should sit next to Sotto in its install folder (${NOTICE_RESOURCE}).`;

export const feedbackHref = (email: string): string =>
  `mailto:${email}?subject=${encodeURIComponent("Sotto feedback")}`;

export const StudentAbout: React.FC = () => {
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState(false);

  const toggleLicences = async () => {
    if (notice !== null) {
      setNotice(null);
      return;
    }
    try {
      setError(false);
      setNotice(await readTextFile(await resolveResource(NOTICE_RESOURCE)));
    } catch (e) {
      console.error("Failed to read licence notice:", e);
      setError(true);
    }
  };

  return (
    <>
      <SettingsGroup title="About Sotto">
        <SettingContainer
          title="Credit"
          description={CREDIT_TEXT}
          grouped={true}
          layout="stacked"
        >
          <Button
            variant="secondary"
            size="md"
            onClick={() => openUrl(UPSTREAM_URL)}
          >
            {ORIGINAL_PROJECT_LABEL}
          </Button>
        </SettingContainer>
        <SettingContainer
          title="Licences"
          description="The licence for Handy and every library and model Sotto uses."
          grouped={true}
          layout="stacked"
        >
          <Button variant="secondary" size="md" onClick={toggleLicences}>
            {notice === null ? "Show licences" : "Hide licences"}
          </Button>
          {error && (
            <div className="mt-2 text-sm text-ink-3">{NOTICE_ERROR_TEXT}</div>
          )}
          {notice !== null && (
            <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap text-xs select-text">
              {notice}
            </pre>
          )}
        </SettingContainer>
        {FEEDBACK_EMAIL !== "" && (
          <SettingContainer
            title="Send feedback"
            description="Something wrong or confusing? Tell the person who gave you Sotto."
            grouped={true}
          >
            <Button
              variant="secondary"
              size="md"
              onClick={() => openUrl(feedbackHref(FEEDBACK_EMAIL))}
            >
              {FEEDBACK_BUTTON_LABEL}
            </Button>
          </SettingContainer>
        )}
      </SettingsGroup>
    </>
  );
};
