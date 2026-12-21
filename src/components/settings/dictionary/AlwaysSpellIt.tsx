import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { useSettings } from "@/hooks/useSettings";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Input";

/**
 * "Always spell it this way" for one History entry: fix a word once, and the
 * dictionary spells it that way in every future dictation. Select the wrong
 * word in the text first and it is filled in for you.
 */
export const AlwaysSpellIt: React.FC = () => {
  const { t } = useTranslation();
  const { refreshSettings } = useSettings();
  const [open, setOpen] = useState(false);
  const [wrong, setWrong] = useState("");
  const [right, setRight] = useState("");

  const start = () => {
    const picked = window.getSelection()?.toString().trim() ?? "";
    // One word or a short phrase; anything longer is not a name.
    setWrong(picked.length > 0 && picked.length <= 60 ? picked : "");
    setRight("");
    setOpen(true);
  };

  const save = async () => {
    if (!wrong.trim() || !right.trim()) return;
    const result = await commands.dictionaryAlwaysSpell(wrong, right);
    if (result.status === "error") {
      notify({ title: result.error });
      return;
    }
    notify({
      title: t("dictionary.alwaysDone", { right: right.trim() }),
      level: "warning",
    });
    setOpen(false);
    await refreshSettings();
  };

  if (!open) {
    return (
      <button
        type="button"
        onMouseDown={(e) => e.preventDefault()}
        onClick={start}
        className="text-xs font-medium text-ink-3 hover:text-logo-primary cursor-pointer"
      >
        {t("dictionary.always")}
      </button>
    );
  }

  return (
    <div className="flex flex-wrap items-end gap-2 w-full">
      <label className="text-xs">
        <span className="block text-ink-3">{t("dictionary.alwaysWrong")}</span>
        <Input
          variant="compact"
          value={wrong}
          maxLength={80}
          onChange={(e) => setWrong(e.target.value)}
        />
      </label>
      <label className="text-xs">
        <span className="block text-ink-3">{t("dictionary.alwaysRight")}</span>
        <Input
          variant="compact"
          value={right}
          maxLength={80}
          onChange={(e) => setRight(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && save()}
        />
      </label>
      <Button
        size="sm"
        disabled={!wrong.trim() || !right.trim()}
        onClick={save}
      >
        {t("dictionary.add")}
      </Button>
      <Button size="sm" variant="secondary" onClick={() => setOpen(false)}>
        {t("dictionary.cancel")}
      </Button>
    </div>
  );
};
