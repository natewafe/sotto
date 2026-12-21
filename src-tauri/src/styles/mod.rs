//! Styles: how a dictation is written down.
//!
//! - As spoken: the words as the speech model heard them.
//! - Clean up: AI cleanup (fillers and take-backs removed). Lives in
//!   `local_cleanup.rs` and `managers/llm_server.rs`.
//! - Prompt: the dictation is rewritten into a clear, well-structured prompt
//!   for an AI assistant ([`PROMPT_INSTRUCTION`]).
//!
//! Prompt mode runs on this computer only. The model's answer is checked
//! ([`check_prompt_output`]) before it replaces what was said; when a check
//! fails, or the model is slow or missing, the words are typed as spoken (or
//! cleaned) and the user is told. No word is ever lost.
//!
//! What the instruction is built on (Anthropic's prompt-writing guidance,
//! platform.claude.com "Prompting best practices" (be clear and direct, give context,
//! structure with tags or sections, show examples): say plainly what to do and why, give
//! the situation and constraints as context, order the parts (goal, context,
//! requirements, output format), say the output format outright, and show a
//! few short examples. Nothing the speaker did not say is added.

pub mod checks;
pub mod runner;
pub mod trigger;

/// The system message for Prompt mode. `scripts/prompt_bench.py` reads the
/// same file.
pub const PROMPT_INSTRUCTION: &str = include_str!("prompt_mode_prompt.txt");

/// Id of the model Prompt mode runs on (an entry of
/// `managers::llm_server::MODELS`).
pub const PROMPT_MODEL_ID: &str = "qwen3.5-2b";

/// Longer dictations are typed as spoken: the model reads at most about 4,000
/// tokens, and a long monologue is not a prompt.
pub const MAX_WORDS: usize = 500;

/// Whether this dictation is written as a prompt, and the words to rewrite:
/// Prompt mode on in settings, or the spoken trigger (when allowed), which is
/// taken off the front of the words.
pub fn choose_style(prompt_enabled: bool, trigger_allowed: bool, text: &str) -> (bool, String) {
    if trigger_allowed {
        if let Some(rest) = trigger::strip_prompt_trigger(text) {
            return (true, rest);
        }
    }
    (prompt_enabled, text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_means_the_words_are_untouched() {
        assert_eq!(
            choose_style(false, true, "write a poem"),
            (false, "write a poem".to_string())
        );
        assert_eq!(
            choose_style(false, false, "prompt mode write a poem"),
            (false, "prompt mode write a poem".to_string())
        );
    }

    #[test]
    fn the_switch_alone_turns_it_on() {
        assert_eq!(
            choose_style(true, false, "write a poem"),
            (true, "write a poem".to_string())
        );
        // With the trigger not allowed, the words "prompt mode" stay.
        assert_eq!(
            choose_style(true, false, "prompt mode write a poem"),
            (true, "prompt mode write a poem".to_string())
        );
    }

    #[test]
    fn the_trigger_turns_it_on_for_one_dictation_and_is_removed() {
        assert_eq!(
            choose_style(false, true, "Prompt mode, write a poem"),
            (true, "Write a poem".to_string())
        );
        assert_eq!(
            choose_style(true, true, "prompt mode. write a poem"),
            (true, "Write a poem".to_string())
        );
    }

    #[test]
    fn the_instruction_is_what_the_bench_measures() {
        assert!(PROMPT_INSTRUCTION.contains("never answer"));
        assert!(PROMPT_INSTRUCTION.contains("Invent nothing"));
        assert!(PROMPT_INSTRUCTION.contains("Goal:"));
        assert!(PROMPT_INSTRUCTION.contains("<transcript>"));
    }

    #[test]
    fn the_prompt_model_is_apache_licensed_and_offered_in_every_edition() {
        let model = crate::managers::llm_server::prompt_model();
        assert_eq!(model.id, PROMPT_MODEL_ID);
    }
}
