//! Which edition of the app this binary is.
//!
//! The student edition (Sotto) is the same code as the default build. The build
//! script `scripts/build-student.ps1` sets `SOTTO_STUDENT_EDITION=1` while
//! compiling; `build.rs` turns that into `cfg(student_edition)` (only "1" or
//! "true" count, like the frontend) and refuses it unless the app identifier is
//! the student one. A normal build leaves the variable unset, so every helper
//! returns the original behaviour.

/// True only in a binary compiled by `scripts/build-student.ps1`.
pub const fn is_student_edition() -> bool {
    cfg!(student_edition)
}

/// Whether a finished dictation's audio file stays on disk next to its history
/// text. Students share laptops, so the student edition keeps the text only.
pub const fn keeps_dictation_audio() -> bool {
    !is_student_edition()
}

/// The name shown in the window title and the tray menu. Every build is
/// "Sotto": Handy's name and logo may not be used by forks.
pub const fn product_name() -> &'static str {
    "Sotto"
}

/// The only speech models the student edition may pick on its own. Keep in
/// step with `STUDENT_MODEL_REPOS` in src/lib/studentModels.ts.
pub const STUDENT_MODEL_REPOS: [&str; 2] = [
    "handy-computer/parakeet-tdt-0.6b-v3-gguf",
    "handy-computer/parakeet-tdt_ctc-110m-gguf",
];

/// Whether a speech model (by its Hugging Face repo, `None` for a model with
/// none, such as a custom file) may be chosen automatically. Everything is
/// allowed outside the student edition.
pub fn model_repo_allowed(student: bool, repo: Option<&str>) -> bool {
    !student || repo.is_some_and(|r| STUDENT_MODEL_REPOS.contains(&r))
}

/// Whether the "external script" paste method may be used. It runs any
/// program the settings name with the transcript as its argument, so the
/// public build leaves it out: a page that could change settings must not be
/// able to start programs.
pub const fn allows_external_script_paste() -> bool {
    !is_student_edition()
}

/// Whether a History entry's recording should still be on disk.
///
/// Where audio is not kept (the student edition), a recording is only useful
/// while its text is empty: that entry failed or was cancelled, and Re-transcribe
/// needs the audio. Once there is text, the audio goes. The History screen
/// follows the same rule to decide whether to show the play bar.
pub fn recording_should_exist(keeps_audio: bool, text: &str) -> bool {
    keeps_audio || text.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_is_kept_only_while_a_retry_could_need_it() {
        // Default build: every recording stays.
        assert!(recording_should_exist(true, "hello"));
        assert!(recording_should_exist(true, ""));
        // Student edition: failed entries (no text) keep audio, done ones don't.
        assert!(recording_should_exist(false, ""));
        assert!(recording_should_exist(false, "  \n"));
        assert!(!recording_should_exist(false, "hello"));
    }

    #[test]
    fn students_may_auto_pick_only_their_two_speech_models() {
        let standard = Some("handy-computer/parakeet-tdt-0.6b-v3-gguf");
        let light = Some("handy-computer/parakeet-tdt_ctc-110m-gguf");
        let whisper = Some("handy-computer/whisper-large-v3-gguf");
        assert!(model_repo_allowed(true, standard));
        assert!(model_repo_allowed(true, light));
        assert!(!model_repo_allowed(true, whisper));
        assert!(!model_repo_allowed(true, None));
        // Default build: nothing is filtered.
        assert!(model_repo_allowed(false, whisper));
        assert!(model_repo_allowed(false, None));
    }

    #[test]
    fn product_name_is_sotto_in_every_edition() {
        assert_eq!(product_name(), "Sotto");
    }
}
