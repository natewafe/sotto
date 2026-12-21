//! Guided voice recording for first-run setup (PLAN.md 10.5).
//!
//! One clip per sentence, three rounds (normal, quiet, whispered). Each take is
//! checked, saved under `<app data>/voice_setup/<round>/<nn>.wav` and listed in
//! `manifest.json`, so a later session resumes at the first sentence that has
//! no accepted take. Nothing here touches the network.
//!
//! The first [`PROFILE_SENTENCES`] of each round are for the voice profile
//! (M3). The rest are held out as test clips and must never feed the profile,
//! or the voice lock would be scored on audio it has already seen. In capture
//! mode (build time) the held-out clips are also copied, with their known
//! text, to a fixture folder the test harness reads.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use log::{debug, warn};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio_toolkit::audio::VadPolicy;
use crate::audio_toolkit::save_wav_file;
use crate::managers::audio::{AudioRecordingManager, MicrophoneMode};
use crate::settings::get_settings;

/// Round ids, in the order they are recorded.
pub const ROUNDS: [&str; 3] = ["normal", "quiet", "whisper"];

/// The reading sentences. Same text and order as
/// `tests/fixtures/me/sentences.txt` in the outer project.
pub const SENTENCES: [&str; 20] = [
    "Please send me the updated report before the end of the day.",
    "I will be a few minutes late to the meeting this afternoon.",
    "Can you check whether the invoice was paid last week?",
    "The quick brown fox jumps over the lazy dog near the river.",
    "Let us move the launch to Thursday and tell the whole team.",
    "My phone number has changed, so please use the new one.",
    "We need several more chairs and a larger table for the workshop.",
    "Thanks for your help yesterday, it made a big difference.",
    "The weather should be clear tomorrow with a light breeze from the west.",
    "I think the other option is cheaper, faster, and easier to maintain.",
    "Remember to back up the project folder before you install the update.",
    "She asked a good question about the budget for next quarter.",
    "Turn left at the bridge, then drive straight for a few miles.",
    "The new feature works well, but the settings page still needs polish.",
    "Could you book a table by the window for Friday evening?",
    "He finished the first draft and shared it with the reviewers.",
    "Our flight leaves early in the morning, so we should pack tonight.",
    "Most of the feedback was positive, especially about the design.",
    "I would rather fix this properly than patch it again next month.",
    "That is everything for now, I will follow up with details later.",
];

/// Sentences 1..=N of every round feed the voice profile; the rest are tests.
/// A normal setup asks only for these. [guess until M3 measures how much
/// speech the profile needs]
pub const PROFILE_SENTENCES: usize = 6;

/// Round ids of the second script: the same three ways of speaking, with new
/// sentences. Nothing is tuned on these clips, so they stay a clean check of
/// what was tuned on the first script (PRODUCT.md 12.4). Offered in capture
/// mode once the first script is done.
pub const CHECK_ROUNDS: [&str; 3] = ["check-normal", "check-quiet", "check-whisper"];

/// The second script. Same text and order as
/// `tests/fixtures/me/sentences2.txt` in the outer project.
pub const CHECK_SENTENCES: [&str; 20] = [
    "Could you forward the contract to the legal team this morning?",
    "The train was delayed, so I will join the call from the station.",
    "Please remind everyone that the office is closed on Monday.",
    "I left my keys on the kitchen counter next to the coffee machine.",
    "We should compare both quotes before we sign anything.",
    "The presentation went smoothly, and the client asked for another meeting.",
    "Her brother lives in a small town just north of the lake.",
    "Add milk, eggs, and fresh bread to the shopping list.",
    "It took longer than expected, but the migration is finally complete.",
    "Can we push the deadline back by a couple of days?",
    "The garden looks wonderful after all the rain this spring.",
    "Make sure the door is locked when you leave the building.",
    "I am not sure which version they are using in production.",
    "They offered a discount if we order before the end of the month.",
    "Write down the address and send it to the driver.",
    "The battery lasts most of the day on a single charge.",
    "Nobody noticed the mistake until the report was already printed.",
    "Let me think about it and give you an answer tomorrow.",
    "The children were excited to see snow for the very first time.",
    "Once the tests pass, merge the branch and close the ticket.",
];

/// How a round is spoken: "normal", "quiet" or "whisper".
fn style_of(round: &str) -> &str {
    round.strip_prefix("check-").unwrap_or(round)
}

fn is_check_round(round: &str) -> bool {
    CHECK_ROUNDS.contains(&round)
}

/// The sentence for a take, if that round and number exist.
fn sentence_for(round: &str, index: u32) -> Option<&'static str> {
    let list: &[&'static str] = if is_check_round(round) {
        &CHECK_SENTENCES
    } else if ROUNDS.contains(&round) {
        &SENTENCES
    } else {
        return None;
    };
    list.get((index as usize).checked_sub(1)?).copied()
}

const BINDING_ID: &str = "voice_setup";
const DIR_NAME: &str = "voice_setup";
const MANIFEST_FILE: &str = "manifest.json";
/// Capture mode: a file in the setup folder naming the fixture folder, or the
/// environment variable. Either turns on all 20 sentences per round.
const FIXTURE_POINTER_FILE: &str = "fixture_dir.txt";
const FIXTURE_ENV: &str = "SOTTO_FIXTURE_DIR";
const LEVEL_EVENT: &str = "voice-setup-level";

const SAMPLE_RATE: f32 = 16_000.0;
const FRAME: usize = 320; // 20 ms
/// `stop_recording` pads clips under one second to this many samples.
const PADDED_LEN: usize = 20_000;

// Take checks. All [guess] until the owner's first recordings are measured.
const MIN_TAKE_SECS: f32 = 1.0;
const CLIP_LEVEL: f32 = 0.985;
const FASTEST_WORDS_PER_SEC: f32 = 6.0;
const SLOWEST_WORDS_PER_SEC: f32 = 1.0;
const LENGTH_SLACK_SECS: f32 = 6.0;
/// Time a take costs beyond its audio (reading ahead, pressing the key).
const TAKE_OVERHEAD_SECS: f32 = 4.0;
const DEFAULT_TAKE_SECS: f32 = 5.0;

const READY_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_TAKE: Duration = Duration::from_secs(120);
const IDLE_RELEASE: Duration = Duration::from_secs(180);
const LEVEL_THROTTLE_MS: u64 = 50;

/// Why a call failed. The window maps the code to its own text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    BadRequest,
    Busy,
    Microphone,
    NoTake,
    Cancelled,
    Storage,
}

impl Fail {
    pub fn code(self) -> &'static str {
        match self {
            Fail::BadRequest => "bad_request",
            Fail::Busy => "busy",
            Fail::Microphone => "microphone",
            Fail::NoTake => "no_take",
            Fail::Cancelled => "cancelled",
            Fail::Storage => "storage",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum TakeIssue {
    /// The microphone delivered nothing at all.
    Silent,
    TooShort,
    TooQuiet,
    Clipped,
    WrongLength,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Type)]
pub struct Take {
    pub round: String,
    /// Sentence number, from 1.
    pub index: u32,
    pub text: String,
    /// Path of the clip, relative to the setup folder.
    pub file: String,
    /// "profile" or "test".
    pub role: String,
    pub duration_s: f32,
    pub peak: f32,
    /// Level of the loudest part of the take, dB relative to full scale.
    pub loudness_db: f32,
    /// Level of the quietest part of the take.
    pub noise_db: f32,
    pub issues: Vec<TakeIssue>,
    pub accepted: bool,
    /// The person kept it although a check failed.
    pub kept_despite_issues: bool,
    pub recorded_at: String,
    pub microphone: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Type)]
pub struct TakePosition {
    pub round: String,
    pub index: u32,
}

#[derive(Serialize, Clone, Debug, Type)]
pub struct VoiceSetupStatus {
    pub rounds: Vec<String>,
    /// The sentences this setup asks for, in order.
    pub sentences: Vec<String>,
    pub profile_sentences: u32,
    /// Build-time capture: every sentence is asked for and tests are exported.
    pub capture_mode: bool,
    pub takes: Vec<Take>,
    /// The first sentence with no accepted take; none when all are done.
    pub next: Option<TakePosition>,
    pub total: u32,
    pub done: u32,
    pub seconds_left: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Manifest {
    version: u32,
    sample_rate: u32,
    takes: Vec<Take>,
}

impl Manifest {
    fn upsert(&mut self, take: Take) {
        self.takes
            .retain(|t| !(t.round == take.round && t.index == take.index));
        self.takes.push(take);
        self.takes.sort_by_key(|t| (round_order(&t.round), t.index));
    }
}

fn round_order(round: &str) -> usize {
    ROUNDS
        .iter()
        .chain(CHECK_ROUNDS.iter())
        .position(|r| *r == round)
        .unwrap_or(ROUNDS.len() + CHECK_ROUNDS.len())
}

struct ActiveTake {
    round: String,
    index: u32,
    cancel_generation: u64,
    started: Instant,
}

static ACTIVE: Mutex<Option<ActiveTake>> = Mutex::new(None);
/// Serialises manifest read-modify-write.
static FILES: Mutex<()> = Mutex::new(());
/// A take is being recorded: forward level frames to the window.
static RECORDING: AtomicBool = AtomicBool::new(false);
/// The microphone is held open between takes.
static WARM: AtomicBool = AtomicBool::new(false);
/// Counts `begin`s, so a watchdog from an earlier one knows to stop.
static WARM_GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_ACTIVITY_MS: AtomicU64 = AtomicU64::new(0);
static LAST_LEVEL_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn touch() {
    LAST_ACTIVITY_MS.store(now_ms(), Ordering::Relaxed);
}

fn recorder(app: &AppHandle) -> Arc<AudioRecordingManager> {
    app.state::<Arc<AudioRecordingManager>>().inner().clone()
}

fn setup_dir(app: &AppHandle) -> Result<PathBuf, Fail> {
    let dir = crate::portable::app_data_dir(app)
        .map_err(|e| {
            warn!("voice setup: no app data folder: {e}");
            Fail::Storage
        })?
        .join(DIR_NAME);
    fs::create_dir_all(&dir).map_err(|e| {
        warn!("voice setup: cannot create {}: {e}", dir.display());
        Fail::Storage
    })?;
    Ok(dir)
}

/// The fixture folder, when capture mode is on and the folder exists.
fn fixture_dir(setup_dir: &Path) -> Option<PathBuf> {
    // Capture mode copies recordings of the user's voice to another folder.
    // It's for building test fixtures, so the public build never turns it on.
    if crate::edition::is_student_edition() {
        return None;
    }
    let named = std::env::var(FIXTURE_ENV)
        .ok()
        .or_else(|| fs::read_to_string(setup_dir.join(FIXTURE_POINTER_FILE)).ok())?;
    let named = named.trim();
    if named.is_empty() {
        return None;
    }
    let path = PathBuf::from(named);
    if path.is_dir() {
        Some(path)
    } else {
        warn!(
            "voice setup: fixture folder {} does not exist; capture mode is off",
            path.display()
        );
        None
    }
}

fn load_manifest(dir: &Path) -> Manifest {
    let path = dir.join(MANIFEST_FILE);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Manifest::default();
    };
    match serde_json::from_str(&raw) {
        Ok(manifest) => manifest,
        Err(e) => {
            warn!(
                "voice setup: unreadable {}: {e}; starting over",
                path.display()
            );
            Manifest::default()
        }
    }
}

fn save_manifest(dir: &Path, manifest: &Manifest) -> Result<(), Fail> {
    let path = dir.join(MANIFEST_FILE);
    let tmp = dir.join(format!("{MANIFEST_FILE}.tmp"));
    let write = || -> std::io::Result<()> {
        let mut out = manifest.clone();
        out.version = 1;
        out.sample_rate = SAMPLE_RATE as u32;
        fs::write(&tmp, serde_json::to_vec_pretty(&out)?)?;
        fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        warn!("voice setup: cannot write {}: {e}", path.display());
        Fail::Storage
    })
}

fn role_for(index: u32) -> &'static str {
    if index as usize <= PROFILE_SENTENCES {
        "profile"
    } else {
        "test"
    }
}

/// Every clip of the second script is a test clip.
fn role_of(round: &str, index: u32) -> &'static str {
    if is_check_round(round) {
        "check"
    } else {
        role_for(index)
    }
}

fn sentence_count(capture_mode: bool) -> usize {
    if capture_mode {
        SENTENCES.len()
    } else {
        PROFILE_SENTENCES
    }
}

fn build_status(manifest: &Manifest, capture_mode: bool) -> VoiceSetupStatus {
    let count = sentence_count(capture_mode);
    status_for(
        manifest,
        &ROUNDS,
        &SENTENCES[..count],
        PROFILE_SENTENCES,
        capture_mode,
    )
}

/// Progress through the second script. It has no profile clips.
fn build_check_status(manifest: &Manifest) -> VoiceSetupStatus {
    status_for(manifest, &CHECK_ROUNDS, &CHECK_SENTENCES, 0, true)
}

fn status_for(
    manifest: &Manifest,
    rounds: &[&str],
    sentences: &[&str],
    profile_sentences: usize,
    capture_mode: bool,
) -> VoiceSetupStatus {
    let count = sentences.len();
    // A take whose sentence text has since changed no longer counts.
    let takes: Vec<Take> = manifest
        .takes
        .iter()
        .filter(|t| {
            rounds.contains(&t.round.as_str())
                && (1..=count as u32).contains(&t.index)
                && t.text == sentences[(t.index - 1) as usize]
        })
        .cloned()
        .collect();

    let mut next = None;
    let mut done = 0u32;
    for &round in rounds {
        for index in 1..=count as u32 {
            if takes
                .iter()
                .any(|t| t.accepted && t.round == round && t.index == index)
            {
                done += 1;
            } else if next.is_none() {
                next = Some(TakePosition {
                    round: round.to_string(),
                    index,
                });
            }
        }
    }

    let total = (rounds.len() * count) as u32;
    let accepted: Vec<f32> = takes
        .iter()
        .filter(|t| t.accepted)
        .map(|t| t.duration_s)
        .collect();
    let typical = if accepted.is_empty() {
        DEFAULT_TAKE_SECS
    } else {
        accepted.iter().sum::<f32>() / accepted.len() as f32
    };
    let seconds_left = ((total - done) as f32 * (typical + TAKE_OVERHEAD_SECS)).round() as u32;

    VoiceSetupStatus {
        rounds: rounds.iter().map(|r| r.to_string()).collect(),
        sentences: sentences.iter().map(|s| s.to_string()).collect(),
        profile_sentences: profile_sentences as u32,
        capture_mode,
        takes,
        next,
        total,
        done,
        seconds_left,
    }
}

pub fn status(app: &AppHandle) -> Result<VoiceSetupStatus, Fail> {
    let dir = setup_dir(app)?;
    let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    Ok(build_status(
        &load_manifest(&dir),
        fixture_dir(&dir).is_some(),
    ))
}

/// Progress through the second script (capture mode only).
pub fn check_status(app: &AppHandle) -> Result<VoiceSetupStatus, Fail> {
    let dir = setup_dir(app)?;
    let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    Ok(build_check_status(&load_manifest(&dir)))
}

/* ---------- take checks ---------------------------------------------------- */

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub duration_s: f32,
    pub peak: f32,
    pub loudness_db: f32,
    pub noise_db: f32,
    pub clipped_samples: usize,
}

fn power_db(power: f32) -> f32 {
    if power <= 1e-10 {
        -100.0
    } else {
        10.0 * power.log10()
    }
}

fn mean(values: &[f32]) -> f32 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f32>() / values.len() as f32
    }
}

/// Measure a take. Loudness is the mean power of the loudest 30% of 20 ms
/// frames (the speech), noise that of the quietest 10% (the room). Frames of
/// digital silence are left out of the room level: a microphone that has just
/// opened sends about 0.4 s of exact zeros [measured], and counting them would
/// make any take look as if it stood far above the room.
pub fn analyse(samples: &[f32]) -> Analysis {
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    let clipped_samples = samples.iter().filter(|s| s.abs() >= CLIP_LEVEL).count();
    let mut powers: Vec<f32> = samples
        .chunks_exact(FRAME)
        .map(|f| f.iter().map(|s| s * s).sum::<f32>() / FRAME as f32)
        .collect();
    powers.sort_by(|a, b| a.total_cmp(b));
    let n = powers.len();
    let loudness_db = if n == 0 {
        -100.0
    } else {
        power_db(mean(&powers[n - (n * 3 / 10).max(1)..]))
    };
    let live = &powers[powers.partition_point(|p| *p <= 1e-10)..];
    let noise_db = if live.is_empty() {
        -100.0
    } else {
        power_db(mean(&live[..(live.len() / 10).max(1)]))
    };
    Analysis {
        duration_s: samples.len() as f32 / SAMPLE_RATE,
        peak,
        loudness_db,
        noise_db,
        clipped_samples,
    }
}

/// Lowest acceptable speech level, and how far it must stand above the room.
/// Whisper [measured 2026-12-09 on the built-in microphone]: the faintest
/// good whisper was -56 dB over a room at -70 to -75 dB, and a silent room
/// peaked at -65 dB, 6 dB over its floor. The old limit of -58 dB sat 2 dB
/// under a real whisper.
fn level_floor(round: &str) -> (f32, f32) {
    match style_of(round) {
        "whisper" => (-62.0, 8.0),
        "quiet" => (-52.0, 8.0),
        _ => (-45.0, 10.0),
    }
}

pub fn judge(a: &Analysis, round: &str, words: usize, input_silent: bool) -> Vec<TakeIssue> {
    if input_silent || a.peak < 1e-4 {
        return vec![TakeIssue::Silent];
    }
    if a.duration_s < MIN_TAKE_SECS {
        return vec![TakeIssue::TooShort];
    }
    let mut issues = Vec::new();
    let (min_level, min_gap) = level_floor(round);
    if a.loudness_db < min_level || a.loudness_db - a.noise_db < min_gap {
        issues.push(TakeIssue::TooQuiet);
    }
    let total = (a.duration_s * SAMPLE_RATE) as usize;
    if a.clipped_samples >= (total / 2000).max(16) {
        issues.push(TakeIssue::Clipped);
    }
    let words = words as f32;
    if a.duration_s < words / FASTEST_WORDS_PER_SEC
        || a.duration_s > words / SLOWEST_WORDS_PER_SEC + LENGTH_SLACK_SECS
    {
        issues.push(TakeIssue::WrongLength);
    }
    issues
}

/* ---------- recording ------------------------------------------------------ */

/// Hold the microphone open between takes, so each one starts at once. It is
/// released by [`end`], or after a few idle minutes.
pub fn begin(app: &AppHandle) -> Result<(), Fail> {
    touch();
    if WARM.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    if let Err(e) = recorder(app).update_mode(MicrophoneMode::AlwaysOn) {
        WARM.store(false, Ordering::SeqCst);
        warn!("voice setup: cannot open the microphone: {e}");
        return Err(Fail::Microphone);
    }
    let generation = WARM_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || watchdog(app, generation));
    Ok(())
}

/// Stop any take and give the microphone back to the mode the settings ask for.
pub fn end(app: &AppHandle) {
    cancel_take(app);
    if !WARM.swap(false, Ordering::SeqCst) {
        return;
    }
    let mode = if get_settings(app).always_on_microphone {
        MicrophoneMode::AlwaysOn
    } else {
        MicrophoneMode::OnDemand
    };
    if let Err(e) = recorder(app).update_mode(mode) {
        warn!("voice setup: cannot restore the microphone mode: {e}");
    }
}

/// Ends a take nobody stopped, and releases a microphone nobody is using.
fn watchdog(app: AppHandle, generation: u64) {
    let current =
        || WARM.load(Ordering::SeqCst) && WARM_GENERATION.load(Ordering::SeqCst) == generation;
    while current() {
        std::thread::sleep(Duration::from_secs(5));
        if !current() {
            return;
        }
        let overlong = ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|take| take.started.elapsed() > MAX_TAKE);
        match overlong {
            Some(true) => {
                warn!("voice setup: take ran past {MAX_TAKE:?}; discarding it");
                cancel_take(&app);
            }
            Some(false) => touch(),
            None => {
                let idle = now_ms().saturating_sub(LAST_ACTIVITY_MS.load(Ordering::Relaxed));
                if idle > IDLE_RELEASE.as_millis() as u64 {
                    debug!("voice setup: idle, releasing the microphone");
                    end(&app);
                }
            }
        }
    }
}

pub fn start_take(app: &AppHandle, round: &str, index: u32) -> Result<(), Fail> {
    let dir = setup_dir(app)?;
    let capture_mode = fixture_dir(&dir).is_some();
    let count = sentence_count(capture_mode) as u32;
    let in_setup = ROUNDS.contains(&round) && (1..=count).contains(&index);
    let in_check = capture_mode && is_check_round(round) && sentence_for(round, index).is_some();
    if !in_setup && !in_check {
        return Err(Fail::BadRequest);
    }
    begin(app)?;

    let rm = recorder(app);
    let readiness = {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if active.is_some() {
            return Err(Fail::Busy);
        }
        let cancel_generation = rm.cancel_generation();
        // No speech detector: the clip is exactly what the microphone heard.
        let readiness = rm
            .try_start_recording(BINDING_ID, VadPolicy::Disabled)
            .map_err(|e| {
                warn!("voice setup: cannot start recording: {e:#}");
                if rm.is_recording() {
                    Fail::Busy
                } else {
                    Fail::Microphone
                }
            })?;
        *active = Some(ActiveTake {
            round: round.to_string(),
            index,
            cancel_generation,
            started: Instant::now(),
        });
        readiness
    };
    RECORDING.store(true, Ordering::Relaxed);

    // Return only once audio is arriving, so "speak now" is true when shown.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(readiness.wait());
    });
    match rx.recv_timeout(READY_TIMEOUT) {
        Ok(true) => Ok(()),
        _ => {
            warn!("voice setup: the microphone sent no audio");
            cancel_take(app);
            Err(Fail::Microphone)
        }
    }
}

/// Stop the take in progress and throw it away.
pub fn cancel_take(app: &AppHandle) {
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    RECORDING.store(false, Ordering::Relaxed);
    if let Some(take) = active {
        touch();
        let _ = recorder(app).stop_recording(BINDING_ID, take.cancel_generation);
    }
}

pub fn finish_take(app: &AppHandle) -> Result<Take, Fail> {
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).take();
    RECORDING.store(false, Ordering::Relaxed);
    let Some(active) = active else {
        return Err(Fail::NoTake);
    };
    touch();

    let rm = recorder(app);
    let Some(mut samples) = rm.stop_recording(BINDING_ID, active.cancel_generation) else {
        return Err(Fail::Cancelled);
    };
    // Undo the zero padding the recorder adds to clips under one second.
    if samples.len() == PADDED_LEN {
        while samples.last() == Some(&0.0) {
            samples.pop();
        }
    }
    let input_silent = rm.last_input_silent();

    let text = sentence_for(&active.round, active.index).ok_or(Fail::BadRequest)?;
    let role = role_of(&active.round, active.index);
    let analysis = analyse(&samples);
    let issues = judge(
        &analysis,
        &active.round,
        text.split_whitespace().count(),
        input_silent,
    );

    let dir = setup_dir(app)?;
    let file = format!("{}/{:02}.wav", active.round, active.index);
    let path = dir.join(&file);
    let saved = path
        .parent()
        .map(fs::create_dir_all)
        .transpose()
        .map_err(anyhow::Error::from)
        .and_then(|_| save_wav_file(&path, &samples));
    if let Err(e) = saved {
        warn!("voice setup: cannot save {}: {e:#}", path.display());
        return Err(Fail::Storage);
    }

    let take = Take {
        round: active.round,
        index: active.index,
        text: text.to_string(),
        file,
        role: role.to_string(),
        duration_s: analysis.duration_s,
        peak: analysis.peak,
        loudness_db: analysis.loudness_db,
        noise_db: analysis.noise_db,
        accepted: issues.is_empty(),
        issues,
        kept_despite_issues: false,
        recorded_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        microphone: get_settings(app)
            .selected_microphone
            .unwrap_or_else(|| "default".to_string()),
    };

    let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let mut manifest = load_manifest(&dir);
    manifest.upsert(take.clone());
    save_manifest(&dir, &manifest)?;
    export_fixtures(&dir, &manifest);
    Ok(take)
}

/// Keep a take although a check failed.
pub fn accept_take(app: &AppHandle, round: &str, index: u32) -> Result<VoiceSetupStatus, Fail> {
    touch();
    let dir = setup_dir(app)?;
    let _files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let mut manifest = load_manifest(&dir);
    let Some(take) = manifest
        .takes
        .iter_mut()
        .find(|t| t.round == round && t.index == index)
    else {
        return Err(Fail::NoTake);
    };
    if !take.accepted {
        take.accepted = true;
        take.kept_despite_issues = !take.issues.is_empty();
    }
    save_manifest(&dir, &manifest)?;
    export_fixtures(&dir, &manifest);
    if is_check_round(round) {
        return Ok(build_check_status(&manifest));
    }
    Ok(build_status(&manifest, fixture_dir(&dir).is_some()))
}

/* ---------- capture mode: test clips for the harness ----------------------- */

/// One line per held-out clip, in the format `tests/run_harness.py` reads.
fn fixture_lines(manifest: &Manifest) -> Vec<String> {
    manifest
        .takes
        .iter()
        .filter(|t| t.accepted && (t.role == "test" || t.role == "check"))
        .map(|t| {
            let mut line = serde_json::json!({
                "file": t.file,
                "ref": t.text,
                "group": format!("me-{}", t.round),
            });
            if t.kept_despite_issues {
                line["kept_despite"] = serde_json::json!(t.issues);
            }
            line.to_string()
        })
        .collect()
}

/// Copy the accepted held-out clips and their text to the fixture folder.
/// Profile clips are never copied: they must not be scored.
fn export_fixtures(dir: &Path, manifest: &Manifest) {
    let Some(target) = fixture_dir(dir) else {
        return;
    };
    let copy = || -> std::io::Result<()> {
        for take in manifest
            .takes
            .iter()
            .filter(|t| t.accepted && (t.role == "test" || t.role == "check"))
        {
            let from = dir.join(&take.file);
            let to = target.join(&take.file);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            let stale = match (fs::metadata(&from), fs::metadata(&to)) {
                (Ok(a), Ok(b)) => a.len() != b.len() || a.modified().ok() > b.modified().ok(),
                _ => true,
            };
            if stale {
                fs::copy(&from, &to)?;
            }
        }
        let mut body = fixture_lines(manifest).join("\n");
        body.push('\n');
        fs::write(target.join("manifest.jsonl"), body)
    };
    if let Err(e) = copy() {
        warn!(
            "voice setup: cannot export test clips to {}: {e}",
            target.display()
        );
    }
}

/* ---------- live level ------------------------------------------------------ */

/// Called for every level frame the recorder produces. Forwards them to the
/// main window only while a take is being recorded.
pub fn on_levels(app: &AppHandle, levels: &[f32]) {
    if !RECORDING.load(Ordering::Relaxed) {
        return;
    }
    let now = now_ms();
    if now.saturating_sub(LAST_LEVEL_MS.load(Ordering::Relaxed)) < LEVEL_THROTTLE_MS {
        return;
    }
    LAST_LEVEL_MS.store(now, Ordering::Relaxed);
    let _ = app.emit_to("main", LEVEL_EVENT, levels.to_vec());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32, amplitude: f32) -> Vec<f32> {
        (0..(secs * SAMPLE_RATE) as usize)
            .map(|i| amplitude * (i as f32 * 0.05).sin())
            .collect()
    }

    /// Speech-like: `speech_secs` of tone inside a quieter room tone.
    fn spoken(total_secs: f32, speech_secs: f32, speech: f32, room: f32) -> Vec<f32> {
        let mut samples = tone(total_secs, room);
        let start = ((total_secs - speech_secs) / 2.0 * SAMPLE_RATE) as usize;
        for (i, s) in tone(speech_secs, speech).into_iter().enumerate() {
            samples[start + i] = s;
        }
        samples
    }

    fn take(round: &str, index: u32, accepted: bool) -> Take {
        Take {
            round: round.to_string(),
            index,
            text: SENTENCES[(index - 1) as usize].to_string(),
            file: format!("{round}/{index:02}.wav"),
            role: role_for(index).to_string(),
            duration_s: 4.0,
            peak: 0.3,
            loudness_db: -20.0,
            noise_db: -60.0,
            issues: if accepted {
                vec![]
            } else {
                vec![TakeIssue::TooQuiet]
            },
            accepted,
            kept_despite_issues: false,
            recorded_at: "2026-12-09T00:00:00Z".to_string(),
            microphone: "default".to_string(),
        }
    }

    #[test]
    fn sentences_are_distinct_and_plain() {
        for (i, a) in SENTENCES.iter().enumerate() {
            assert!(a.split_whitespace().count() >= 8, "{a}");
            assert!(!a.chars().any(|c| c.is_ascii_digit()), "{a}");
            assert!(!SENTENCES[i + 1..].contains(a), "{a}");
        }
        assert!(PROFILE_SENTENCES < SENTENCES.len());
    }

    #[test]
    fn a_clear_take_passes_every_round() {
        let words = 11;
        assert!(judge(
            &analyse(&spoken(5.0, 3.5, 0.2, 0.001)),
            "normal",
            words,
            false
        )
        .is_empty());
        assert!(judge(
            &analyse(&spoken(5.0, 3.5, 0.02, 0.0005)),
            "quiet",
            words,
            false
        )
        .is_empty());
        assert!(judge(
            &analyse(&spoken(5.0, 3.5, 0.006, 0.0005)),
            "whisper",
            words,
            false
        )
        .is_empty());
    }

    #[test]
    fn each_fault_is_named() {
        let words = 11;
        assert_eq!(
            judge(&analyse(&vec![0.0; 80_000]), "normal", words, false),
            vec![TakeIssue::Silent]
        );
        assert_eq!(
            judge(
                &analyse(&spoken(5.0, 3.5, 0.2, 0.001)),
                "normal",
                words,
                true
            ),
            vec![TakeIssue::Silent]
        );
        assert_eq!(
            judge(&analyse(&tone(0.5, 0.2)), "normal", words, false),
            vec![TakeIssue::TooShort]
        );
        // Room noise only: nothing stands out from the floor.
        assert_eq!(
            judge(&analyse(&tone(5.0, 0.001)), "normal", words, false),
            vec![TakeIssue::TooQuiet]
        );
        // A level fine for a whisper is too quiet for the normal round.
        let faint = analyse(&spoken(5.0, 3.5, 0.004, 0.0005));
        assert_eq!(
            judge(&faint, "normal", words, false),
            vec![TakeIssue::TooQuiet]
        );
        assert!(judge(&faint, "whisper", words, false).is_empty());
        assert_eq!(
            judge(
                &analyse(&spoken(5.0, 3.5, 1.0, 0.001)),
                "normal",
                words,
                false
            ),
            vec![TakeIssue::Clipped]
        );
        // Eleven words cannot be said in a second and a half, or take 30 s.
        assert_eq!(
            judge(
                &analyse(&spoken(1.5, 1.2, 0.2, 0.001)),
                "normal",
                words,
                false
            ),
            vec![TakeIssue::WrongLength]
        );
        assert_eq!(
            judge(
                &analyse(&spoken(30.0, 9.0, 0.2, 0.001)),
                "normal",
                words,
                false
            ),
            vec![TakeIssue::WrongLength]
        );
    }

    #[test]
    fn digital_silence_does_not_count_as_a_quiet_room() {
        // Steady sound at a passable level, with nothing standing out of it.
        let steady = tone(5.0, 0.01);
        assert_eq!(
            judge(&analyse(&steady), "normal", 11, false),
            vec![TakeIssue::TooQuiet]
        );
        // The zeros a just-opened microphone sends must not change that.
        let mut opened = vec![0.0; 7_000];
        opened.extend(&steady);
        let analysis = analyse(&opened);
        assert!(analysis.noise_db > -50.0, "{analysis:?}");
        assert_eq!(
            judge(&analysis, "normal", 11, false),
            vec![TakeIssue::TooQuiet]
        );
    }

    #[test]
    fn status_resumes_at_the_first_sentence_without_an_accepted_take() {
        let mut manifest = Manifest::default();
        let fresh = build_status(&manifest, false);
        assert_eq!(fresh.total, 18);
        assert_eq!(fresh.done, 0);
        assert_eq!(
            fresh.next,
            Some(TakePosition {
                round: "normal".into(),
                index: 1
            })
        );

        manifest.upsert(take("normal", 1, true));
        manifest.upsert(take("normal", 2, false));
        manifest.upsert(take("normal", 3, true));
        let status = build_status(&manifest, false);
        assert_eq!(status.done, 2);
        assert_eq!(
            status.next,
            Some(TakePosition {
                round: "normal".into(),
                index: 2
            })
        );

        // A redo replaces the take instead of adding a second one.
        manifest.upsert(take("normal", 2, true));
        assert_eq!(manifest.takes.len(), 3);
        assert_eq!(build_status(&manifest, false).next.unwrap().index, 4);

        for round in ROUNDS {
            for index in 1..=PROFILE_SENTENCES as u32 {
                manifest.upsert(take(round, index, true));
            }
        }
        let done = build_status(&manifest, false);
        assert_eq!((done.done, done.total, done.next), (18, 18, None));
        assert_eq!(done.seconds_left, 0);

        // Capture mode asks for every sentence, so the same takes are a start.
        let capture = build_status(&manifest, true);
        assert_eq!(capture.total, 60);
        assert_eq!(capture.sentences.len(), 20);
        assert_eq!(
            capture.next,
            Some(TakePosition {
                round: "normal".into(),
                index: PROFILE_SENTENCES as u32 + 1
            })
        );
    }

    #[test]
    fn a_take_for_changed_text_does_not_count() {
        let mut manifest = Manifest::default();
        let mut old = take("normal", 1, true);
        old.text = "An earlier sentence.".to_string();
        manifest.upsert(old);
        let status = build_status(&manifest, false);
        assert_eq!(status.done, 0);
        assert!(status.takes.is_empty());
    }

    #[test]
    fn only_accepted_held_out_clips_become_fixtures() {
        let mut manifest = Manifest::default();
        manifest.upsert(take("normal", 1, true)); // profile: never exported
        manifest.upsert(take("normal", 7, true));
        manifest.upsert(take("whisper", 8, false)); // not accepted
        let mut kept = take("quiet", 9, false);
        kept.accepted = true;
        kept.kept_despite_issues = true;
        manifest.upsert(kept);

        let lines = fixture_lines(&manifest);
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(first["file"], "normal/07.wav");
        assert_eq!(first["ref"], SENTENCES[6]);
        assert_eq!(first["group"], "me-normal");
        let second: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(second["group"], "me-quiet");
        assert_eq!(second["kept_despite"][0], "too_quiet");
        assert!(lines.iter().all(|l| !l.contains("/01.wav")));
    }

    #[test]
    fn fixtures_are_copied_only_in_capture_mode() {
        let root = std::env::temp_dir().join(format!("voice-capture-test-{}", now_ms()));
        let setup = root.join("setup");
        let fixtures = root.join("fixtures");
        fs::create_dir_all(setup.join("normal")).unwrap();
        fs::write(setup.join("normal/01.wav"), b"profile").unwrap();
        fs::write(setup.join("normal/07.wav"), b"test").unwrap();
        let mut manifest = Manifest::default();
        manifest.upsert(take("normal", 1, true));
        manifest.upsert(take("normal", 7, true));

        // No pointer file: nothing is written anywhere.
        export_fixtures(&setup, &manifest);
        assert!(!fixtures.exists());

        fs::create_dir_all(&fixtures).unwrap();
        fs::write(
            setup.join(FIXTURE_POINTER_FILE),
            fixtures.to_string_lossy().as_bytes(),
        )
        .unwrap();
        export_fixtures(&setup, &manifest);
        if crate::edition::is_student_edition() {
            // The public build ignores the pointer file: nothing is copied.
            assert!(fs::read_dir(&fixtures).unwrap().next().is_none());
            let _ = fs::remove_dir_all(&root);
            return;
        }
        assert_eq!(fs::read(fixtures.join("normal/07.wav")).unwrap(), b"test");
        assert!(!fixtures.join("normal/01.wav").exists());
        let listed = fs::read_to_string(fixtures.join("manifest.jsonl")).unwrap();
        assert_eq!(listed.lines().count(), 1);

        save_manifest(&setup, &manifest).unwrap();
        assert_eq!(load_manifest(&setup).takes, manifest.takes);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_second_script_is_separate_and_fully_held_out() {
        for (i, a) in CHECK_SENTENCES.iter().enumerate() {
            assert!(!CHECK_SENTENCES[i + 1..].contains(a), "{a}");
            assert!(!SENTENCES.contains(a), "{a}");
        }
        assert_eq!(style_of("check-whisper"), "whisper");
        assert_eq!(style_of("quiet"), "quiet");
        assert_eq!(sentence_for("check-normal", 1), Some(CHECK_SENTENCES[0]));
        assert_eq!(sentence_for("normal", 20), Some(SENTENCES[19]));
        assert_eq!(sentence_for("check-normal", 21), None);
        assert_eq!(sentence_for("check-normal", 0), None);
        assert_eq!(sentence_for("loud", 1), None);
        assert_eq!(role_of("check-quiet", 1), "check");
        assert_eq!(role_of("quiet", 1), "profile");

        let mut manifest = Manifest::default();
        let fresh = build_check_status(&manifest);
        assert_eq!(
            (fresh.done, fresh.total, fresh.profile_sentences),
            (0, 60, 0)
        );
        assert_eq!(
            fresh.next,
            Some(TakePosition {
                round: "check-normal".into(),
                index: 1
            })
        );

        let mut check = take("check-normal", 1, true);
        check.text = CHECK_SENTENCES[0].to_string();
        check.role = role_of("check-normal", 1).to_string();
        manifest.upsert(check);
        manifest.upsert(take("normal", 1, true));
        // Each script counts only its own takes.
        assert_eq!(build_check_status(&manifest).done, 1);
        assert_eq!(build_check_status(&manifest).next.unwrap().index, 2);
        assert_eq!(build_status(&manifest, true).done, 1);
        assert_eq!(build_status(&manifest, true).total, 60);

        // Every clip of the second script is a test clip, the first included.
        let lines = fixture_lines(&manifest);
        assert_eq!(lines.len(), 1);
        let line: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(line["file"], "check-normal/01.wav");
        assert_eq!(line["ref"], CHECK_SENTENCES[0]);
        assert_eq!(line["group"], "me-check-normal");
    }

    #[test]
    fn a_real_whisper_passes_and_an_empty_room_does_not() {
        // Measured on the built-in microphone: the faintest whisper was -56 dB
        // with the room at -72 dB; a silent room peaked at -65 dB over -71 dB.
        let amp = |db: f32| 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        let words = 11;
        let whisper = analyse(&spoken(5.0, 3.5, amp(-56.0), amp(-72.0)));
        assert!(judge(&whisper, "whisper", words, false).is_empty());
        assert!(judge(&whisper, "check-whisper", words, false).is_empty());
        let room = analyse(&spoken(5.0, 3.5, amp(-65.0), amp(-71.0)));
        assert_eq!(
            judge(&room, "whisper", words, false),
            vec![TakeIssue::TooQuiet]
        );
        // The quiet round keeps its own, higher limit.
        assert_eq!(
            judge(&whisper, "quiet", words, false),
            vec![TakeIssue::TooQuiet]
        );
    }
}
