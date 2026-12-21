import React from "react";
import { LanguageSelector } from "../LanguageSelector";
import { TranslateToEnglish } from "../TranslateToEnglish";
import { useModelStore } from "../../../stores/modelStore";
import type { ModelInfo } from "@/bindings";

/**
 * The rows that depend on the speech model in use: which language to listen
 * for, and translating into English. They sit inside the Language group (no
 * group of their own), and nothing shows when the model has neither.
 */
export const ModelSettingsCard: React.FC = () => {
  const { currentModel, models } = useModelStore();

  const currentModelInfo = models.find((m: ModelInfo) => m.id === currentModel);
  if (!currentModel || !currentModelInfo) return null;

  const showLanguageSelector =
    currentModelInfo.supports_language_selection ?? false;
  const supportsTranslation = currentModelInfo.supports_translation ?? false;

  return (
    <>
      {showLanguageSelector && (
        <LanguageSelector
          descriptionMode="inline"
          grouped={true}
          modelId={currentModelInfo.id}
          supportedLanguages={currentModelInfo.supported_languages}
        />
      )}
      {supportsTranslation && (
        <TranslateToEnglish descriptionMode="inline" grouped={true} />
      )}
    </>
  );
};
