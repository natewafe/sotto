use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug, Clone, Default)]
#[command(name = "sotto", about = "Sotto - Speech to Text")]
pub struct CliArgs {
    /// Start with the main window hidden
    #[arg(long)]
    pub start_hidden: bool,

    /// Disable the system tray icon
    #[arg(long)]
    pub no_tray: bool,

    /// Toggle transcription on/off (sent to the running instance, or starts
    /// recording once Sotto has launched)
    #[arg(long)]
    pub toggle_transcription: bool,

    /// Toggle transcription with post-processing on/off (sent to the running
    /// instance, or starts recording once Sotto has launched)
    #[arg(long)]
    pub toggle_post_process: bool,

    /// Cancel the current operation (sent to the running instance; does
    /// nothing if Sotto isn't running yet)
    #[arg(long)]
    pub cancel: bool,

    /// Enable debug mode with verbose logging
    #[arg(long)]
    pub debug: bool,

    // Everything below is for development and testing (benchmarks, the test
    // harness). The public (student) build leaves these flags out entirely, so
    // `sotto --dictate-file x` there is an "unexpected argument" error.
    /// Transcribe this WAV (16 kHz mono) headlessly and exit. Runs the same
    /// batch transcription path as the app — no mic, no silence removal, no
    /// download (the model must already be installed). Long audio is still
    /// chunked at pauses, as in the app.
    #[cfg_attr(not(student_edition), arg(short = 'f', long, value_name = "WAV"))]
    #[cfg_attr(student_edition, arg(skip))]
    pub transcribe_file: Option<PathBuf>,

    /// Model id to load for --transcribe-file (default: the selected model).
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub model: Option<String>,

    /// Hard-select the compute device for --transcribe-file by its registry
    /// index (see --list-devices). Omit to use the persisted accelerator
    /// setting. transcribe-cpp (whisper-family) models only.
    #[cfg_attr(not(student_edition), arg(long, value_name = "N"))]
    #[cfg_attr(student_edition, arg(skip))]
    pub device_index: Option<usize>,

    /// List the transcribe-cpp compute devices (with indices) and exit.
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub list_devices: bool,

    /// List the available models (with ids) and exit. Pass an id to --model.
    /// Honors --json for machine-readable output.
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub list_models: bool,

    /// Repeat the transcription N times (best_ms reports the fastest run).
    #[cfg_attr(not(student_edition), arg(long, value_name = "N"))]
    #[cfg_attr(student_edition, arg(skip))]
    pub repeat: Option<usize>,

    /// Emit --transcribe-file results as JSON.
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub json: bool,

    /// Sotto test harness: run this audio file (any supported format)
    /// headlessly through the same stages a dictation uses (capture sink and
    /// voice activity detection, transcription, text cleanup, hook) and print
    /// the raw transcript, the final text and the time spent in each stage.
    /// Honors --model, --device-index, --repeat and --json.
    #[cfg_attr(not(student_edition), arg(long, value_name = "AUDIO"))]
    #[cfg_attr(student_edition, arg(skip))]
    pub dictate_file: Option<PathBuf>,

    /// With --dictate-file: run as the "transcribe with post-processing"
    /// shortcut would.
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub post_process: bool,

    /// With --dictate-file: feed the audio at speaking speed, as a
    /// microphone would, instead of as fast as possible.
    #[cfg_attr(not(student_edition), arg(long))]
    #[cfg_attr(student_edition, arg(skip))]
    pub realtime: bool,
}

#[cfg(test)]
mod tests {
    use super::CliArgs;
    use clap::Parser;

    /// The public build accepts only the documented user flags; the test
    /// harness and benchmark flags exist only in the developer build.
    #[test]
    fn dev_flags_exist_only_outside_the_student_edition() {
        let dev = [
            vec!["sotto", "--dictate-file", "a.wav"],
            vec!["sotto", "--transcribe-file", "a.wav"],
            vec!["sotto", "-f", "a.wav"],
            vec!["sotto", "--list-models"],
            vec!["sotto", "--list-devices"],
            vec!["sotto", "--post-process"],
            vec!["sotto", "--realtime"],
            vec!["sotto", "--json"],
        ];
        for args in dev {
            let parsed = CliArgs::try_parse_from(&args);
            if cfg!(student_edition) {
                let err = parsed.expect_err("dev flag accepted in the student build");
                assert_eq!(
                    err.kind(),
                    clap::error::ErrorKind::UnknownArgument,
                    "{args:?}"
                );
            } else {
                assert!(parsed.is_ok(), "{args:?}");
            }
        }
        for user in [
            "--start-hidden",
            "--no-tray",
            "--toggle-transcription",
            "--toggle-post-process",
            "--cancel",
            "--debug",
        ] {
            assert!(CliArgs::try_parse_from(["sotto", user]).is_ok(), "{user}");
        }
    }
}
