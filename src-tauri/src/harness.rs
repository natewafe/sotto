//! Sotto test harness (`--dictate-file`): one headless command that feeds an
//! audio file through the stages a dictation uses, and reports the raw
//! transcript, the final text and the time spent in each stage.
//!
//! Microphone path (actions.rs, managers/audio.rs):
//!   recorder -> CaptureSink (VAD policy) -> stop_recording (pads a very
//!   short capture) -> save the recording while transcribing
//!     -> TranscriptionManager::transcribe_recording
//!     -> process_transcription_output -> history write
//!     -> transcription_hook::apply -> paste
//!
//! What the harness shares with it: the file is decoded to 16 kHz mono, cut
//! into VAD-frame chunks exactly as the recorder delivers them, and pushed
//! through the same `CaptureSink`, built with the same detector, the same
//! policy and the same live-decode decision. Short captures are padded by the
//! same function. The recording is saved and verified while transcribing, as
//! the app does. Transcription, text cleanup and the hook are the same calls
//! in the same order.
//!
//! What a live dictation does that the harness does NOT do:
//!   - before the samples exist: the stop sound, tray and overlay updates,
//!     the optional extra recording buffer, stopping the recorder and closing
//!     the microphone;
//!   - the history write (a test run must not add to the owner's history);
//!   - the paste itself: the final text is printed instead of typed;
//!   - loading the model from key-down: here the model is loaded before the
//!     audio starts, so cold starts are not measured.
//! So `after_capture_ms` is a lower bound for "key release to pasted text",
//! not that number.
//!
//! New stages (voice isolation, speaker verification, rule cleanup, the
//! language model) must be wired into the shared code these calls reach, so
//! the harness picks them up without changes here. When a stage cannot live
//! in shared code, add it to both paths in the same commit.

use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use handy_recorder::{AudioChunk, Sink};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::actions::process_transcription_output;
use crate::audio_toolkit::audio::{
    AudioFrameCallback, CaptureSink, CaptureVad, CapturedAudio, LevelCallback, VadPolicy,
};
use crate::audio_toolkit::{decode_audio_file, save_wav_file, verify_wav_file};
use crate::cli::CliArgs;
use crate::managers::audio::{create_capture_vad, pad_short_recording};
use crate::managers::model::ModelManager;
use crate::managers::transcription::policy::{live_decode, LiveDecode, ModelTraits};
use crate::managers::transcription::TranscriptionManager;
use crate::settings::get_settings;

const SAMPLE_RATE: usize = 16_000;

/// The settings that change what a run produces, as they were for this run.
#[derive(Serialize)]
struct SettingsSnapshot {
    vad_enabled: bool,
    long_form_chunking: bool,
    filler_word_removal_enabled: bool,
    custom_filler_words: bool,
    custom_words: usize,
    translate_to_english: bool,
    model_unload_timeout: String,
    /// The app waits this long after key release before stopping the
    /// recorder. The harness does not.
    extra_recording_buffer_ms: u64,
}

#[derive(Serialize)]
struct StageTimes {
    /// Time spent inside the capture sink (VAD today; isolation later). This
    /// work happens while speaking, before key release.
    sink_ms: f64,
    /// Transcription once the samples are in hand (the tail of a live decode,
    /// or a whole batch run).
    transcribe_ms: f64,
    /// Extra wait for the recording to be saved and verified, after
    /// transcription (the save runs alongside it).
    wav_wait_ms: f64,
    /// Text cleanup after transcription (language model when asked for).
    cleanup_ms: f64,
    /// The user's transcription hook, if one is configured.
    hook_ms: f64,
}

#[derive(Serialize)]
struct RunReport {
    run: usize,
    /// Audio that passed the capture sink, before any padding.
    captured_secs: f64,
    /// The capture was under a second and was padded with silence.
    padded: bool,
    input_silent: bool,
    /// A live decode worker was started for this run (it decodes while the
    /// audio arrives when the clip is long enough to be cut).
    live_decode_started: bool,
    /// What the speech model produced, before any text rule.
    raw_transcript: String,
    /// After the transcription stage's built-in text rules.
    transcript: String,
    /// What would be pasted.
    final_text: String,
    language_model_used: bool,
    language_model_failed: bool,
    stages: StageTimes,
    /// From the captured samples in hand to text ready to paste. A lower
    /// bound for "key release to pasted text": see the module notes.
    after_capture_ms: f64,
}

#[derive(Serialize)]
struct Report {
    file: String,
    audio_secs: f64,
    model: String,
    requested_device: String,
    backend: Option<String>,
    vad: String,
    live_decode: String,
    post_process: bool,
    realtime_feed: bool,
    settings: SettingsSnapshot,
    decode_ms: f64,
    model_load_ms: f64,
    vad_load_ms: f64,
    runs: Vec<RunReport>,
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// Pushes `audio` through one recording's sink the way the recorder does:
/// whole VAD frames, the last one zero-padded. Returns the recording and the
/// time spent inside the sink.
fn capture(
    audio: &[f32],
    vad: CaptureVad,
    policy: VadPolicy,
    on_audio: AudioFrameCallback,
    realtime: bool,
) -> (CapturedAudio, f64) {
    let frame = vad.frame_samples();
    let on_levels: LevelCallback = Arc::new(|_| {});
    let (ready_tx, _ready_rx) = mpsc::channel();
    let mut sink = CaptureSink::new(vad, policy, on_levels, on_audio, ready_tx);

    let mut padded = vec![0.0f32; frame];
    let mut in_sink = Duration::ZERO;
    let started = Instant::now();
    for (i, chunk) in audio.chunks(frame).enumerate() {
        if realtime {
            // A chunk exists once its last sample has been spoken.
            let due = Duration::from_secs_f64(((i + 1) * frame) as f64 / SAMPLE_RATE as f64);
            if let Some(wait) = due.checked_sub(started.elapsed()) {
                std::thread::sleep(wait);
            }
        }
        let t = Instant::now();
        if chunk.len() == frame {
            sink.process_chunk(AudioChunk {
                samples: chunk,
                sample_rate: SAMPLE_RATE as u32,
                channels: 1,
                valid_frames: frame,
            });
        } else {
            padded[..chunk.len()].copy_from_slice(chunk);
            padded[chunk.len()..].fill(0.0);
            sink.process_chunk(AudioChunk {
                samples: &padded,
                sample_rate: SAMPLE_RATE as u32,
                channels: 1,
                valid_frames: chunk.len(),
            });
        }
        in_sink += t.elapsed();
    }
    let t = Instant::now();
    let captured = sink.finish();
    in_sink += t.elapsed();
    (captured, in_sink.as_secs_f64() * 1000.0)
}

/// Runs `--dictate-file`. Returns a process exit code (0 ok, 1 runtime
/// failure, 2 bad input or usage).
pub fn run(app: &AppHandle, args: &CliArgs) -> i32 {
    let Some(path) = args.dictate_file.clone() else {
        return 2;
    };
    let settings = get_settings(app);
    let tm = app.state::<Arc<TranscriptionManager>>();
    let mm = app.state::<Arc<ModelManager>>();

    let model_id = args
        .model
        .clone()
        .unwrap_or_else(|| settings.selected_model.clone());
    if model_id.is_empty() {
        eprintln!("error: no model selected (pass --model or pick one in the app)");
        return 2;
    }

    // Recordings are saved inside the app's own data folder, then removed.
    let scratch = match crate::portable::app_data_dir(app) {
        Ok(dir) => dir.join("harness"),
        Err(e) => {
            eprintln!("error: cannot find the app data folder: {}", e);
            return 1;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&scratch) {
        eprintln!("error: cannot create {}: {}", scratch.display(), e);
        return 1;
    }

    let t = Instant::now();
    let audio = match decode_audio_file(&path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: cannot read {}: {}", path.display(), e);
            return 2;
        }
    };
    let decode_ms = ms(t);
    if audio.is_empty() {
        eprintln!("error: {} has no audio", path.display());
        return 2;
    }
    let audio_secs = audio.len() as f64 / SAMPLE_RATE as f64;

    // The same pre-recording decisions as TranscribeAction::start.
    let supports_streaming = mm
        .get_model_info(&model_id)
        .map(|m| m.supports_streaming)
        .unwrap_or(false);
    let policy = if !settings.vad_enabled {
        VadPolicy::Disabled
    } else if supports_streaming {
        VadPolicy::Streaming
    } else {
        VadPolicy::Offline
    };
    let live = live_decode(
        ModelTraits {
            streaming: supports_streaming,
            long_form: false,
        },
        settings.long_form_chunking,
    );

    let requested_device = match args.device_index {
        Some(idx) => format!("index {}", idx),
        None => "settings".to_string(),
    };
    let t = Instant::now();
    if let Err(e) = tm.load_model_with_device(&model_id, args.device_index) {
        eprintln!("error: load_model('{}') failed: {}", model_id, e);
        return 1;
    }
    let model_load_ms = ms(t);
    let backend = tm.current_backend();

    let t = Instant::now();
    let mut vad = match create_capture_vad(settings.vad_backend, app) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("error: cannot create the voice activity detector: {}", e);
            return 1;
        }
    };
    let vad_load_ms = ms(t);

    let post_process = args.post_process;
    let realtime = args.realtime;
    let runs = args.repeat.unwrap_or(1).max(1);
    let mut reports = Vec::with_capacity(runs);

    for run in 1..=runs {
        // The talk key's key-down starts loading the AI cleanup model, so it
        // is warm by the time speech ends (actions.rs); do the same here.
        if post_process {
            if let Some(llm) = app.try_state::<Arc<crate::managers::llm_server::LlmServerManager>>()
            {
                llm.prewarm();
            }
        }
        // An "unload immediately" setting drops the engine after each run.
        if !tm.is_model_loaded() {
            if let Err(e) = tm.load_model_with_device(&model_id, args.device_index) {
                eprintln!("error: reload before run {} failed: {}", run, e);
                return 1;
            }
        }

        let mut live_decode_started = false;
        if live != LiveDecode::None {
            // The previous run's worker may still be winding down, and
            // start_stream would then silently do nothing.
            let waiting = Instant::now();
            while !tm.stream_worker_idle() {
                if waiting.elapsed() > Duration::from_secs(5) {
                    eprintln!(
                        "error: the previous live decode had not finished before run {}",
                        run
                    );
                    return 1;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            tm.start_stream();
            live_decode_started = true;
        }
        let router = tm.stream_router();
        let on_audio: AudioFrameCallback = Arc::new(move |frame| router.feed(frame));

        let Some(lent) = vad.take() else {
            eprintln!("error: the voice activity detector was not handed back");
            return 1;
        };
        let (captured, sink_ms) = capture(&audio, lent, policy, on_audio, realtime);
        let CapturedAudio {
            samples,
            input_silent,
            vad: returned,
        } = captured;
        vad = Some(returned);
        let captured_secs = samples.len() as f64 / SAMPLE_RATE as f64;
        let captured_len = samples.len();
        // As stop_recording does.
        let samples = pad_short_recording(samples);
        let padded = samples.len() != captured_len;

        // ---- the samples are in hand ----
        let after_capture = Instant::now();
        if samples.is_empty() {
            // As the app does: nothing to transcribe, nothing to paste.
            tm.cancel_stream();
            reports.push(RunReport {
                run,
                captured_secs,
                padded,
                input_silent,
                live_decode_started,
                raw_transcript: String::new(),
                transcript: String::new(),
                final_text: String::new(),
                language_model_used: false,
                language_model_failed: false,
                stages: StageTimes {
                    sink_ms,
                    transcribe_ms: 0.0,
                    wav_wait_ms: 0.0,
                    cleanup_ms: 0.0,
                    hook_ms: 0.0,
                },
                after_capture_ms: ms(after_capture),
            });
            continue;
        }

        // As the app does: save the recording while transcribing, and wait
        // for the save before handling the text.
        let wav_path = scratch.join(format!("run-{}-{}.wav", std::process::id(), run));
        let sample_count = samples.len();
        let wav_thread = {
            let wav_path = wav_path.clone();
            let wav_samples = samples.clone();
            std::thread::spawn(move || save_wav_file(&wav_path, &wav_samples))
        };

        let t = Instant::now();
        let transcription = tm.transcribe_recording(samples);
        let transcribe_ms = ms(t);

        let t = Instant::now();
        let wav_saved = matches!(wav_thread.join(), Ok(Ok(())))
            && verify_wav_file(&wav_path, sample_count).is_ok();
        let wav_wait_ms = ms(t);
        let _ = std::fs::remove_file(&wav_path);
        if !wav_saved {
            eprintln!("warning: run {}: saving the recording failed", run);
        }

        let transcription = match transcription {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: transcribe failed: {}", e);
                return 1;
            }
        };

        let t = Instant::now();
        let processed = tauri::async_runtime::block_on(process_transcription_output(
            app,
            &transcription.text,
            post_process,
        ));
        let cleanup_ms = ms(t);

        let t = Instant::now();
        let final_text = tauri::async_runtime::block_on(crate::transcription_hook::apply(
            app,
            processed.final_text.clone(),
        ));
        let hook_ms = ms(t);

        reports.push(RunReport {
            run,
            captured_secs,
            padded,
            input_silent,
            live_decode_started,
            raw_transcript: transcription.raw_text,
            transcript: transcription.text,
            final_text,
            language_model_used: processed.post_processed_text.is_some(),
            language_model_failed: processed.post_process_failed,
            stages: StageTimes {
                sink_ms,
                transcribe_ms,
                wav_wait_ms,
                cleanup_ms,
                hook_ms,
            },
            after_capture_ms: ms(after_capture),
        });
    }

    let report = Report {
        file: path.display().to_string(),
        audio_secs,
        model: model_id,
        requested_device,
        backend,
        vad: format!("{:?}/{:?}", settings.vad_backend, policy),
        live_decode: format!("{:?}", live),
        post_process,
        realtime_feed: realtime,
        settings: SettingsSnapshot {
            vad_enabled: settings.vad_enabled,
            long_form_chunking: settings.long_form_chunking,
            filler_word_removal_enabled: settings.filler_word_removal_enabled,
            custom_filler_words: settings.custom_filler_words.is_some(),
            custom_words: settings.custom_words.len(),
            translate_to_english: settings.translate_to_english,
            model_unload_timeout: format!("{:?}", settings.model_unload_timeout),
            extra_recording_buffer_ms: settings.extra_recording_buffer_ms as u64,
        },
        decode_ms,
        model_load_ms,
        vad_load_ms,
        runs: reports,
    };

    if args.json {
        match serde_json::to_string(&report) {
            Ok(s) => println!("{}", s),
            Err(e) => {
                eprintln!("error: cannot serialize the report: {}", e);
                return 1;
            }
        }
        return 0;
    }

    println!(
        "file={} audio={:.2}s model={} device={} backend={} vad={} live={} post_process={} realtime={}",
        report.file,
        report.audio_secs,
        report.model,
        report.requested_device,
        report.backend.as_deref().unwrap_or("?"),
        report.vad,
        report.live_decode,
        report.post_process,
        report.realtime_feed,
    );
    println!(
        "setup: decode={:.0}ms model_load={:.0}ms vad_load={:.0}ms",
        report.decode_ms, report.model_load_ms, report.vad_load_ms
    );
    for r in &report.runs {
        println!(
            "run {}: captured={:.2}s sink={:.0}ms | transcribe={:.0}ms wav_wait={:.0}ms cleanup={:.0}ms hook={:.0}ms | after_capture={:.0}ms",
            r.run,
            r.captured_secs,
            r.stages.sink_ms,
            r.stages.transcribe_ms,
            r.stages.wav_wait_ms,
            r.stages.cleanup_ms,
            r.stages.hook_ms,
            r.after_capture_ms,
        );
        println!("  raw:   {}", r.raw_transcript);
        println!("  final: {}", r.final_text);
    }
    0
}
