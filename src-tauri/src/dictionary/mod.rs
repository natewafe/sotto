//! The dictionary: names and terms Sotto must spell your way.
//!
//! An entry is the right spelling ("Claude") and, optionally, the ways the
//! speech model tends to get it wrong ("clawed", "claud"). Every dictation is
//! run through the dictionary twice: once after speech-to-text, and again
//! after AI cleanup, so the cleanup cannot undo it.
//!
//! The rules are fixed, so the same text always gives the same result:
//! - Whole words only. "cloud" never changes inside "clouds" or "cloud-based".
//! - A "sounds like" form can be several words ("cloud code"); the longest
//!   match at a spot wins. Only plain spaces may sit between the words, so
//!   "cloud, code" does not match "cloud code".
//! - The right spelling matches itself in any case ("claude code" becomes
//!   "Claude Code"), so a cleanup model that lowercases it is put right.
//! - Case: a right spelling with a capital letter in it is written exactly.
//!   An all-lowercase one ("kubectl") follows what was heard: "Kubectl" at the
//!   start of a sentence, "KUBECTL" when it was shouted.
//! - Possessives follow: "clawed's" becomes "Claude's".
//!
//! The trap: a "sounds like" form that is also a real word ("cloud") changes
//! every "cloud". Nothing is guessed to avoid it; the user decides. Write the
//! phrase you really mean ("cloud code") instead of the bare word, or leave
//! the form out; `risky_forms` names the common words so the settings page
//! can warn before they are saved.

pub mod flow;
pub mod spell;
pub mod transfer;

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;

/// One dictionary entry, as stored in settings.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Type)]
pub struct DictionaryEntry {
    /// The right spelling.
    pub word: String,
    /// Wrong spellings or sounds the speech model produces for it.
    #[serde(default)]
    pub sounds_like: Vec<String>,
    /// An entry can be paused without deleting it.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl DictionaryEntry {
    pub fn new(word: &str, sounds_like: &[&str]) -> Self {
        Self {
            word: word.trim().to_string(),
            sounds_like: sounds_like.iter().map(|s| s.trim().to_string()).collect(),
            enabled: true,
        }
    }
}

/// One word of the text with where it sits.
#[derive(Debug, Clone, Copy)]
struct Tok {
    start: usize,
    end: usize,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Words are runs of letters and digits. An apostrophe, hyphen or dot between
/// two letters keeps one word together ("don't", "cloud-based", "node.js"), and
/// `+` or `#` directly after a letter or digit stays with it ("C++", "C#").
fn tokenize(text: &str) -> Vec<Tok> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_word_char(chars[i].1) {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut j = i + 1;
        while j < chars.len() {
            let c = chars[j].1;
            if is_word_char(c) {
                j += 1;
            } else if matches!(c, '\'' | '\u{2019}' | '-' | '.')
                && j + 1 < chars.len()
                && is_word_char(chars[j + 1].1)
            {
                j += 2;
            } else if matches!(c, '+' | '#')
                && !chars.get(j + 1).is_some_and(|&(_, n)| is_word_char(n))
            {
                j += 1;
            } else {
                break;
            }
        }
        let end = chars.get(j).map_or(text.len(), |&(b, _)| b);
        toks.push(Tok { start, end });
        i = j;
    }
    toks
}

/// A token without a trailing possessive, lowercased, and whether it had one.
fn lookup_key(word: &str) -> (String, &str) {
    for suffix in ["'s", "\u{2019}s"] {
        if let Some(core) = word.strip_suffix(suffix) {
            if !core.is_empty() {
                return (core.to_lowercase(), suffix);
            }
        }
    }
    (word.to_lowercase(), "")
}

/// The words of a form, lowercased; `None` when it holds anything but words
/// separated by spaces.
fn form_words(form: &str) -> Option<Vec<String>> {
    let toks = tokenize(form);
    if toks.is_empty() {
        return None;
    }
    let mut words = Vec::with_capacity(toks.len());
    let mut at = 0;
    for (n, t) in toks.iter().enumerate() {
        let gap = &form[at..t.start];
        let ok = if n == 0 {
            gap.trim().is_empty()
        } else {
            !gap.is_empty() && gap.chars().all(char::is_whitespace)
        };
        if !ok {
            return None;
        }
        words.push(form[t.start..t.end].to_lowercase());
        at = t.end;
    }
    form[at..].trim().is_empty().then_some(words)
}

#[derive(Debug, Clone)]
struct Rule {
    words: Vec<String>,
    replacement: String,
}

/// The entries compiled for fast lookup: rules grouped by their first word,
/// longest first. Hundreds of entries cost one hash lookup per word of text.
#[derive(Debug, Clone, Default)]
pub struct Matcher {
    by_first: HashMap<String, Vec<Rule>>,
    rules: usize,
}

impl Matcher {
    pub fn new(entries: &[DictionaryEntry]) -> Self {
        let mut by_first: HashMap<String, Vec<Rule>> = HashMap::new();
        let mut rules = 0;
        // The first entry to claim a form keeps it, so results never depend on
        // the order of equal-length rules.
        let mut claimed: HashMap<Vec<String>, ()> = HashMap::new();
        let mut add = |words: Vec<String>, replacement: &str| {
            if claimed.insert(words.clone(), ()).is_some() {
                return;
            }
            by_first.entry(words[0].clone()).or_default().push(Rule {
                words,
                replacement: replacement.to_string(),
            });
            rules += 1;
        };
        for entry in entries.iter().filter(|e| e.enabled) {
            let word = entry.word.trim();
            let Some(own) = form_words(word) else {
                continue;
            };
            // The right spelling in any case; a possessive is handled by the key.
            add(own, word);
            for form in &entry.sounds_like {
                if let Some(words) = form_words(form) {
                    add(words, word);
                }
            }
        }
        for rules in by_first.values_mut() {
            rules.sort_by_key(|r| std::cmp::Reverse(r.words.len()));
        }
        Self { by_first, rules }
    }

    pub fn is_empty(&self) -> bool {
        self.rules == 0
    }

    /// The text with every whole-word match replaced.
    pub fn apply(&self, text: &str) -> String {
        if self.is_empty() || text.is_empty() {
            return text.to_string();
        }
        let toks = tokenize(text);
        let keys: Vec<(String, &str)> = toks
            .iter()
            .map(|t| lookup_key(&text[t.start..t.end]))
            .collect();
        let mut out = String::with_capacity(text.len() + 16);
        let mut copied = 0; // text before this byte is already in `out`
        let mut i = 0;
        while i < toks.len() {
            let Some(rules) = self.by_first.get(&keys[i].0) else {
                i += 1;
                continue;
            };
            let hit = rules
                .iter()
                .find(|rule| self.rule_fits(rule, text, &toks, &keys, i));
            let Some(rule) = hit else {
                i += 1;
                continue;
            };
            let last = i + rule.words.len() - 1;
            let heard = &text[toks[i].start..toks[last].end];
            let (_, possessive) = &keys[last];
            let heard_core = &heard[..heard.len() - possessive.len()];
            out.push_str(&text[copied..toks[i].start]);
            out.push_str(&case_like(&rule.replacement, heard_core));
            out.push_str(possessive);
            copied = toks[last].end;
            i = last + 1;
        }
        out.push_str(&text[copied..]);
        out
    }

    fn rule_fits(
        &self,
        rule: &Rule,
        text: &str,
        toks: &[Tok],
        keys: &[(String, &str)],
        at: usize,
    ) -> bool {
        let n = rule.words.len();
        if at + n > toks.len() {
            return false;
        }
        for (k, want) in rule.words.iter().enumerate() {
            let got = &keys[at + k];
            // Only the last word may carry a possessive.
            let matches = if k + 1 == n {
                &got.0 == want
            } else {
                got.1.is_empty() && &got.0 == want
            };
            if !matches {
                return false;
            }
            if k > 0 {
                let gap = &text[toks[at + k - 1].end..toks[at + k].start];
                if gap.is_empty() || !gap.chars().all(char::is_whitespace) {
                    return false;
                }
            }
        }
        true
    }
}

/// Writes `right` the way it was heard: spelled exactly when it has a capital
/// letter inside it, otherwise in the case of what was said.
fn case_like(right: &str, heard: &str) -> String {
    if right.chars().any(char::is_uppercase) {
        return right.to_string();
    }
    let letters: Vec<char> = heard.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        right.to_uppercase()
    } else if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut chars = right.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    } else {
        right.to_string()
    }
}

/// Applies the dictionary when it is on. Built fresh per call: compiling a few
/// hundred entries takes microseconds, and it keeps settings changes instant.
pub fn apply_to(text: &str, enabled: bool, entries: &[DictionaryEntry], starter: bool) -> String {
    if !enabled {
        return text.to_string();
    }
    if starter {
        let mut all = entries.to_vec();
        all.extend(transfer::starter_pack());
        return Matcher::new(&all).apply(text);
    }
    Matcher::new(entries).apply(text)
}

/// The right spellings, for the AI cleanup prompt: the OpenWhispr model was
/// trained to read a "Custom Dictionary" list at the end of its prompt, and
/// with it the right spelling came out 11 times of 12 against 5 without
/// (scripts/dictionary_hint_bench.py). Empty when the dictionary is off.
pub fn hint_words(enabled: bool, entries: &[DictionaryEntry], starter: bool) -> Vec<String> {
    if !enabled {
        return Vec::new();
    }
    let pack = if starter {
        transfer::starter_pack()
    } else {
        Vec::new()
    };
    entries
        .iter()
        .chain(pack.iter())
        .filter(|e| e.enabled)
        .map(|e| e.word.clone())
        .collect()
}

/// Common words that, used as a bare "sounds like" form, would change every
/// ordinary use of the word. The settings page warns about these.
const COMMON_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "back", "be",
    "because", "been", "but", "by", "call", "can", "clear", "close", "cloud", "code", "come",
    "could", "day", "do", "down", "even", "first", "for", "from", "get", "give", "go", "good",
    "have", "he", "her", "here", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "just", "know", "like", "look", "make", "me", "more", "my", "new", "no", "not", "now", "of",
    "on", "one", "only", "open", "or", "other", "our", "out", "over", "people", "say", "see",
    "she", "so", "some", "take", "than", "that", "the", "their", "them", "then", "there", "they",
    "think", "this", "time", "to", "two", "up", "us", "use", "want", "was", "way", "we", "well",
    "what", "when", "which", "who", "will", "with", "work", "would", "year", "you", "your",
];

/// The forms of an entry that are single common words.
pub fn risky_forms(entry: &DictionaryEntry) -> Vec<String> {
    entry
        .sounds_like
        .iter()
        .filter(|form| {
            form_words(form).is_some_and(|w| w.len() == 1 && COMMON_WORDS.contains(&w[0].as_str()))
        })
        .cloned()
        .collect()
}

/// Cleans one entry from the settings page: trims, drops empty and repeated
/// forms and a form equal to the word itself. `None` when no word is left.
pub fn tidy_entry(entry: &DictionaryEntry) -> Option<DictionaryEntry> {
    let word = entry.word.split_whitespace().collect::<Vec<_>>().join(" ");
    if word.is_empty() || word.chars().count() > 80 {
        return None;
    }
    let mut seen: Vec<String> = vec![word.to_lowercase()];
    let mut sounds_like = Vec::new();
    for form in &entry.sounds_like {
        let form = form.split_whitespace().collect::<Vec<_>>().join(" ");
        let key = form.to_lowercase();
        if form.is_empty() || form.chars().count() > 80 || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        sounds_like.push(form);
    }
    Some(DictionaryEntry {
        word,
        sounds_like,
        enabled: entry.enabled,
    })
}

/// Adds or merges an entry: the same right spelling (any case) gains the new
/// forms. Returns whether the list changed.
pub fn upsert(entries: &mut Vec<DictionaryEntry>, new: &DictionaryEntry) -> bool {
    let Some(new) = tidy_entry(new) else {
        return false;
    };
    match entries
        .iter_mut()
        .find(|e| e.word.to_lowercase() == new.word.to_lowercase())
    {
        Some(existing) => {
            let before = existing.clone();
            existing.word = new.word;
            existing.enabled = true;
            existing.sounds_like.extend(new.sounds_like);
            *existing = tidy_entry(existing).unwrap_or(before.clone());
            *existing != before
        }
        None => {
            entries.push(new);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: &[(&str, &[&str])]) -> Matcher {
        let list: Vec<_> = entries
            .iter()
            .map(|(w, s)| DictionaryEntry::new(w, s))
            .collect();
        Matcher::new(&list)
    }

    #[test]
    fn replaces_a_sounds_like_form() {
        let m = dict(&[("Claude", &["clawed"])]);
        assert_eq!(m.apply("I asked clawed to help"), "I asked Claude to help");
    }

    #[test]
    fn matches_any_case_of_the_form() {
        let m = dict(&[("Claude", &["clawed"])]);
        assert_eq!(m.apply("Clawed said hi"), "Claude said hi");
        assert_eq!(m.apply("CLAWED said hi"), "Claude said hi");
    }

    #[test]
    fn the_right_spelling_fixes_its_own_case() {
        let m = dict(&[("Claude Code", &[])]);
        assert_eq!(m.apply("open claude code now"), "open Claude Code now");
    }

    #[test]
    fn never_changes_a_word_inside_another_word() {
        let m = dict(&[("Claude", &["cloud"])]);
        assert_eq!(
            m.apply("clouds and clouded skies"),
            "clouds and clouded skies"
        );
        assert_eq!(m.apply("a cloud-based tool"), "a cloud-based tool");
        assert_eq!(m.apply("overcloud"), "overcloud");
    }

    #[test]
    fn phrase_forms_match_only_with_plain_spaces_between() {
        let m = dict(&[("Claude Code", &["cloud code"])]);
        assert_eq!(m.apply("use cloud code today"), "use Claude Code today");
        assert_eq!(m.apply("use cloud, code today"), "use cloud, code today");
        assert_eq!(m.apply("use cloud   code today"), "use Claude Code today");
    }

    #[test]
    fn the_longest_phrase_wins() {
        let m = dict(&[("Claude", &["cloud"]), ("Claude Code", &["cloud code"])]);
        assert_eq!(m.apply("cloud code and cloud"), "Claude Code and Claude");
    }

    #[test]
    fn a_bare_common_word_is_the_users_choice_and_is_documented() {
        // The trap: with "cloud" as a form, every "cloud" changes.
        let bare = dict(&[("Claude", &["cloud"])]);
        assert_eq!(
            bare.apply("the cloud provider"),
            "the Claude provider",
            "a bare common word changes every use; the settings page warns"
        );
        // The way out: list the phrase you mean.
        let phrase = dict(&[("Claude Code", &["cloud code"])]);
        assert_eq!(phrase.apply("the cloud provider"), "the cloud provider");
        assert_eq!(phrase.apply("I use cloud code"), "I use Claude Code");
    }

    #[test]
    fn the_cleanup_prompt_hint_lists_the_right_spellings() {
        let mut off = DictionaryEntry::new("Hidden", &[]);
        off.enabled = false;
        let list = vec![DictionaryEntry::new("Claude", &["clawed"]), off];
        assert_eq!(hint_words(true, &list, false), vec!["Claude".to_string()]);
        assert!(hint_words(false, &list, false).is_empty());
        assert!(hint_words(true, &list, true).contains(&"GitHub".to_string()));
    }

    #[test]
    fn warns_about_common_words() {
        let e = DictionaryEntry::new("Claude", &["cloud", "clawed", "cloud code"]);
        assert_eq!(risky_forms(&e), vec!["cloud".to_string()]);
    }

    #[test]
    fn mixed_case_spellings_are_written_exactly() {
        let m = dict(&[("GitHub", &["get hub", "git hub"])]);
        assert_eq!(m.apply("push to get hub"), "push to GitHub");
        assert_eq!(m.apply("Git hub is down"), "GitHub is down");
        assert_eq!(m.apply("GIT HUB is down"), "GitHub is down");
    }

    #[test]
    fn a_lowercase_spelling_follows_the_case_heard() {
        let m = dict(&[("kubectl", &["cube control"])]);
        assert_eq!(m.apply("run cube control now"), "run kubectl now");
        assert_eq!(m.apply("Cube control first"), "Kubectl first");
        assert_eq!(m.apply("CUBE CONTROL"), "KUBECTL");
    }

    #[test]
    fn possessives_follow() {
        let m = dict(&[("Claude", &["clawed"])]);
        assert_eq!(m.apply("clawed's answer"), "Claude's answer");
        assert_eq!(m.apply("clawed\u{2019}s answer"), "Claude\u{2019}s answer");
    }

    #[test]
    fn punctuation_around_a_match_is_kept() {
        let m = dict(&[("Claude", &["clawed"])]);
        assert_eq!(
            m.apply("(clawed), \"clawed\"! clawed?"),
            "(Claude), \"Claude\"! Claude?"
        );
    }

    #[test]
    fn symbols_stay_with_their_word() {
        let m = dict(&[("C++", &["see plus plus", "c plus plus"])]);
        assert_eq!(m.apply("I write c plus plus daily"), "I write C++ daily");
        assert_eq!(m.apply("modern C++ is fine"), "modern C++ is fine");
        let m = dict(&[("C#", &["c sharp"])]);
        assert_eq!(m.apply("a c sharp app"), "a C# app");
    }

    #[test]
    fn dotted_names_are_one_word() {
        let m = dict(&[("Node.js", &["node js", "no js"])]);
        assert_eq!(m.apply("install node js"), "install Node.js");
        assert_eq!(m.apply("install node.js"), "install Node.js");
        let n = dict(&[("Node", &["no"])]);
        assert_eq!(n.apply("see node.js docs"), "see node.js docs");
    }

    #[test]
    fn non_ascii_words_work() {
        let m = dict(&[("Zoë", &["zoey", "zoe"])]);
        assert_eq!(m.apply("hi zoey, hello Zoe"), "hi Zoë, hello Zoë");
        assert_eq!(m.apply("Zoëy"), "Zoëy");
    }

    #[test]
    fn paused_entries_do_nothing() {
        let mut e = DictionaryEntry::new("Claude", &["clawed"]);
        e.enabled = false;
        assert_eq!(Matcher::new(&[e]).apply("clawed"), "clawed");
    }

    #[test]
    fn a_form_equal_to_another_entrys_form_goes_to_the_first() {
        let m = dict(&[("Claude", &["clod"]), ("Clod", &["clod"])]);
        // "Clod" claims its own spelling first only if listed first; here the
        // first entry's form "clod" wins.
        assert_eq!(m.apply("clod"), "Claude");
    }

    #[test]
    fn empty_dictionary_and_empty_text_are_untouched() {
        assert_eq!(
            Matcher::new(&[]).apply("anything at all"),
            "anything at all"
        );
        assert_eq!(dict(&[("A", &[])]).apply(""), "");
    }

    #[test]
    fn newlines_and_spacing_are_preserved() {
        let m = dict(&[("Claude", &["clawed"])]);
        assert_eq!(
            m.apply("one\n\nclawed\ttwo  three"),
            "one\n\nClaude\ttwo  three"
        );
    }

    #[test]
    fn is_idempotent() {
        let m = dict(&[
            ("Claude Code", &["cloud code", "clawed code"]),
            ("Claude", &["clawed"]),
        ]);
        let once = m.apply("I use clawed code and clawed");
        assert_eq!(m.apply(&once), once);
    }

    #[test]
    fn the_second_pass_repairs_what_cleanup_did() {
        let m = dict(&[("Claude Code", &["cloud code"])]);
        let spoken = m.apply("open cloud code");
        assert_eq!(spoken, "open Claude Code");
        // A cleanup model that lowercases the name.
        let cleaned = "Open claude code.";
        assert_eq!(m.apply(cleaned), "Open Claude Code.");
    }

    #[test]
    fn digits_and_underscores_are_part_of_words() {
        let m = dict(&[("GPT-5", &["gpt five", "gpt 5"])]);
        assert_eq!(m.apply("use gpt five now"), "use GPT-5 now");
        assert_eq!(m.apply("use gpt 5 now"), "use GPT-5 now");
        assert_eq!(m.apply("gpt 50"), "gpt 50");
    }

    #[test]
    fn hundreds_of_entries_are_fast() {
        let entries: Vec<_> = (0..600)
            .map(|i| {
                DictionaryEntry::new(
                    &format!("Name{i}"),
                    &[&format!("nayme {i}"), &format!("nam{i}")],
                )
            })
            .collect();
        let m = Matcher::new(&entries);
        let text = "nayme 599 and nam300 said hello ".repeat(400);
        let started = std::time::Instant::now();
        let out = m.apply(&text);
        assert!(out.starts_with("Name599 and Name300 said hello"));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(250),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn tidy_entry_cleans_input() {
        let e = DictionaryEntry {
            word: "  Claude  ".into(),
            sounds_like: vec![
                "clawed".into(),
                "Clawed".into(),
                " ".into(),
                "claude".into(),
            ],
            enabled: true,
        };
        let t = tidy_entry(&e).unwrap();
        assert_eq!(t.word, "Claude");
        assert_eq!(t.sounds_like, vec!["clawed".to_string()]);
        assert!(tidy_entry(&DictionaryEntry::new("   ", &[])).is_none());
    }

    #[test]
    fn upsert_merges_forms_into_the_same_word() {
        let mut list = vec![DictionaryEntry::new("Claude", &["clawed"])];
        assert!(upsert(
            &mut list,
            &DictionaryEntry::new("Claude", &["claud"])
        ));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].sounds_like, vec!["clawed", "claud"]);
        assert!(!upsert(
            &mut list,
            &DictionaryEntry::new("Claude", &["claud"])
        ));
    }

    #[test]
    fn apply_to_respects_the_switch_and_the_starter_pack() {
        let list = vec![DictionaryEntry::new("Sotto", &["soto"])];
        assert_eq!(apply_to("soto", false, &list, false), "soto");
        assert_eq!(apply_to("soto", true, &list, false), "Sotto");
        assert_eq!(
            apply_to("open ai and chat gpt", true, &list, false),
            "open ai and chat gpt"
        );
        assert_eq!(
            apply_to("open ai and chat gpt", true, &list, true),
            "OpenAI and ChatGPT"
        );
    }
}
