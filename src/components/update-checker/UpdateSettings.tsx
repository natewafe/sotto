import React from "react";
import { SettingsGroup } from "../ui/SettingsGroup";
import { SettingContainer } from "../ui/SettingContainer";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { Button } from "../ui/Button";
import { useSettings } from "../../hooks/useSettings";
import { useUpdateStore } from "../../stores/updateStore";
import { UPDATE_TEXT } from "../../lib/updates";

/**
 * About page: "Check for updates automatically", "Check now" and
 * one line saying what a check sends. Shown in the public build only.
 */
export const UpdateSettings: React.FC = () => {
  const { getSetting, updateSetting, isUpdating, updateChecksLocked } =
    useSettings();
  const s = useUpdateStore();
  const locked = updateChecksLocked !== false;
  const enabled = !locked && (getSetting("update_checks_enabled") ?? true);
  const checking = s.phase === "checking";

  let status: string | null = null;
  if (checking) status = UPDATE_TEXT.checking;
  else if (s.problem) status = UPDATE_TEXT.problem[s.problem];
  else if (s.upToDate) status = UPDATE_TEXT.upToDate;
  else if (s.version) status = UPDATE_TEXT.ready(s.version);

  return (
    <SettingsGroup title="Updates">
      <ToggleSwitch
        checked={enabled}
        onChange={(on) => updateSetting("update_checks_enabled", on)}
        isUpdating={isUpdating("update_checks_enabled")}
        disabled={locked}
        label={UPDATE_TEXT.autoLabel}
        description={
          locked
            ? UPDATE_TEXT.lockedDescription
            : `${UPDATE_TEXT.autoDescription} ${UPDATE_TEXT.privacy}`
        }
        descriptionMode="inline"
        grouped={true}
      />
      <SettingContainer
        title={UPDATE_TEXT.checkNow}
        // The privacy note is already under the switch above.
        description={status ?? ""}
        descriptionMode="inline"
        grouped={true}
      >
        <Button
          size="sm"
          variant="secondary"
          disabled={
            locked ||
            checking ||
            s.phase === "downloading" ||
            s.phase === "installing"
          }
          onClick={() => void s.checkNow(true)}
        >
          {UPDATE_TEXT.checkNow}
        </Button>
      </SettingContainer>
    </SettingsGroup>
  );
};
