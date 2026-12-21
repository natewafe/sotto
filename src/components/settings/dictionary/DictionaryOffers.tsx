import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { commands } from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { useSettings } from "@/hooks/useSettings";

/**
 * Listens for "you spelled a word out" and offers once, without getting in the
 * way of typing, to remember it. Mount once, anywhere in the main window.
 */
export const DictionaryOffers: React.FC = () => {
  const { t } = useTranslation();
  const { refreshSettings } = useSettings();

  useEffect(() => {
    const stop = listen<{ word: string; heard: string }>(
      "dictionary-suggestion",
      ({ payload }) => {
        notify({
          title: t("dictionary.offerTitle", { word: payload.word }),
          detail: t("dictionary.offerDetail", {
            heard: payload.heard,
            word: payload.word,
          }),
          level: "warning",
          key: `dictionary-offer-${payload.word}`,
          action: {
            label: t("dictionary.suggestionAdd"),
            onClick: async () => {
              await commands.dictionaryAcceptSuggestion(payload.word);
              await refreshSettings();
            },
          },
        });
      },
    );
    return () => {
      stop.then((fn) => fn());
    };
  }, [t, refreshSettings]);

  return null;
};
