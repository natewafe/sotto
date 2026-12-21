import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { Pencil, Trash2 } from "lucide-react";
import { commands, type DictionaryEntry } from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { useSettings } from "@/hooks/useSettings";
import { isComposingKeyEvent } from "@/lib/utils/keyboard";
import { Alert } from "../../ui/Alert";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Input";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { ToggleSwitch } from "../../ui/ToggleSwitch";
import { splitForms } from "./forms";

/** Downloads text as a file the user picks a place for. */
const downloadText = (name: string, text: string, type: string) => {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};

/**
 * The Dictionary page: names and terms Sotto must spell your way. Everything
 * is stored on this computer. Self-contained: mount it as a settings section.
 */
export const DictionarySettings: React.FC = () => {
  const { t } = useTranslation();
  const { settings, refreshSettings } = useSettings();
  const [word, setWord] = useState("");
  const [forms, setForms] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  const [risky, setRisky] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const [sample, setSample] = useState("");
  const [tried, setTried] = useState<string | null>(null);
  const [starter, setStarter] = useState<DictionaryEntry[]>([]);
  const fileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const stop = listen("dictionary-changed", () => refreshSettings());
    commands.dictionaryStarterPack().then(setStarter);
    return () => {
      stop.then((fn) => fn());
    };
  }, [refreshSettings]);

  const entries = settings?.dictionary_entries ?? [];
  const suggestions = settings?.dictionary_suggestions ?? [];
  const enabled = settings?.dictionary_enabled ?? true;
  const starterOn = settings?.dictionary_starter_pack ?? false;
  const byVoice = settings?.dictionary_spell_by_voice ?? true;
  const offers = settings?.dictionary_offer_new_words ?? true;

  const setOptions = useCallback(
    async (next: Partial<Record<string, boolean>>) => {
      await commands.dictionarySetOptions(
        next.enabled ?? enabled,
        next.starterPack ?? starterOn,
        next.byVoice ?? byVoice,
        next.offers ?? offers,
      );
      await refreshSettings();
    },
    [enabled, starterOn, byVoice, offers, refreshSettings],
  );

  const save = async (confirmed: boolean) => {
    const entry: DictionaryEntry = {
      word: word.trim(),
      sounds_like: splitForms(forms),
      enabled: true,
    };
    if (!entry.word) return;
    if (!confirmed) {
      const found = await commands.dictionaryRiskyForms(entry);
      if (found.length > 0) {
        setRisky(found);
        return;
      }
    }
    const result = await commands.dictionarySaveEntry(entry, editing);
    if (result.status === "error") {
      notify({ title: result.error });
      return;
    }
    setWord("");
    setForms("");
    setEditing(null);
    setRisky([]);
    await refreshSettings();
  };

  const edit = (entry: DictionaryEntry) => {
    setWord(entry.word);
    setForms((entry.sounds_like ?? []).join(", "));
    setEditing(entry.word);
    setRisky([]);
  };

  const remove = async (entry: DictionaryEntry) => {
    await commands.dictionaryDeleteEntry(entry.word);
    await refreshSettings();
  };

  const pause = async (entry: DictionaryEntry) => {
    await commands.dictionarySaveEntry(
      { ...entry, enabled: !entry.enabled },
      entry.word,
    );
    await refreshSettings();
  };

  const onImport = async (file: File | undefined) => {
    if (!file) return;
    const content = await file.text();
    const result = await commands.dictionaryImport(file.name, content);
    if (result.status === "error") {
      notify({ title: result.error });
    } else {
      notify({
        title: t("dictionary.imported", { count: result.data.added }),
        level: "warning",
      });
      await refreshSettings();
    }
    if (fileInput.current) fileInput.current.value = "";
  };

  const tryIt = async (value: string) => {
    setSample(value);
    setTried(value.trim() ? await commands.dictionaryTry(value) : null);
  };

  const shown = useMemo(() => {
    const q = filter.trim().toLowerCase();
    return entries.filter(
      (e) =>
        !q ||
        e.word.toLowerCase().includes(q) ||
        (e.sounds_like ?? []).some((f) => f.toLowerCase().includes(q)),
    );
  }, [entries, filter]);

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <SettingsGroup title={t("dictionary.title")}>
        <ToggleSwitch
          checked={enabled}
          onChange={(on) => setOptions({ enabled: on })}
          label={t("dictionary.enable")}
          description={t("dictionary.enableDescription")}
          descriptionMode="inline"
          grouped={true}
        />
        {enabled && (
          <>
            <ToggleSwitch
              checked={byVoice}
              onChange={(on) => setOptions({ byVoice: on })}
              label={t("dictionary.byVoice")}
              description={t("dictionary.byVoiceDescription")}
              descriptionMode="inline"
              grouped={true}
            />
            <ToggleSwitch
              checked={offers}
              onChange={(on) => setOptions({ offers: on })}
              disabled={!byVoice}
              label={t("dictionary.offers")}
              description={t("dictionary.offersDescription")}
              descriptionMode="inline"
              grouped={true}
            />
            <ToggleSwitch
              checked={starterOn}
              onChange={(on) => setOptions({ starterPack: on })}
              label={t("dictionary.starter")}
              description={t("dictionary.starterDescription", {
                words: starter
                  .slice(0, 8)
                  .map((e) => e.word)
                  .join(", "),
              })}
              descriptionMode="inline"
              grouped={true}
            />
          </>
        )}
      </SettingsGroup>

      {enabled && suggestions.length > 0 && (
        <SettingsGroup
          title={t("dictionary.suggestionsTitle")}
          description={t("dictionary.suggestionsDescription")}
        >
          {suggestions.map((s) => (
            <div
              key={s.word}
              className="flex items-center justify-between gap-3 px-4 py-3"
            >
              <span className="text-sm">
                <strong>{s.word}</strong>
                <span className="text-mid-gray">
                  {" "}
                  ← {(s.sounds_like ?? []).join(", ")}
                </span>
              </span>
              <span className="flex gap-2">
                <Button
                  size="sm"
                  onClick={async () => {
                    await commands.dictionaryAcceptSuggestion(s.word);
                    await refreshSettings();
                  }}
                >
                  {t("dictionary.suggestionAdd")}
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={async () => {
                    await commands.dictionaryDismissSuggestion(s.word);
                    await refreshSettings();
                  }}
                >
                  {t("dictionary.suggestionDismiss")}
                </Button>
              </span>
            </div>
          ))}
        </SettingsGroup>
      )}

      {enabled && (
        <SettingsGroup
          title={editing ? t("dictionary.editTitle") : t("dictionary.addTitle")}
        >
          <div className="px-4 py-3 space-y-3">
            <label className="block text-sm">
              <span className="font-medium">{t("dictionary.wordLabel")}</span>
              <Input
                className="w-full mt-1"
                value={word}
                placeholder={t("dictionary.wordPlaceholder")}
                maxLength={80}
                onChange={(e) => {
                  setWord(e.target.value);
                  setRisky([]);
                }}
                onKeyDown={(e) => {
                  if (isComposingKeyEvent(e.nativeEvent)) return;
                  if (e.key === "Enter") save(false);
                }}
              />
            </label>
            <label className="block text-sm">
              <span className="font-medium">{t("dictionary.formsLabel")}</span>
              <Input
                className="w-full mt-1"
                value={forms}
                placeholder={t("dictionary.formsPlaceholder")}
                onChange={(e) => {
                  setForms(e.target.value);
                  setRisky([]);
                }}
                onKeyDown={(e) => {
                  if (isComposingKeyEvent(e.nativeEvent)) return;
                  if (e.key === "Enter") save(false);
                }}
              />
              <span className="text-xs text-mid-gray">
                {t("dictionary.formsHelp")}
              </span>
            </label>
            {risky.length > 0 && (
              <Alert variant="warning" contained>
                {t("dictionary.risky", { forms: risky.join(", ") })}
              </Alert>
            )}
            <div className="flex gap-2">
              <Button
                size="sm"
                disabled={!word.trim()}
                onClick={() => save(risky.length > 0)}
              >
                {risky.length > 0
                  ? t("dictionary.addAnyway")
                  : editing
                    ? t("dictionary.save")
                    : t("dictionary.add")}
              </Button>
              {(editing || risky.length > 0 || word || forms) && (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setWord("");
                    setForms("");
                    setEditing(null);
                    setRisky([]);
                  }}
                >
                  {t("dictionary.cancel")}
                </Button>
              )}
            </div>
          </div>
        </SettingsGroup>
      )}

      {enabled && (
        <SettingsGroup
          title={t("dictionary.listTitle", { count: entries.length })}
        >
          {entries.length === 0 ? (
            <p className="px-4 py-3 text-sm text-mid-gray">
              {t("dictionary.empty")}
            </p>
          ) : (
            <>
              {entries.length > 8 && (
                <div className="px-4 py-2">
                  <Input
                    className="w-full"
                    value={filter}
                    placeholder={t("dictionary.search")}
                    onChange={(e) => setFilter(e.target.value)}
                  />
                </div>
              )}
              {shown.map((e) => (
                <div
                  key={e.word}
                  className="flex items-center justify-between gap-3 px-4 py-2"
                >
                  <span
                    className={`text-sm ${e.enabled ? "" : "opacity-50 line-through"}`}
                  >
                    <strong>{e.word}</strong>
                    {(e.sounds_like ?? []).length > 0 && (
                      <span className="text-mid-gray">
                        {" "}
                        ← {(e.sounds_like ?? []).join(", ")}
                      </span>
                    )}
                  </span>
                  <span className="flex gap-1 shrink-0">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => pause(e)}
                      aria-label={t(
                        e.enabled ? "dictionary.pause" : "dictionary.resume",
                      )}
                    >
                      {t(e.enabled ? "dictionary.pause" : "dictionary.resume")}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => edit(e)}
                      aria-label={t("dictionary.edit")}
                    >
                      <Pencil size={14} />
                    </Button>
                    <Button
                      size="sm"
                      variant="danger-ghost"
                      onClick={() => remove(e)}
                      aria-label={t("dictionary.remove")}
                    >
                      <Trash2 size={14} />
                    </Button>
                  </span>
                </div>
              ))}
            </>
          )}
          <div className="flex flex-wrap gap-2 px-4 py-3">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => fileInput.current?.click()}
            >
              {t("dictionary.import")}
            </Button>
            <input
              ref={fileInput}
              type="file"
              accept=".txt,.csv,text/plain,text/csv"
              className="hidden"
              onChange={(e) => onImport(e.target.files?.[0])}
            />
            <Button
              size="sm"
              variant="secondary"
              disabled={entries.length === 0}
              onClick={async () =>
                downloadText(
                  "sotto-dictionary.txt",
                  await commands.dictionaryExport(false),
                  "text/plain",
                )
              }
            >
              {t("dictionary.exportText")}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={entries.length === 0}
              onClick={async () =>
                downloadText(
                  "sotto-dictionary.csv",
                  await commands.dictionaryExport(true),
                  "text/csv",
                )
              }
            >
              {t("dictionary.exportCsv")}
            </Button>
          </div>
        </SettingsGroup>
      )}

      {enabled && (
        <SettingsGroup title={t("dictionary.tryTitle")}>
          <div className="px-4 py-3 space-y-2">
            <Input
              className="w-full"
              value={sample}
              placeholder={t("dictionary.tryPlaceholder")}
              onChange={(e) => tryIt(e.target.value)}
            />
            {tried !== null && (
              <p className="text-sm">
                <span className="text-mid-gray">
                  {t("dictionary.tryResult")}
                </span>{" "}
                <strong data-testid="dictionary-try-result">{tried}</strong>
              </p>
            )}
          </div>
        </SettingsGroup>
      )}

      <SettingsGroup title={t("dictionary.howTitle")}>
        <div className="px-4 py-3 space-y-2 text-sm text-mid-gray">
          <p>{t("dictionary.howSpell")}</p>
          <p>{t("dictionary.howTrap")}</p>
        </div>
      </SettingsGroup>
    </div>
  );
};
