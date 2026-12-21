//! Teaching by voice: right after a word the user can say how it is spelled.
//!
//! ```text
//! "I asked clawed, no it's spelled C L A U D E, to help"   -> "I asked Claude to help"
//! "I asked clawed. Spell that C-L-A-U-D-E. It was good."   -> "I asked Claude. It was good."
//! "I asked clawed, no that's Claude with a C, to help"     -> "I asked Claude to help"
//! ```
//!
//! This is plain rules, no AI. A spelled word is a name, so its first letter is
//! a capital unless the user says "lowercase" (or "small"). "Capital G" makes
//! the next letter a capital, "double L" writes it twice, "all caps" makes the
//! whole word capitals, and the NATO alphabet (alpha, bravo, charlie ...) works
//! in place of letters.
//!
//! Safety, because a wrong fix would damage the user's words:
//! - Only a clear trigger counts: "no/nope/sorry/wait/actually ... it's / that's
//!   spelled ...", "spell that / it ...", or "that's X with a C". A sentence
//!   like "the code is spelled A B C" is left alone.
//! - The word that gets replaced must look like the spelled word (a small edit
//!   distance), and is searched only among the four words before the trigger.
//!   If nothing is close enough, the text is returned unchanged.

use super::tidy_entry;
use super::DictionaryEntry;

/// A fix made from a spelled correction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpelledFix {
    /// The whole text, with the wrong word fixed and the correction removed.
    pub text: String,
    /// The word as it was heard, lowercased ("clawed").
    pub heard: String,
    /// The spelling the user gave ("Claude").
    pub word: String,
}

impl SpelledFix {
    /// What to offer to remember.
    pub fn entry(&self) -> DictionaryEntry {
        tidy_entry(&DictionaryEntry::new(&self.word, &[&self.heard]))
            .unwrap_or_else(|| DictionaryEntry::new(&self.word, &[]))
    }
}

#[derive(Debug, Clone)]
struct Chunk {
    start: usize,
    end: usize,
    /// Lowercase, letters and inner apostrophes only.
    core: String,
}

fn chunks(text: &str) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push(make_chunk(text, s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(make_chunk(text, s, text.len()));
    }
    out
}

fn make_chunk(text: &str, start: usize, end: usize) -> Chunk {
    let raw = &text[start..end];
    let core: String = raw
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
        .replace('\u{2019}', "'");
    Chunk { start, end, core }
}

const NEGATORS: &[&str] = &[
    "no",
    "nope",
    "nah",
    "sorry",
    "wait",
    "actually",
    "oops",
    "correction",
    "please",
];

const NATO: &[(&str, char)] = &[
    ("alpha", 'a'),
    ("alfa", 'a'),
    ("bravo", 'b'),
    ("charlie", 'c'),
    ("delta", 'd'),
    ("echo", 'e'),
    ("foxtrot", 'f'),
    ("golf", 'g'),
    ("hotel", 'h'),
    ("india", 'i'),
    ("juliet", 'j'),
    ("juliett", 'j'),
    ("kilo", 'k'),
    ("lima", 'l'),
    ("mike", 'm'),
    ("november", 'n'),
    ("oscar", 'o'),
    ("papa", 'p'),
    ("quebec", 'q'),
    ("romeo", 'r'),
    ("sierra", 's'),
    ("tango", 't'),
    ("uniform", 'u'),
    ("victor", 'v'),
    ("whiskey", 'w'),
    ("whisky", 'w'),
    ("xray", 'x'),
    ("x-ray", 'x'),
    ("yankee", 'y'),
    ("zulu", 'z'),
];

/// Damerau-Levenshtein distance (adjacent swaps count once).
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// Whether `heard` could be a mis-hearing of `word`.
fn looks_like(heard_original: &str, word_original: &str) -> bool {
    let (heard, word) = (heard_original.to_lowercase(), word_original.to_lowercase());
    if heard.chars().count() < 2 {
        return false;
    }
    if heard == word {
        // The same letters in another case is still a fix ("nasa" to "NASA").
        return heard_original != word_original;
    }
    let distance = edit_distance(&heard, &word);
    let longest = heard.chars().count().max(word.chars().count());
    let allowed = 2.max((word.chars().count() * 3).div_ceil(5));
    distance <= allowed && distance < longest
}

/// Where the trigger starts and where the spelled letters begin.
struct Trigger {
    lead: usize,
    letters_from: usize,
}

fn find_trigger(cs: &[Chunk], from: usize) -> Option<Trigger> {
    for i in from..cs.len() {
        let core = cs[i].core.as_str();
        let prev = |k: usize| (i >= k).then(|| cs[i - k].core.as_str());
        let mut lead;
        let mut letters_from;
        if core == "spelled" || core == "spelt" {
            // "it's spelled", "that is spelled", "it was spelled".
            let pronoun_lead = match (prev(2), prev(1)) {
                (Some("it" | "that"), Some("is" | "was")) => Some(i - 2),
                (_, Some("it's" | "its" | "that's" | "thats")) => Some(i - 1),
                _ => None,
            };
            let Some(l) = pronoun_lead else {
                continue;
            };
            lead = l;
            letters_from = i + 1;
            if cs
                .get(letters_from)
                .is_some_and(|c| c.core == "as" || c.core == "like")
            {
                letters_from += 1;
            }
        } else if core == "spelling" && matches!(prev(0), Some(_)) {
            // "the spelling is C L A U D E"
            if !cs
                .get(i + 1)
                .is_some_and(|c| c.core == "is" || c.core == "was")
            {
                continue;
            }
            lead = if prev(1) == Some("the") { i - 1 } else { i };
            letters_from = i + 2;
        } else if core == "spell"
            && cs
                .get(i + 1)
                .is_some_and(|c| matches!(c.core.as_str(), "that" | "it" | "this"))
        {
            lead = i;
            letters_from = i + 2;
        } else {
            continue;
        }
        // Take the negator words in front into the trigger ("no wait, ...").
        while lead > 0 && NEGATORS.contains(&cs[lead - 1].core.as_str()) {
            lead -= 1;
        }
        if lead >= 2
            && cs[lead - 2].core == "i"
            && matches!(cs[lead - 1].core.as_str(), "mean" | "meant")
        {
            lead -= 2;
        }
        return Some(Trigger { lead, letters_from });
    }
    None
}

/// The letters the user spelled, starting at chunk `from`.
/// Returns the word and the index of the chunk after the last one used.
fn read_letters(text: &str, cs: &[Chunk], from: usize) -> Option<(String, usize)> {
    #[derive(Clone, Copy, PartialEq)]
    enum Pending {
        None,
        Upper,
        Lower,
    }
    let mut word: Vec<(char, Option<bool>)> = Vec::new(); // (letter, explicit upper?)
    let mut pending = Pending::None;
    let mut repeat = 1usize;
    let mut all_caps = false;
    let mut i = from;
    let mut used_to = from;
    let mut prev_raw_end_punct = false;
    while i < cs.len() {
        let raw = &text[cs[i].start..cs[i].end];
        let trimmed = raw.trim_end_matches(|c: char| ".,;!?:".contains(c));
        let core = cs[i].core.as_str();
        // "all caps" before the letters.
        if core == "all"
            && cs
                .get(i + 1)
                .is_some_and(|c| matches!(c.core.as_str(), "caps" | "capitals" | "uppercase"))
        {
            all_caps = true;
            i += 2;
            used_to = i;
            continue;
        }
        let mut consumed_modifier = true;
        match core {
            "capital" | "uppercase" | "upper" | "cap" => pending = Pending::Upper,
            "lowercase" | "lower" | "small" => pending = Pending::Lower,
            "case" if pending != Pending::None => {}
            "double" => repeat = 2,
            "triple" => repeat = 3,
            _ => consumed_modifier = false,
        }
        if consumed_modifier {
            i += 1;
            used_to = i;
            prev_raw_end_punct = false;
            continue;
        }
        // Letters, possibly joined with hyphens: "C-L-A-U-D-E".
        let parts: Vec<&str> = trimmed.split('-').filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            break;
        }
        // A lone "I" or "a" after a pause is the next word, not a letter.
        if word.len() >= 3 && (trimmed == "I" || trimmed == "a") && prev_raw_end_punct {
            break;
        }
        let mut chunk_letters: Vec<char> = Vec::new();
        let mut ok = true;
        for part in &parts {
            let mut chars = part.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => chunk_letters.push(c),
                _ => {
                    let lower = part.to_lowercase();
                    if let Some(&(_, c)) = NATO.iter().find(|(n, _)| *n == lower) {
                        chunk_letters.push(c);
                    } else if part.len() >= 2
                        && part.len() <= 12
                        && part.chars().all(|c| c.is_ascii_uppercase())
                    {
                        // Speech models often run fast-spoken letters into one
                        // capitals word: "C LAUDE".
                        chunk_letters.extend(part.chars());
                    } else {
                        match lower.as_str() {
                            "dash" | "hyphen" => chunk_letters.push('-'),
                            "apostrophe" => chunk_letters.push('\''),
                            "underscore" => chunk_letters.push('_'),
                            _ => ok = false,
                        }
                    }
                }
            }
        }
        if !ok {
            break;
        }
        for c in chunk_letters {
            let explicit = match pending {
                Pending::Upper => Some(true),
                Pending::Lower => Some(false),
                Pending::None => None,
            };
            for _ in 0..repeat {
                word.push((c, explicit));
            }
            pending = Pending::None;
            repeat = 1;
        }
        i += 1;
        used_to = i;
        prev_raw_end_punct = raw.len() > 2 && raw.ends_with(|c: char| ",;!?.".contains(c));
        // A sentence end after the letters closes the run ("... E. It was").
        if raw.len() > 2 && raw.ends_with(['.', '?', '!']) && !raw.contains('-') {
            break;
        }
        if raw.ends_with([',', ';', ':']) && word.len() >= 3 {
            // A comma after the letters ends the spelling too.
            if raw.len() > 2 || parts.len() > 1 {
                break;
            }
        }
    }
    if word.len() < 2 {
        // "spelled Claude": the speech model wrote the word out whole.
        let c = cs.get(from)?;
        let raw = text[c.start..c.end].trim_matches(|ch: char| !ch.is_alphanumeric());
        let plain = raw.chars().all(|ch| ch.is_alphabetic()) && raw.chars().count() >= 3;
        if plain && NATO.iter().all(|(n, _)| *n != c.core) {
            let mut chars = raw.chars();
            let first = chars.next()?.to_uppercase().collect::<String>();
            let rest: String = chars.collect();
            // Keep capitals the model gave; lowercase gets a leading capital.
            let word = if rest.chars().any(char::is_uppercase) || raw.chars().next()?.is_uppercase()
            {
                raw.to_string()
            } else {
                first + &rest
            };
            return Some((word, from + 1));
        }
        return None;
    }
    let mut out = String::new();
    for (n, (c, explicit)) in word.iter().enumerate() {
        let upper = match explicit {
            Some(u) => *u,
            None => all_caps || (n == 0 && c.is_alphabetic()),
        };
        if upper {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
    }
    Some((out, used_to))
}

/// The "that's Claude with a C" form. Returns the word, the first chunk used
/// (where "that's" or the word starts) and the index after the last one.
fn read_with_a_letter(text: &str, cs: &[Chunk], from: usize) -> Option<(String, usize, usize)> {
    for i in from..cs.len().saturating_sub(3) {
        if cs[i].core != "with" || !matches!(cs[i + 1].core.as_str(), "a" | "an") {
            continue;
        }
        let mut j = i + 2;
        let mut want_upper: Option<bool> = None;
        if matches!(
            cs[j].core.as_str(),
            "capital" | "uppercase" | "lowercase" | "small"
        ) {
            want_upper = Some(matches!(cs[j].core.as_str(), "capital" | "uppercase"));
            j += 1;
        }
        let letter_chunk = cs.get(j)?;
        let letter =
            text[letter_chunk.start..letter_chunk.end].trim_matches(|c: char| !c.is_alphanumeric());
        let mut letter_chars = letter.chars();
        let (Some(l), None) = (letter_chars.next(), letter_chars.next()) else {
            continue;
        };
        if !l.is_ascii_alphabetic() || i == 0 {
            continue;
        }
        let word_chunk = &cs[i - 1];
        let given =
            text[word_chunk.start..word_chunk.end].trim_matches(|c: char| !c.is_alphanumeric());
        if given.chars().count() < 2 || !given.chars().all(char::is_alphabetic) {
            continue;
        }
        let mut rest = given.chars();
        let first = rest.next()?;
        let first_upper = want_upper.unwrap_or_else(|| first.is_uppercase());
        let head: String = if first_upper {
            l.to_uppercase().collect()
        } else {
            l.to_lowercase().collect()
        };
        let word = head + rest.as_str();
        let mut start = i - 1;
        if start > 0
            && matches!(
                cs[start - 1].core.as_str(),
                "it's" | "its" | "that's" | "thats"
            )
        {
            start -= 1;
        }
        return Some((word, start, j + 1));
    }
    None
}

fn trailing_ender(raw: &str) -> Option<char> {
    raw.trim_end()
        .chars()
        .rev()
        .find(|c| ".?!".contains(*c))
        .filter(|_| raw.trim_end().ends_with(|c: char| ".?!".contains(c)))
}

/// Fixes one spelled correction in `text`, if there is one. See the module doc.
pub fn fix_spelled(text: &str) -> Option<SpelledFix> {
    let cs = chunks(text);
    let (word, lead, run_end) = if let Some(trigger) = find_trigger(&cs, 0) {
        let (word, end) = read_letters(text, &cs, trigger.letters_from)?;
        (word, trigger.lead, end)
    } else {
        let (word, start, end) = read_with_a_letter(text, &cs, 0)?;
        let mut lead = start;
        while lead > 0 && NEGATORS.contains(&cs[lead - 1].core.as_str()) {
            lead -= 1;
        }
        (word, lead, end)
    };
    if run_end <= lead || lead == 0 {
        return None;
    }
    // The wrong word (or up to three words that sound like one, such as
    // "git hub"): the closest of the four words before the trigger.
    let lowest = lead.saturating_sub(4);
    let mut best: Option<(usize, usize, usize, usize)> = None; // (distance, gap, start, end)
    for end in lowest..lead {
        for len in 1..=3usize {
            if end + 1 < lowest + len {
                continue;
            }
            let start = end + 1 - len;
            if cs[start..=end].iter().any(|c| c.core.is_empty()) {
                continue;
            }
            let joined: String = cs[start..=end]
                .iter()
                .map(|c| c.core.replace('\'', ""))
                .collect();
            if !looks_like(&joined, &word) {
                continue;
            }
            let key = (
                edit_distance(&joined.to_lowercase(), &word.to_lowercase()),
                lead - 1 - end,
                start,
                end,
            );
            // Closest first, then nearest the trigger, then the longer phrase.
            if best.is_none_or(|b| {
                (key.0, key.1, std::cmp::Reverse(len))
                    < (b.0, b.1, std::cmp::Reverse(b.3 + 1 - b.2))
            }) {
                best = Some(key);
            }
        }
    }
    let (_, _, target, target_end) = best?;
    let heard = cs[target..=target_end]
        .iter()
        .map(|c| c.core.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let target_raw = &text[cs[target].start..cs[target].end];
    let prefix: String = target_raw
        .chars()
        .take_while(|c| !c.is_alphanumeric())
        .collect();
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..cs[target].start]);
    out.push_str(&prefix);
    out.push_str(&word);
    if target_end + 1 < lead {
        // Words between the wrong word and the trigger stay.
        out.push(' ');
        out.push_str(
            text[cs[target_end + 1].start..cs[lead - 1].end].trim_end_matches([',', ';', ':']),
        );
    }
    let last = &cs[run_end - 1];
    if let Some(ender) = trailing_ender(&text[last.start..last.end]) {
        out.push(ender);
    }
    let rest = text[last.end..].trim_start();
    if !rest.is_empty() {
        out.push(' ');
        out.push_str(rest);
    }
    Some(SpelledFix {
        text: out,
        heard,
        word,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(text: &str) -> Option<(String, String, String)> {
        fix_spelled(text).map(|f| (f.text, f.heard, f.word))
    }

    fn text(text: &str) -> String {
        fix(text).map(|f| f.0).unwrap_or_else(|| text.to_string())
    }

    #[test]
    fn the_brief_example_no_its_spelled() {
        assert_eq!(
            fix("I asked clawed, no it's spelled C L A U D E, to help").unwrap(),
            (
                "I asked Claude to help".into(),
                "clawed".into(),
                "Claude".into()
            )
        );
    }

    #[test]
    fn spell_that_with_hyphens() {
        assert_eq!(
            text("Ask clawed. Spell that C-L-A-U-D-E. It was good."),
            "Ask Claude. It was good."
        );
    }

    #[test]
    fn with_a_c_form() {
        assert_eq!(
            text("I asked clawed, no that's Claude with a C, to help"),
            "I asked Claude to help"
        );
    }

    #[test]
    fn with_a_capital_letter_changes_the_first_letter() {
        assert_eq!(
            text("ask klaud no that's Claude with a capital C please"),
            "ask Claude please"
        );
    }

    #[test]
    fn periods_after_each_letter() {
        assert_eq!(
            text("Tell clawed no it's spelled C. L. A. U. D. E. thanks"),
            "Tell Claude. thanks"
        );
    }

    #[test]
    fn nato_alphabet() {
        assert_eq!(
            text("hello clawed, sorry it's spelled charlie lima alpha uniform delta echo"),
            "hello Claude"
        );
    }

    #[test]
    fn capital_and_double() {
        assert_eq!(
            text("push to git hub, no it's spelled capital G i t capital H u b"),
            "push to GitHub"
        );
        assert_eq!(
            text("meet hanna, no it's spelled H A double N A H"),
            "meet Hannah"
        );
    }

    #[test]
    fn all_caps_and_lowercase() {
        assert_eq!(
            text("use nasa no it's spelled all caps N A S A"),
            "use NASA"
        );
        assert_eq!(
            text("an iphone, no it's spelled lowercase i capital P h o n e"),
            "an iPhone"
        );
        assert_eq!(
            text("run cube ctl, spell that small k u b e c t l"),
            "run kubectl"
        );
    }

    #[test]
    fn names_get_a_capital_first_letter_by_default() {
        assert_eq!(text("ask jon no it's spelled J O H N"), "ask John");
    }

    #[test]
    fn the_wrong_word_can_be_a_few_words_back() {
        assert_eq!(
            text("ask clawed to help me, no it's spelled C L A U D E"),
            "ask Claude to help me"
        );
    }

    #[test]
    fn nothing_close_means_no_change() {
        let t = "the answer is yes, no it's spelled X Y Z";
        assert_eq!(fix(t), None);
    }

    #[test]
    fn a_plain_statement_about_spelling_is_left_alone() {
        assert_eq!(fix("the password is spelled A B C D E F"), None);
        assert_eq!(fix("my last name is Nguyen spelled N G U Y E N"), None);
        assert_eq!(fix("spelled C L A U D E"), None);
    }

    #[test]
    fn needs_at_least_two_letters() {
        assert_eq!(fix("ask clawed, no it's spelled C"), None);
    }

    #[test]
    fn a_word_written_out_is_taken_as_it_is() {
        assert_eq!(
            text("ask clawed, no it's spelled Claude to help"),
            "ask Claude to help"
        );
    }

    #[test]
    fn keeps_the_sentence_end() {
        assert_eq!(
            text("I love clawed no it's spelled C L A U D E."),
            "I love Claude."
        );
        assert_eq!(
            text("Do you know clawed? No it's spelled C L A U D E?"),
            "Do you know Claude?"
        );
    }

    #[test]
    fn learned_entry_has_the_heard_form() {
        let f = fix_spelled("ask clawed, no it's spelled C L A U D E").unwrap();
        assert_eq!(f.entry(), DictionaryEntry::new("Claude", &["clawed"]));
    }

    #[test]
    fn leading_punctuation_of_the_wrong_word_stays() {
        assert_eq!(
            text("ask (clawed) no it's spelled C L A U D E now"),
            "ask (Claude now"
        );
    }

    #[test]
    fn edit_distance_counts_swaps_once() {
        assert_eq!(edit_distance("clawed", "claude"), 2);
        assert_eq!(edit_distance("cloud", "claude"), 2);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("same", "same"), 0);
    }

    #[test]
    fn letters_run_together_by_the_speech_model() {
        // What a real speech model wrote for "C L A U D E".
        assert_eq!(
            text("ask clawed, no it is spelled C LAUDE. It was helpful."),
            "ask Claude. It was helpful."
        );
        assert_eq!(text("ask clawed no it's spelled CLAUDE"), "ask Claude");
        assert_eq!(
            text("push to git hub, no it's spelled capital G IT capital H UB"),
            "push to GitHub"
        );
    }

    #[test]
    fn a_lone_i_after_a_pause_is_not_a_letter() {
        assert_eq!(
            text("ask clawed no it's spelled C-L-A-U-D-E, I think so"),
            "ask Claude I think so"
        );
    }
}
