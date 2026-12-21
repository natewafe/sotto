import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { resolveResource } from "@tauri-apps/api/path";
import { readTextFile } from "@tauri-apps/plugin-fs";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { SettingContainer } from "../../ui/SettingContainer";
import { Button } from "../../ui/Button";
import { ISSUES_URL, PROJECT_URL, UPSTREAM_URL } from "@/lib/links";

// About page rows: credit, licences, and where to report a problem.

/** MIT requires keeping Handy's copyright notice; this credit says what Sotto is. */
export const CREDIT_TEXT =
  "Sotto is based on Handy by CJ Pais (MIT licence), with changes by Nathan. Sotto is not affiliated with or endorsed by Handy or its author.";

export { ISSUES_URL, PROJECT_URL, UPSTREAM_URL };

/** The licence file the installer ships next to the program. */
export const NOTICE_RESOURCE = "THIRD-PARTY-NOTICES.txt";

export const StudentAbout: React.FC = () => {
  const { t } = useTranslation();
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
    <SettingsGroup title={t("about.group")}>
      <SettingContainer
        title={t("about.report.title")}
        description={t("about.report.description")}
        descriptionMode="inline"
        grouped={true}
      >
        <Button
          variant="secondary"
          size="md"
          onClick={() => openUrl(ISSUES_URL).catch(console.error)}
        >
          {t("about.report.button")}
        </Button>
      </SettingContainer>
      <SettingContainer
        title={t("about.project.title")}
        description={t("about.project.description")}
        descriptionMode="inline"
        grouped={true}
      >
        <Button
          variant="secondary"
          size="md"
          onClick={() => openUrl(PROJECT_URL).catch(console.error)}
        >
          {t("about.project.button")}
        </Button>
      </SettingContainer>
      <SettingContainer
        title={t("about.credit.title")}
        description={CREDIT_TEXT}
        descriptionMode="inline"
        grouped={true}
        layout="stacked"
      >
        <Button
          variant="secondary"
          size="md"
          onClick={() => openUrl(UPSTREAM_URL).catch(console.error)}
        >
          {t("about.credit.button")}
        </Button>
      </SettingContainer>
      <SettingContainer
        title={t("about.licences.title")}
        description={t("about.licences.description")}
        descriptionMode="inline"
        grouped={true}
        layout="stacked"
      >
        <Button
          variant="secondary"
          size="md"
          onClick={toggleLicences}
          aria-expanded={notice !== null}
        >
          {notice === null
            ? t("about.licences.show")
            : t("about.licences.hide")}
        </Button>
        {error && (
          <div role="alert" className="mt-2 text-sm text-ink-3">
            {t("about.licences.error", { file: NOTICE_RESOURCE })}
          </div>
        )}
        {notice !== null && (
          <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap text-xs select-text">
            {notice}
          </pre>
        )}
      </SettingContainer>
    </SettingsGroup>
  );
};
