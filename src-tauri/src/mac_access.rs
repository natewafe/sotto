//! macOS privacy checks Sotto can ask itself, without the frontend.
//!
//! The setup screen watches Accessibility and the microphone through
//! `tauri-plugin-macos-permissions`. This is the same Accessibility check for
//! Rust code, so a dictation can notice a permission that was switched off
//! after setup (it also goes missing after an update of an unsigned app) and
//! say so, instead of typing into the void.

/// Whether macOS lets Sotto press keys in other apps (System Settings >
/// Privacy & Security > Accessibility). Always true on other systems.
pub fn accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: AXIsProcessTrusted takes no arguments and only reads state.
        unsafe { AXIsProcessTrusted() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

/// System Settings pane for each permission, as a link `open` understands.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn privacy_pane_url(pane: &str) -> Option<&'static str> {
    match pane {
        "accessibility" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        }
        "microphone" => {
            Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_panes_have_a_link() {
        assert!(privacy_pane_url("accessibility")
            .unwrap()
            .ends_with("Privacy_Accessibility"));
        assert!(privacy_pane_url("microphone")
            .unwrap()
            .ends_with("Privacy_Microphone"));
        assert_eq!(privacy_pane_url("camera"), None);
        assert_eq!(privacy_pane_url(""), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn other_systems_never_report_a_missing_permission() {
        assert!(accessibility_trusted());
    }
}
