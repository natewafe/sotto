// The places in ux's layout that other features fill. Each slot now draws the
// real thing; the names stay so the pages that mount them read the same.
//
//  DictionaryPageSlot  the Dictionary page in the sidebar
//  StylePromptSlot     the Style / Prompt mode card on the Settings page
//  Help*Slot           sections of the How to use page
//
// rel's update banner (above every page) and About > Updates group, and mac's
// own permissions step in first-run setup, are mounted directly.

import React from "react";
import { useTranslation } from "react-i18next";
import { HelpSection } from "../help/HelpSection";
import { navigate } from "@/lib/navigation";
import { isStudentEdition } from "@/lib/edition";
import { DictionarySettings } from "../settings/dictionary/DictionarySettings";
import { StyleSetting } from "../settings/styles/StyleSetting";

/** Sidebar entries follow these flags. */
export const SLOT_READY = {
  dictionary: true,
} as const;

/** The Dictionary page. */
export const DictionaryPageSlot: React.FC = () => <DictionarySettings />;

/** The Style / Prompt mode card (it also holds the AI cleanup switch). */
export const StylePromptSlot: React.FC = () => <StyleSetting />;

const HelpLink: React.FC<{
  onClick: () => void;
  children: React.ReactNode;
}> = ({ onClick, children }) => (
  <button
    type="button"
    onClick={onClick}
    className="cursor-pointer border-0 bg-transparent p-0 text-sm font-medium text-text underline underline-offset-[3px]"
  >
    {children}
  </button>
);

/** Taking words back: "scratch that" and friends. */
export const HelpTakeBackSlot: React.FC = () => {
  const { t } = useTranslation();
  return (
    <HelpSection id="takeback" title={t("help.takeBack.title")}>
      <p className="m-0">{t("help.takeBack.rules")}</p>
      <p className="m-0">{t("help.takeBack.cleanup")}</p>
      <p className="m-0">
        <HelpLink onClick={() => navigate("general")}>
          {t("help.takeBack.change")}
        </HelpLink>
      </p>
    </HelpSection>
  );
};

/** The dictionary, including spelling a word out loud. */
export const HelpDictionarySlot: React.FC = () => {
  const { t } = useTranslation();
  return (
    <HelpSection id="dictionary" title={t("help.dictionary.title")}>
      <p className="m-0">{t("help.dictionary.what")}</p>
      <p className="m-0">{t("help.dictionary.spell")}</p>
      <p className="m-0">
        <HelpLink onClick={() => navigate("dictionary")}>
          {t("help.dictionary.open")}
        </HelpLink>
      </p>
    </HelpSection>
  );
};

/** Prompt mode. */
export const HelpPromptModeSlot: React.FC = () => {
  const { t } = useTranslation();
  return (
    <HelpSection id="prompt" title={t("help.prompt.title")}>
      <p className="m-0">{t("help.prompt.what")}</p>
      <p className="m-0">{t("help.prompt.how")}</p>
      <p className="m-0">{t("help.prompt.check")}</p>
    </HelpSection>
  );
};

/** Updates (only the downloadable build checks for them). */
export const HelpUpdatesSlot: React.FC = () => {
  const { t } = useTranslation();
  if (!isStudentEdition) return null;
  return (
    <HelpSection id="updates" title={t("help.updates.title")}>
      <p className="m-0">{t("help.updates.how")}</p>
      <p className="m-0">{t("help.updates.control")}</p>
    </HelpSection>
  );
};
