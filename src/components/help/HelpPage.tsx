import React from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useSettings } from "@/hooks/useSettings";
import { useOsType } from "@/hooks/useOsType";
import { Keycaps } from "../shared/Keycaps";
import { Button } from "../ui/Button";
import { navigate } from "@/lib/navigation";
import { ISSUES_URL } from "@/lib/links";
import { HelpSection } from "./HelpSection";
import {
  HelpDictionarySlot,
  HelpPromptModeSlot,
  HelpTakeBackSlot,
  HelpUpdatesSlot,
} from "../slots";

/** The things people get stuck on, each with the fix. Keys under help.fix.*. */
const FIXES = [
  "nothingTyped",
  "noMic",
  "micBlocked",
  "keyDoesNothing",
  "noModel",
  "pasteBlocked",
  "slow",
] as const;

const LinkButton: React.FC<{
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

/** How to use Sotto: plain steps, the fixes people need, and where to ask. */
export const HelpPage: React.FC = () => {
  const { t } = useTranslation();
  const os = useOsType();
  // Wording for the menu bar (Mac) instead of the area next to the clock.
  const mac = os === "macos" ? "mac" : undefined;
  const { settings } = useSettings();
  const binding = settings?.bindings?.transcribe?.current_binding ?? "";

  return (
    <div className="max-w-3xl w-full mx-auto space-y-4">
      <div>
        <h1 className="m-0 text-xl font-semibold">{t("help.title")}</h1>
        <p className="m-0 mt-1 text-sm text-ink-2">{t("help.intro")}</p>
      </div>

      <HelpSection id="first" title={t("help.first.title")}>
        <ol className="m-0 list-decimal space-y-1 ps-5">
          <li>{t("help.first.step1")}</li>
          <li>
            {t("help.first.step2before")}{" "}
            <Keycaps binding={binding} osType={os} size="line" />{" "}
            {t("help.first.step2after")}
          </li>
          <li>{t("help.first.step3")}</li>
        </ol>
        <p className="m-0">{t("help.first.where")}</p>
      </HelpSection>

      <HelpSection id="holdtap" title={t("help.holdTap.title")}>
        <p className="m-0">
          <strong>{t("help.holdTap.holdLead")}</strong> {t("help.holdTap.hold")}
        </p>
        <p className="m-0">
          <strong>{t("help.holdTap.tapLead")}</strong> {t("help.holdTap.tap")}
        </p>
        <p className="m-0">
          <strong>{t("help.holdTap.cancelLead")}</strong>{" "}
          {t("help.holdTap.cancel")}
        </p>
        <p className="m-0">
          <LinkButton onClick={() => navigate("general")}>
            {t("help.holdTap.change")}
          </LinkButton>
        </p>
      </HelpSection>

      <HelpSection id="cleanup" title={t("help.cleanup.title")}>
        <p className="m-0">{t("help.cleanup.what")}</p>
        <p className="m-0">{t("help.cleanup.download")}</p>
        <p className="m-0">
          <LinkButton onClick={() => navigate("general")}>
            {t("help.cleanup.turnOn")}
          </LinkButton>
        </p>
      </HelpSection>

      {/* The next four are built by other people tonight; each slot draws its
          own section once it has text. */}
      <HelpTakeBackSlot />
      <HelpDictionarySlot />
      <HelpPromptModeSlot />
      <HelpUpdatesSlot />

      <HelpSection id="where" title={t("help.where.title")}>
        <p className="m-0">{t("help.where.icon", { context: mac })}</p>
        <p className="m-0">{t("help.where.close", { context: mac })}</p>
      </HelpSection>

      <HelpSection id="fixes" title={t("help.fix.title")}>
        <div className="-mx-1 divide-y divide-line">
          {FIXES.map((key) => (
            <details key={key} className="group px-1 py-2">
              <summary className="cursor-pointer select-none text-sm font-medium text-text marker:text-ink-3">
                {t(`help.fix.${key}.q`)}
              </summary>
              <p className="m-0 mt-1.5 ps-4 text-sm text-ink-2">
                {t(`help.fix.${key}.a`, { context: mac })}
              </p>
            </details>
          ))}
        </div>
      </HelpSection>

      <HelpSection id="privacy" title={t("help.privacy.title")}>
        <p className="m-0">{t("help.privacy.body")}</p>
      </HelpSection>

      <div className="flex items-center gap-3 pb-2">
        <Button
          variant="secondary"
          className="shrink-0 whitespace-nowrap"
          onClick={() => openUrl(ISSUES_URL).catch(console.error)}
        >
          {t("help.report")}
        </Button>
        <span className="text-sm text-ink-3">{t("help.reportNote")}</span>
      </div>
    </div>
  );
};
