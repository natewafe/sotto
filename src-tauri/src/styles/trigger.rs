//! The spoken trigger: "prompt mode, write me a function that ..." at the very
//! start of a dictation turns Prompt mode on for that dictation only.
//!
//! Only the exact words "prompt mode" count, and only first. To keep a real
//! sentence that starts with them ("Prompt mode is the feature I want to
//! describe") from being swallowed, the trigger is ignored when the next word
//! makes it a statement about prompt mode. The trigger can be switched off in
//! settings.

/// Words that, right after "prompt mode", show the speaker is talking about it.
const STATEMENT_WORDS: &[&str] = &[
    "is", "was", "are", "were", "means", "has", "have", "can", "will", "should", "would", "does",
    "doesn't", "isn't", "uses", "needs", "works", "seems", "feels", "looks",
];

/// If the text starts with the trigger, the rest of it (without the trigger and
/// the punctuation after it). `None` when there is no trigger, or nothing
/// follows it (the words are then kept).
pub fn strip_prompt_trigger(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let lower: String = trimmed.chars().take(40).collect::<String>().to_lowercase();
    // "Prompt mode", "prompt-mode", "prompt mode:" ...
    let rest_start = ["prompt mode", "prompt-mode", "promptmode"]
        .iter()
        .find(|t| lower.starts_with(**t))
        .map(|t| t.len())?;
    // Byte offsets of the lowercase prefix equal the original's for ASCII.
    let after = trimmed.get(rest_start..)?;
    // A longer word that merely starts with it ("prompt modes") is not it.
    if after.chars().next().is_some_and(char::is_alphanumeric) {
        return None;
    }
    let rest = after
        .trim_start_matches(|c: char| c.is_whitespace() || ",.:;!-\u{2013}\u{2014}".contains(c));
    if rest.trim().is_empty() {
        return None;
    }
    let first = rest
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_lowercase();
    if STATEMENT_WORDS.contains(&first.as_str()) {
        return None;
    }
    // The rest starts like a new sentence.
    let mut chars = rest.chars();
    let head = chars.next()?.to_uppercase().collect::<String>();
    Some(head + chars.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_the_trigger_and_punctuation() {
        for said in [
            "Prompt mode, write me a function",
            "prompt mode. write me a function",
            "Prompt mode: write me a function",
            "PROMPT MODE write me a function",
            "  prompt mode - write me a function",
            "Prompt-mode, write me a function",
        ] {
            assert_eq!(
                strip_prompt_trigger(said).as_deref(),
                Some("Write me a function"),
                "{said}"
            );
        }
    }

    #[test]
    fn only_at_the_very_start() {
        assert_eq!(strip_prompt_trigger("so prompt mode write a poem"), None);
        assert_eq!(strip_prompt_trigger("write a poem in prompt mode"), None);
    }

    #[test]
    fn a_sentence_about_prompt_mode_is_kept() {
        assert_eq!(
            strip_prompt_trigger("Prompt mode is the feature I like"),
            None
        );
        assert_eq!(strip_prompt_trigger("prompt mode doesn't work yet"), None);
    }

    #[test]
    fn nothing_after_the_trigger_keeps_the_words() {
        assert_eq!(strip_prompt_trigger("prompt mode"), None);
        assert_eq!(strip_prompt_trigger("Prompt mode."), None);
    }

    #[test]
    fn a_longer_word_is_not_the_trigger() {
        assert_eq!(strip_prompt_trigger("prompt modes are cool"), None);
        assert_eq!(strip_prompt_trigger("prompt modest proposal"), None);
    }

    #[test]
    fn plain_text_has_no_trigger() {
        assert_eq!(strip_prompt_trigger("write me a function"), None);
        assert_eq!(strip_prompt_trigger(""), None);
    }
}
