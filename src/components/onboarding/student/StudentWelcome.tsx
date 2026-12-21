import React from "react";
import { useTranslation } from "react-i18next";
import { Mic, Check } from "lucide-react";
import { Button } from "../../ui/Button";
import { OnboardingShell, ScreenHeader } from "../OnboardingShell";
import { languageList } from "@/lib/constants/languages";
import { formatModelSize } from "@/lib/utils/format";

interface StudentWelcomeProps {
  progress: { index: number; count: number };
  /** Spoken languages (codes). */
  languages: string[];
  /** Languages the Standard model does not speak. */
  unsupported: string[];
  /** Size of the Standard download in MB, once the model list has loaded. */
  sizeMb: number | undefined;
  /** The model list has loaded and Standard is in it. */
  ready: boolean;
  onPickLanguage: () => void;
  onContinue: () => void;
}

/** Screen 1: what Sotto does, three promises, and the one download. */
export const StudentWelcome: React.FC<StudentWelcomeProps> = ({
  progress,
  languages,
  unsupported,
  sizeMb,
  ready,
  onPickLanguage,
  onContinue,
}) => {
  const { t, i18n } = useTranslation();
  const ui = i18n.language;
  const promises = [
    t("student.welcome.noAccount"),
    t("student.welcome.private"),
    t("student.welcome.offline"),
  ];
  return (
    <OnboardingShell
      progress={progress}
      hint={
        unsupported.length
          ? t("student.welcome.unsupported", {
              languages: languageList(unsupported, ui),
            })
          : t("student.welcome.needsWifi")
      }
      hintTone={unsupported.length ? "warning" : "quiet"}
      primary={
        <Button
          variant="primary"
          size="lg"
          disabled={!ready || !languages.length}
          onClick={onContinue}
        >
          {t("student.welcome.setUp")}
        </Button>
      }
    >
      <div className="flex h-full min-h-0 flex-col items-center px-gutter pt-[6px] text-center">
        <Mic size={44} aria-hidden="true" className="mb-[10px] text-plum" />
        <ScreenHeader
          title={t("student.welcome.title")}
          sub={t("student.welcome.subtitle")}
        />
        <ul className="mt-lead m-0 flex w-full list-none flex-col gap-[10px] rounded-panel border-[1.5px] border-line bg-background p-[18px] ps-[20px] text-start">
          {promises.map((line) => (
            <li key={line} className="flex items-center gap-[12px]">
              <span
                aria-hidden="true"
                className="grid size-[22px] shrink-0 place-items-center rounded-full bg-moss text-background"
              >
                <Check size={14} strokeWidth={3} />
              </span>
              <span>{line}</span>
            </li>
          ))}
        </ul>
        <div className="mt-[14px] w-full rounded-panel border-[1.5px] border-line-strong bg-background p-[16px] text-start">
          <div className="font-semibold">{t("student.welcome.modelTitle")}</div>
          <p className="m-0 mt-[4px] text-small text-ink-2">
            {t("student.welcome.modelBody", {
              size: formatModelSize(sizeMb),
            })}
          </p>
        </div>
        <div className="mt-[14px] flex w-full items-center justify-between text-small text-ink-2">
          <span>
            {t("student.welcome.youSpeak")}{" "}
            <strong className="text-text">
              {languages.length ? languageList(languages, ui) : "—"}
            </strong>
          </span>
          <button
            type="button"
            onClick={onPickLanguage}
            className="cursor-pointer border-0 bg-transparent p-0 font-semibold text-plum underline underline-offset-[3px] hover:text-text"
          >
            {t("student.welcome.otherLanguage")}
          </button>
        </div>
      </div>
    </OnboardingShell>
  );
};
