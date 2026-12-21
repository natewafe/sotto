import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface SpokenEditsProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/** "Scratch that" and similar spoken edits, applied with or without AI cleanup. */
export const SpokenEdits: React.FC<SpokenEditsProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("spoken_edits") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(enabled) => updateSetting("spoken_edits", enabled)}
        isUpdating={isUpdating("spoken_edits")}
        label={t("settings.advanced.spokenEdits.label")}
        description={t("settings.advanced.spokenEdits.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
      />
    );
  },
);
