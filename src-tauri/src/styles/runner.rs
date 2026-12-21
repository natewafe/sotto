//! Runs Prompt mode on a dictation: the local model rewrites it, the answer is
//! checked, and any failure is returned for the caller to turn into "type the
//! words as spoken, and say so".

use super::checks::{check_prompt_output, tidy_prompt_output};
use super::PROMPT_INSTRUCTION;
use crate::managers::llm_server::{prompt_model, CleanupError, LlmServerManager, SafetyNet};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

/// What to tell the user when the rewrite could not be used.
pub fn reason(error: &CleanupError) -> String {
    match error {
        CleanupError::NotDownloaded => "Prompt mode's model is not downloaded yet.".into(),
        CleanupError::NotReady => "Prompt mode's model was still starting.".into(),
        CleanupError::TooSlow => "Prompt mode took too long.".into(),
        CleanupError::TooLong => "This was too long for Prompt mode.".into(),
        CleanupError::RuntimeMissing => "This copy does not include llama-server.".into(),
        CleanupError::Rejected(r) => format!("The rewrite failed a safety check ({r:?})."),
        CleanupError::StartFailed(d) | CleanupError::Failed(d) => d.clone(),
    }
}

/// The dictation as a prompt, or why not.
pub async fn rewrite_as_prompt(app: &AppHandle, text: &str) -> Result<String, CleanupError> {
    let Some(llm) = app.try_state::<Arc<LlmServerManager>>() else {
        return Err(CleanupError::RuntimeMissing);
    };
    let llm = Arc::clone(&llm);
    let answer = llm
        .run_instruction_on(
            Some(prompt_model()),
            PROMPT_INSTRUCTION.trim(),
            text,
            SafetyNet::Rewrite,
        )
        .await?;
    let answer = tidy_prompt_output(&answer);
    check_prompt_output(text, &answer).map_err(|r| CleanupError::Failed(r.to_string()))?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_cleanup::Rejection;

    #[test]
    fn every_failure_has_a_plain_reason() {
        for error in [
            CleanupError::NotDownloaded,
            CleanupError::NotReady,
            CleanupError::TooSlow,
            CleanupError::RuntimeMissing,
            CleanupError::Rejected(Rejection::Empty),
            CleanupError::Failed("the model answered instead of rewriting".into()),
            CleanupError::StartFailed("boom".into()),
        ] {
            assert!(!reason(&error).trim().is_empty(), "{error:?}");
        }
    }

    #[test]
    fn a_missing_model_is_named_in_the_notice() {
        assert!(reason(&CleanupError::NotDownloaded).contains("not downloaded"));
        assert!(reason(&CleanupError::TooSlow).contains("too long"));
    }

    #[test]
    fn a_failed_check_reaches_the_user_in_words() {
        assert_eq!(
            reason(&CleanupError::Failed(
                crate::styles::checks::PromptReject::Answered.to_string()
            )),
            "the model answered instead of rewriting"
        );
    }
}
