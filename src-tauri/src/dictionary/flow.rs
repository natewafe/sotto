//! Where the dictionary meets a dictation: once before the AI step and once
//! after it. See `actions::process_transcription_output`.

use super::{apply_to, spell, upsert, DictionaryEntry};
use crate::settings::{get_settings, write_settings, AppSettings};
use log::{debug, warn};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Event sent when a spelled fix teaches Sotto a word it could remember.
pub const SUGGESTION_EVENT: &str = "dictionary-suggestion";
/// Event sent when the dictionary's contents change (the page reloads).
pub const CHANGED_EVENT: &str = "dictionary-changed";

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub word: String,
    pub heard: String,
}

/// More than this many waiting offers are not useful; the oldest are dropped.
const MAX_SUGGESTIONS: usize = 20;

/// Spelled fixes ("no, it's spelled C L A U D E"), then the dictionary.
pub fn before_ai(app: &AppHandle, settings: &AppSettings, text: &str) -> String {
    if !settings.dictionary_enabled {
        return text.to_string();
    }
    let mut text = text.to_string();
    if settings.dictionary_spell_by_voice {
        for _ in 0..3 {
            let Some(fix) = spell::fix_spelled(&text) else {
                break;
            };
            debug!(
                "Spelled fix: heard a word, wrote {} instead",
                fix.word.len()
            );
            text = fix.text.clone();
            if settings.dictionary_offer_new_words {
                offer(app, &fix.entry());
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

/// The dictionary again, so the AI step cannot undo it.
pub fn after_ai(settings: &AppSettings, text: &str) -> String {
    apply_to(
        text,
        settings.dictionary_enabled,
        &settings.dictionary_entries,
        settings.dictionary_starter_pack,
    )
}

/// Offers to remember a word, once: not when it is already in the dictionary
/// or already waiting.
fn offer(app: &AppHandle, entry: &DictionaryEntry) {
    let mut settings = get_settings(app);
    let known = settings.dictionary_entries.iter().any(|e| {
        e.word == entry.word
            && entry
                .sounds_like
                .iter()
                .all(|f| e.sounds_like.iter().any(|g| g.eq_ignore_ascii_case(f)))
    });
    let waiting = settings
        .dictionary_suggestions
        .iter()
        .any(|e| e.word == entry.word && e.sounds_like == entry.sounds_like);
    if known || waiting {
        return;
    }
    settings.dictionary_suggestions.push(entry.clone());
    let excess = settings
        .dictionary_suggestions
        .len()
        .saturating_sub(MAX_SUGGESTIONS);
    settings.dictionary_suggestions.drain(..excess);
    write_settings(app, settings);
    let payload = Suggestion {
        word: entry.word.clone(),
        heard: entry.sounds_like.first().cloned().unwrap_or_default(),
    };
    if let Err(e) = app.emit(SUGGESTION_EVENT, payload) {
        warn!("Could not offer a dictionary word: {e}");
    }
}

/// Keeps a waiting offer: it becomes a dictionary entry.
pub fn accept_suggestion(app: &AppHandle, word: &str) -> bool {
    let mut settings = get_settings(app);
    let Some(at) = settings
        .dictionary_suggestions
        .iter()
        .position(|e| e.word == word)
    else {
        return false;
    };
    let entry = settings.dictionary_suggestions.remove(at);
    upsert(&mut settings.dictionary_entries, &entry);
    write_settings(app, settings);
    let _ = app.emit(CHANGED_EVENT, ());
    true
}

pub fn dismiss_suggestion(app: &AppHandle, word: &str) {
    let mut settings = get_settings(app);
    settings.dictionary_suggestions.retain(|e| e.word != word);
    write_settings(app, settings);
    let _ = app.emit(CHANGED_EVENT, ());
}
