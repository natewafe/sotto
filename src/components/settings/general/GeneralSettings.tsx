import React from "react";
import { useTranslation } from "react-i18next";
import { type } from "@tauri-apps/plugin-os";
import { AiCleanupSetting } from "../AiCleanupSetting";
import { AutostartToggle } from "../AutostartToggle";
import { AppLanguageSelector } from "../AppLanguageSelector";
import { MicrophoneSelector } from "../MicrophoneSelector";
import { ShortcutInput } from "../ShortcutInput";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { OutputDeviceSelector } from "../OutputDeviceSelector";
import { ShortcutActivationSetting } from "../ShortcutActivation";
import { AudioFeedback } from "../AudioFeedback";
import { useSettings } from "../../../hooks/useSettings";
import { VolumeSlider } from "../VolumeSlider";
import { MuteWhileRecording } from "../MuteWhileRecording";
import { ModelSettingsCard } from "./ModelSettingsCard";
import { PreferredLanguages } from "../PreferredLanguages";
import { ThemeSelector } from "../ThemeSelector";
import { ChineseScriptSetting } from "../ChineseScript";
import { isChinese } from "@/lib/utils/languageSuggestions";
import { isStudentEdition } from "@/lib/edition";
import { StylePromptSlot } from "../../slots";

/**
 * Settings: only what a person needs day to day, in the order they think of it.
 * Anything technical lives under Advanced.
 */
export const GeneralSettings: React.FC = () => {
  const { t } = useTranslation();
  const { audioFeedbackEnabled, getSetting } = useSettings();
  const isLinux = type() === "linux";
  // Only for Chinese speakers, or anyone who already picked a script.
  const speaksChinese =
    (getSetting("spoken_languages") ?? []).some(isChinese) ||
    (getSetting("chinese_script") ?? "as_transcribed") !== "as_transcribed";
  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <h1 className="sr-only">{t("sidebar.general")}</h1>
      <SettingsGroup title={t("settings.general.title")}>
        <ShortcutInput
          shortcutId="transcribe"
          descriptionMode="inline"
          grouped={true}
        />
        <ShortcutActivationSetting descriptionMode="inline" grouped={true} />
        {/* Cancel shortcut remains hidden on Linux because of dynamic shortcut instability. */}
        {!isLinux && (
          <ShortcutInput
            shortcutId="cancel"
            descriptionMode="inline"
            grouped={true}
          />
        )}
      </SettingsGroup>
      {/* Public build: the Style card (As spoken / Clean up / Prompt) is the one
          AI cleanup control. Nathan's build also keeps the older card, which
          has the cleanup model picker. */}
      {!isStudentEdition && <AiCleanupSetting />}
      <StylePromptSlot />
      <SettingsGroup title={t("settings.sound.title")}>
        <MicrophoneSelector descriptionMode="inline" grouped={true} />
        <MuteWhileRecording descriptionMode="inline" grouped={true} />
        <AudioFeedback descriptionMode="inline" grouped={true} />
        <OutputDeviceSelector
          descriptionMode="inline"
          grouped={true}
          disabled={!audioFeedbackEnabled}
        />
        <VolumeSlider disabled={!audioFeedbackEnabled} />
      </SettingsGroup>
      <SettingsGroup title={t("settings.languages.title")}>
        <PreferredLanguages descriptionMode="inline" grouped={true} />
        {speaksChinese && (
          <ChineseScriptSetting descriptionMode="tooltip" grouped={true} />
        )}
        <ModelSettingsCard />
      </SettingsGroup>
      <SettingsGroup title={t("settings.general.appGroup")}>
        <AutostartToggle descriptionMode="inline" grouped={true} />
        <ThemeSelector descriptionMode="inline" grouped={true} />
        <AppLanguageSelector descriptionMode="inline" grouped={true} />
      </SettingsGroup>
    </div>
  );
};
