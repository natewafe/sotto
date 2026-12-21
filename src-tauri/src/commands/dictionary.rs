//! Commands behind the Dictionary page.

use crate::dictionary::{
    self, apply_to, flow, risky_forms, spell, tidy_entry, transfer, DictionaryEntry,
};
use crate::settings::{get_settings, write_settings};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Emitter};

/// Most entries Sotto keeps; far more than anyone types by hand.
const MAX_ENTRIES: usize = 5000;

fn changed(app: &AppHandle) {
    let _ = app.emit(flow::CHANGED_EVENT, ());
}

/// Adds an entry, or replaces the one named `replaces` (an edit, or a rename).
#[tauri::command]
#[specta::specta]
pub fn dictionary_save_entry(
    app: AppHandle,
    entry: DictionaryEntry,
    replaces: Option<String>,
) -> Result<(), String> {
    let entry = tidy_entry(&entry).ok_or("Type the word as it should be spelled.")?;
    let mut settings = get_settings(&app);
    if let Some(old) = replaces {
        settings
            .dictionary_entries
            .retain(|e| !e.word.eq_ignore_ascii_case(&old));
    }
    let existing = settings
        .dictionary_entries
        .iter()
        .position(|e| e.word.eq_ignore_ascii_case(&entry.word));
    match existing {
        Some(at) => settings.dictionary_entries[at] = entry,
        None => {
            if settings.dictionary_entries.len() >= MAX_ENTRIES {
                return Err("The dictionary is full.".into());
            }
            settings.dictionary_entries.push(entry);
        }
    }
    write_settings(&app, settings);
    changed(&app);
    Ok(())
}

/// "Always spell it this way": from History or a dictation. Adds the wrong
/// form to the right word (new or existing).
#[tauri::command]
#[specta::specta]
pub fn dictionary_always_spell(app: AppHandle, wrong: String, right: String) -> Result<(), String> {
    let entry = tidy_entry(&DictionaryEntry::new(&right, &[wrong.trim()]))
        .ok_or("Type the word as it should be spelled.")?;
    let mut settings = get_settings(&app);
    if settings.dictionary_entries.len() >= MAX_ENTRIES {
        return Err("The dictionary is full.".into());
    }
    dictionary::upsert(&mut settings.dictionary_entries, &entry);
    write_settings(&app, settings);
    changed(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn dictionary_delete_entry(app: AppHandle, word: String) {
    let mut settings = get_settings(&app);
    settings
        .dictionary_entries
        .retain(|e| !e.word.eq_ignore_ascii_case(&word));
    write_settings(&app, settings);
    changed(&app);
}

#[tauri::command]
#[specta::specta]
pub fn dictionary_set_options(
    app: AppHandle,
    enabled: bool,
    starter_pack: bool,
    spell_by_voice: bool,
    offer_new_words: bool,
) {
    let mut settings = get_settings(&app);
    settings.dictionary_enabled = enabled;
    settings.dictionary_starter_pack = starter_pack;
    settings.dictionary_spell_by_voice = spell_by_voice;
    settings.dictionary_offer_new_words = offer_new_words;
    write_settings(&app, settings);
    changed(&app);
}

#[tauri::command]
#[specta::specta]
pub fn dictionary_accept_suggestion(app: AppHandle, word: String) -> bool {
    flow::accept_suggestion(&app, &word)
}

#[tauri::command]
#[specta::specta]
pub fn dictionary_dismiss_suggestion(app: AppHandle, word: String) {
    flow::dismiss_suggestion(&app, &word)
}

/// The forms of an entry that are ordinary words: the page warns before saving.
#[tauri::command]
#[specta::specta]
pub fn dictionary_risky_forms(entry: DictionaryEntry) -> Vec<String> {
    risky_forms(&entry)
}

/// The words in the "AI tools" starter pack, for the page to show.
#[tauri::command]
#[specta::specta]
pub fn dictionary_starter_pack() -> Vec<DictionaryEntry> {
    transfer::starter_pack()
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImportSummary {
    pub added: u32,
    pub skipped: u32,
}

/// Imports the contents of a text or CSV file the user picked.
#[tauri::command]
#[specta::specta]
pub fn dictionary_import(
    app: AppHandle,
    file_name: String,
    content: String,
) -> Result<ImportSummary, String> {
    let imported = transfer::parse(&file_name, &content)?;
    let mut settings = get_settings(&app);
    let mut added = 0u32;
    for entry in &imported.entries {
        if settings.dictionary_entries.len() >= MAX_ENTRIES {
            break;
        }
        if dictionary::upsert(&mut settings.dictionary_entries, entry) {
            added += 1;
        }
    }
    write_settings(&app, settings);
    changed(&app);
    Ok(ImportSummary {
        added,
        skipped: imported.skipped as u32,
    })
}

/// The dictionary as the text of a `.txt` or `.csv` file.
#[tauri::command]
#[specta::specta]
pub fn dictionary_export(app: AppHandle, csv: bool) -> String {
    let entries = get_settings(&app).dictionary_entries;
    if csv {
        transfer::export_csv(&entries)
    } else {
        transfer::export_text(&entries)
    }
}

/// "Try it": what a dictation would come out as, spelled fixes included.
#[tauri::command]
#[specta::specta]
pub fn dictionary_try(app: AppHandle, text: String) -> String {
    let settings = get_settings(&app);
    if !settings.dictionary_enabled {
        return text;
    }
    let mut text = text;
    if settings.dictionary_spell_by_voice {
        for _ in 0..3 {
            match spell::fix_spelled(&text) {
                Some(fix) => text = fix.text,
                None => break,
            }
        }
    }
    apply_to(
        &text,
        true,
        &settings.dictionary_entries,
        settings.dictionary_starter_pack,
    )
}
