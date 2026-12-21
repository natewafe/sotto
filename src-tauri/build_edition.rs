//! The student edition's build-time guard. Included by `build.rs` (which runs
//! it) and by the library's tests (which check it), so one copy serves both.
//! Pure functions only: no environment reads here.

/// The student edition's app identifier (see `tauri.student.conf.json`).
///
/// The normal build is called Sotto but deliberately keeps Handy's old
/// identifier, `com.pais.handy` (in `tauri.conf.json`, which cannot hold
/// comments). The identifier names the folder that holds a user's settings,
/// history, recordings and downloaded models, and the single-instance lock.
/// Changing it would silently orphan the owner's existing data. It is never
/// shown to the user, so it is not part of the brand.
const STUDENT_IDENTIFIER: &str = "com.nathan.sotto";

/// Same rule as the frontend's `isEditionFlagOn`: only "1" or "true" count.
pub fn student_flag_is_on(value: Option<&str>) -> bool {
    matches!(value, Some("1") | Some("true"))
}

/// Pulls `identifier` out of the merged Tauri config JSON, if it has one.
fn identifier_in(tauri_config: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(tauri_config).ok()?;
    json.get("identifier")?.as_str().map(str::to_owned)
}

/// Why a student build must stop, or `None` if it may go on.
///
/// A binary built with the student flag deletes dictation audio and hides
/// screens. Built with the normal identifier (`com.pais.handy`) it would do
/// that to the owner's own data folder. So the flag is only accepted together
/// with the student identifier, which the student build script passes in
/// `TAURI_CONFIG`. `SOTTO_TEST_BUILD=1` lets `cargo test` run with the flag
/// on and no Tauri config.
pub fn student_build_problem(
    flag: Option<&str>,
    tauri_config: Option<&str>,
    test_build: bool,
) -> Option<String> {
    if !student_flag_is_on(flag) {
        return None;
    }
    match tauri_config.and_then(identifier_in) {
        Some(id) if id == STUDENT_IDENTIFIER => None,
        Some(id) => Some(format!(
            "SOTTO_STUDENT_EDITION is on but the app identifier is '{id}', not \
             '{STUDENT_IDENTIFIER}'. Build the student edition with \
             scripts/build-student.ps1. To go back to a normal build, clear \
             SOTTO_STUDENT_EDITION and VITE_STUDENT_EDITION in this terminal."
        )),
        None if test_build => None,
        None => Some(format!(
            "SOTTO_STUDENT_EDITION is on but no Tauri config named an identifier. \
             Build the student edition with scripts/build-student.ps1, or clear \
             SOTTO_STUDENT_EDITION. (For `cargo test` only: set SOTTO_TEST_BUILD=1.)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUDENT: &str = r#"{"identifier":"com.nathan.sotto","productName":"Sotto"}"#;
    const HANDY: &str = r#"{"identifier":"com.pais.handy"}"#;

    #[test]
    fn only_one_and_true_turn_the_flag_on() {
        assert!(student_flag_is_on(Some("1")));
        assert!(student_flag_is_on(Some("true")));
        assert!(!student_flag_is_on(Some("0")));
        assert!(!student_flag_is_on(Some("")));
        assert!(!student_flag_is_on(Some("yes")));
        assert!(!student_flag_is_on(None));
    }

    #[test]
    fn normal_build_is_never_stopped() {
        assert!(student_build_problem(None, Some(HANDY), false).is_none());
        assert!(student_build_problem(Some("0"), Some(HANDY), false).is_none());
        assert!(student_build_problem(None, None, false).is_none());
    }

    #[test]
    fn student_flag_with_the_student_identifier_is_fine() {
        assert!(student_build_problem(Some("1"), Some(STUDENT), false).is_none());
    }

    #[test]
    fn student_flag_with_the_owners_identifier_stops() {
        let problem = student_build_problem(Some("1"), Some(HANDY), false).unwrap();
        assert!(problem.contains("com.pais.handy"));
    }

    #[test]
    fn student_flag_with_no_config_stops_unless_testing() {
        assert!(student_build_problem(Some("true"), None, false).is_some());
        assert!(student_build_problem(Some("true"), Some("not json"), false).is_some());
        assert!(student_build_problem(Some("true"), None, true).is_none());
    }
}
