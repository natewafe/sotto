import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import { useOsType } from "@/hooks/useOsType";
import { useSettings } from "@/hooks/useSettings";
import { isStudentEdition } from "@/lib/edition";
import { Keycaps } from "../../shared/Keycaps";
import { Switch } from "../../ui/Switch";
import { AiCleanupSlot } from "../../onboarding/student/AiCleanupSlot";

const STORAGE_KEY = "sotto.allSetCard";
const CHANGED_EVENT = "sotto:all-set-card-changed";

/** Called when first-run setup finishes: the card shows until dismissed. */
export const showAllSetCard = () => {
  try {
    localStorage.setItem(STORAGE_KEY, "1");
  } catch {
    // no storage: the card just doesn't show
  }
  window.dispatchEvent(new Event(CHANGED_EVENT));
};

const isShown = (): boolean => {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
};

/** Whether the card is on screen now (student edition), live. */
export const useAllSetCardShown = (): boolean => {
  const [shown, setShown] = useState(() => isStudentEdition && isShown());
  useEffect(() => {
    const update = () => setShown(isStudentEdition && isShown());
    window.addEventListener(CHANGED_EVENT, update);
    return () => window.removeEventListener(CHANGED_EVENT, update);
  }, []);
  return shown;
};

/**
 * The "You're all set" card at the top of the General page (student edition).
 * Says how to use the key, where the app lives, and carries the
 * start-at-login switch. Closing it removes it for good.
 */
export const AllSetCard: React.FC = () => {
  const { t } = useTranslation();
  const os = useOsType();
  const { getSetting, updateSetting, isUpdating } = useSettings();
  const shown = useAllSetCardShown();
  if (!shown) return null;

  const shortcut = getSetting("bindings")?.transcribe?.current_binding ?? "";
  const close = () => {
    try {
      localStorage.removeItem(STORAGE_KEY);
    } catch {
      // ignore
    }
    window.dispatchEvent(new Event(CHANGED_EVENT));
  };

  return (
    <section
      aria-label={t("student.allSet.title")}
      className="relative rounded-panel border-[1.5px] border-moss bg-moss-wash p-[18px]"
    >
      <button
        type="button"
        onClick={close}
        className="absolute end-[12px] top-[12px] inline-flex cursor-pointer items-center gap-[4px] border-0 bg-transparent p-0 text-small text-ink-3 hover:text-text"
      >
        {t("student.allSet.close")}
        <X size={14} aria-hidden="true" />
      </button>
      <h2 className="m-0 text-[18px] font-semibold">
        {t("student.allSet.title")}
      </h2>
      <p className="m-0 mt-[6px] text-ink-2">
        {t("student.allSet.how")}{" "}
        <Keycaps binding={shortcut} osType={os} size="line" />
        {t("student.allSet.howEnd")} {t("student.allSet.where")}
      </p>
      <div className="mt-[12px] flex items-center gap-[12px]">
        <Switch
          checked={getSetting("autostart_enabled") ?? false}
          onChange={(on) => updateSetting("autostart_enabled", on)}
          disabled={isUpdating("autostart_enabled")}
          ariaLabelledBy="all-set-autostart"
        />
        <span id="all-set-autostart">{t("student.allSet.autostart")}</span>
      </div>
      <div className="mt-[14px]">
        <AiCleanupSlot />
      </div>
    </section>
  );
};
