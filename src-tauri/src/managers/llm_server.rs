//! Local AI cleanup: runs llama.cpp's `llama-server` as a child process that
//! listens on 127.0.0.1 only, downloads its model on request, and stops it
//! when it has been idle.
//!
//! Lifecycle (PLAN.md 10.3, 10.4):
//! - Off means off: nothing here starts unless the AI cleanup switch is on
//!   and the provider is `local`.
//! - The talk key's key-down calls [`LlmServerManager::prewarm`], so loading
//!   the model hides behind the speech.
//! - After the last use the server is stopped after the same idle window as
//!   the speech model ("Unload Model" setting). Stopping frees all of its
//!   memory; the process is never left sleeping.
//! - On Windows the child sits in a job object that kills it when Sotto
//!   exits, even after a crash. On macOS and Linux a small shell guard
//!   does the same (see `GUARD_SCRIPT`).
//!
//! Process handling follows OpenWhispr src/helpers/llamaServer.js (MIT, see
//! THIRD_PARTY_NOTICES.md): loopback host, explicit context size, capped
//! prompt cache, `enable_thinking: false`, idle stop. The code is new.

use crate::local_cleanup::{self, Rejection};
use crate::managers::model::ModelManager;
use crate::settings::{get_settings, AppSettings};
use futures_util::StreamExt;
use hf_hub::api::tokio::CancellationToken;
use log::{debug, info, warn};
use serde::Serialize;
use specta::Type;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

/// Provider id of cleanup on this computer, beside `custom` in settings.
pub const LOCAL_PROVIDER_ID: &str = "local";
/// `ai_cleanup_model` value that lets Sotto choose by computer strength.
pub const AUTO_MODEL: &str = "auto";

/// Event with no payload: the status shown in settings changed.
pub const STATUS_EVENT: &str = "ai-cleanup-status-changed";
/// Event with [`DownloadProgress`]: model download progress.
pub const PROGRESS_EVENT: &str = "ai-cleanup-download-progress";

/// A cleanup model Sotto can download. Files, sizes and SHA-256 were read
/// from Hugging Face on 2026-12-18 and the downloads checked against them.
///
/// Licences (read from the model cards on 2026-12-18; not legal advice):
/// - OpenWhispr Text Edit 0.8B is GNU AGPL-3.0. Sotto never bundles or hosts
///   it: each computer downloads it from OpenWhispr's own Hugging Face page,
///   and the licence and credit are shown before the download and in
///   THIRD-PARTY-NOTICES. Non-commercial use only.
/// - The two Qwen3.5 models (quantized by unsloth) are Apache-2.0.
#[derive(Debug, Clone, Copy)]
pub struct CleanupModel {
    pub id: &'static str,
    pub file_name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// The system prompt this model was trained on, when it has its own.
    /// `None`: it uses Sotto's prompt.
    pub tuned_prompt: Option<&'static str>,
}

/// The first entry is the default and the only one students are offered.
pub const MODELS: [CleanupModel; 3] = [
    CleanupModel {
        id: "openwhispr-text-edit-0.8b",
        file_name: "openwhispr-text-edit-0.8b-v1-Q8_0.gguf",
        url: "https://huggingface.co/OpenWhispr/openwhispr-text-edit-0.8b-GGUF/resolve/10d3c105d746f24f3ea7e18b151fef77ef62a39b/openwhispr-text-edit-0.8b-v1-Q8_0.gguf",
        size: 811_843_616,
        sha256: "679ae96080489d6f97fd50222d59f9b25a7401973325ae383e700e127ecf989b",
        tuned_prompt: Some(local_cleanup::OPENWHISPR_TUNED_PROMPT),
    },
    CleanupModel {
        id: "qwen3.5-2b",
        file_name: "Qwen3.5-2B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
        size: 1_280_835_840,
        sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        tuned_prompt: None,
    },
    CleanupModel {
        id: "qwen3.5-0.8b",
        file_name: "Qwen3.5-0.8B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0/Qwen3.5-0.8B-Q4_K_M.gguf",
        size: 532_517_120,
        sha256: "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517",
        tuned_prompt: None,
    },
];

/// The models this edition offers. Students get the OpenWhispr model only
/// (decision 2026-12-19: it scored 26/27, the stock Qwen 2B 25/27, and the 2B
/// obeyed a dictated "say hello"). The two Qwen models stay selectable in the
/// default build.
pub fn offered_models() -> &'static [CleanupModel] {
    if crate::edition::is_student_edition() {
        &MODELS[..1]
    } else {
        &MODELS[..]
    }
}

pub fn find_model(id: &str) -> Option<&'static CleanupModel> {
    offered_models().iter().find(|m| m.id == id)
}

/// A model that may be downloaded: an offered one, or Prompt mode's (which is
/// not a cleanup choice in the student edition, but can be fetched there).
fn find_downloadable(id: &str) -> Option<&'static CleanupModel> {
    find_model(id).or_else(|| (id == crate::styles::PROMPT_MODEL_ID).then(prompt_model))
}

/// The model Prompt mode runs on: it restructures text, which the 0.8B
/// cleanup model cannot do.
pub fn prompt_model() -> &'static CleanupModel {
    MODELS
        .iter()
        .find(|m| m.id == crate::styles::PROMPT_MODEL_ID)
        .unwrap_or(&MODELS[1])
}

/// The model "auto" means: always the first one.
pub fn default_model() -> &'static CleanupModel {
    &MODELS[0]
}

// ---------------------------------------------------------------------------
// Timing. Starting values from the 2026-12-18 measurements (see PROGRESS.md);
// all are upper bounds after which the words are typed without cleanup.
// ---------------------------------------------------------------------------

/// Process start to model loaded. The first start after a graphics driver
/// change compiles shaders (measured 32 s on the Radeon 890M once).
const STARTUP_TIMEOUT: Duration = Duration::from_secs(120);
/// After key release, how long a dictation waits for a server that is still
/// starting before typing the words without cleanup.
const READY_WAIT: Duration = Duration::from_secs(6);
/// Answer time allowed: a base plus a share per input word, capped.
pub(crate) fn answer_timeout(text: &str) -> Duration {
    let words = text.split_whitespace().count() as u64;
    Duration::from_millis((3_000 + words * 60).min(15_000))
}
/// A prewarm keeps the server for at least this long even in "unload
/// immediately" mode, so a dictation in progress finds it running.
const MIN_PREWARM_HOLD: Duration = Duration::from_secs(60);
const HEALTH_POLL: Duration = Duration::from_millis(50);
const STDERR_TAIL_LINES: usize = 20;

/// Which check an answer must pass before it may replace the user's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // `Rewrite` is for prompt mode and styles
pub enum SafetyNet {
    /// Cleanup: the speaker's words must survive, apart from fillers and what
    /// they took back themselves ([`local_cleanup::check_answer`]).
    KeepWords,
    /// An instruction meant to reword the text (prompt mode, styles): the
    /// words may change, but an empty, runaway, repeated or cut-off answer is
    /// refused ([`local_cleanup::check_rewrite`]).
    Rewrite,
}

impl SafetyNet {
    pub fn check(self, raw: &str, answer: &str) -> Result<(), Rejection> {
        match self {
            SafetyNet::KeepWords => local_cleanup::check_answer(raw, answer),
            SafetyNet::Rewrite => local_cleanup::check_rewrite(raw, answer),
        }
    }

    /// How long to wait for a server that is still loading. A rewrite was asked
    /// for by name ("prompt mode"), and its model is loaded on demand when the
    /// cleanup model is the one running, so it waits much longer.
    fn ready_wait(self) -> Duration {
        match self {
            SafetyNet::KeepWords => READY_WAIT,
            SafetyNet::Rewrite => Duration::from_secs(40),
        }
    }

    /// A rewrite is longer than a cleanup and the larger model is slower.
    fn timeout_for(self, text: &str) -> Duration {
        match self {
            SafetyNet::KeepWords => answer_timeout(text),
            // The 2B model measured 3 to 17 s for a long dictation on a busy
            // laptop: 8 s plus 0.3 s a word, at most 45 s.
            SafetyNet::Rewrite => {
                let words = text.split_whitespace().count() as u64;
                Duration::from_millis((8_000 + words * 300).min(45_000))
            }
        }
    }

    /// A rewrite may come out longer than what was said.
    fn max_tokens_for(self, text: &str) -> usize {
        match self {
            SafetyNet::KeepWords => local_cleanup::max_tokens_for(text),
            SafetyNet::Rewrite => (local_cleanup::max_tokens_for(text) * 2).min(2048),
        }
    }
}

/// How a dictation is cleaned: which steps run and how long it may take.
#[derive(Debug, Clone)]
pub struct CleanPlan {
    /// Apply the fixed spoken-command rules (`cleanup_rules`) before the
    /// model and again to its answer.
    pub rules: bool,
    /// Parts longer than this many words are cleaned one at a time; 0 sends
    /// the whole text at once.
    pub part_words: usize,
    /// After this long, parts not cleaned yet are typed as spoken.
    pub budget: Duration,
    /// How many parts may be with the model at once (the server's slots).
    pub slots: usize,
}

impl CleanPlan {
    /// What the app uses for this text.
    pub fn standard(text: &str) -> Self {
        Self {
            rules: true,
            part_words: local_cleanup::PART_WORDS,
            budget: local_cleanup::cleanup_budget(text),
            slots: SERVER_SLOTS,
        }
    }
}

/// What `clean_text` did.
#[derive(Debug, Clone)]
pub struct CleanResult {
    /// The text to type: cleaned parts, and any part that could not be
    /// cleaned as it was spoken (after the rules), in the original order.
    pub text: String,
    pub parts: usize,
    pub parts_cleaned: usize,
    /// Why the first part that was not cleaned was not, if any.
    pub first_error: Option<CleanupError>,
    /// The rules changed the text (a spoken "scratch that" was applied).
    pub rules_changed: bool,
    /// What the model answered for each part it answered, checked or not
    /// (for the log and the evaluation).
    pub answers: Vec<String>,
}

/// Cleans `raw`: rules, then the model part by part with the safety net on
/// each part. `complete` sends one part (already wrapped by the caller's
/// choice of prompt) and returns the model's answer, unchecked.
///
/// Never loses or reorders words: a part whose answer fails a check, or that
/// is not reached before the budget runs out, is typed as spoken. Parts stay
/// in order.
pub async fn clean_text<F, Fut>(raw: &str, plan: &CleanPlan, complete: F) -> CleanResult
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<String, CleanupError>>,
{
    let ruled = if plan.rules {
        crate::cleanup_rules::apply(raw)
    } else {
        raw.trim().to_string()
    };
    let rules_changed = plan.rules && ruled != raw.trim();
    let mut result = CleanResult {
        text: ruled.clone(),
        parts: 0,
        parts_cleaned: 0,
        first_error: None,
        rules_changed,
        answers: Vec::new(),
    };
    if !local_cleanup::worth_cleaning(&ruled) {
        return result;
    }
    if ruled.split_whitespace().count() > local_cleanup::MAX_WORDS_FOR_MODEL {
        result.first_error = Some(CleanupError::TooLong);
        return result;
    }
    let parts = if plan.part_words == 0 {
        vec![ruled.clone()]
    } else {
        local_cleanup::split_into_parts(&ruled, plan.part_words)
    };
    result.parts = parts.len();
    let deadline = Instant::now() + plan.budget;
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    // Up to `slots` parts are with the model at once; answers come back in
    // the parts' order.
    let complete = &complete;
    let answers: Vec<(String, Result<String, CleanupError>)> =
        futures_util::stream::iter(parts.into_iter().map(|part| async move {
            let left = deadline.saturating_duration_since(Instant::now());
            let answer = if left.is_zero() {
                Err(CleanupError::TooSlow)
            } else {
                match tokio::time::timeout(left, complete(part.clone())).await {
                    Ok(answer) => answer,
                    Err(_) => Err(CleanupError::TooSlow),
                }
            };
            (part, answer)
        }))
        .buffered(plan.slots.max(1))
        .collect()
        .await;
    for (part, answer) in answers {
        let answer = answer.and_then(|a| {
            result.answers.push(a.clone());
            local_cleanup::check_answer(&part, &a)
                .map(|_| a)
                .map_err(CleanupError::Rejected)
        });
        match answer {
            Ok(a) => {
                result.parts_cleaned += 1;
                if !a.trim().is_empty() {
                    out.push(a.trim().to_string());
                }
            }
            Err(e) => {
                if result.first_error.is_none() {
                    result.first_error = Some(e);
                }
                out.push(part);
            }
        }
    }
    result.text = out.join(" ");
    // The model adds the punctuation the rules need: a "scratch all that"
    // it left in place is now its own clause and can be applied.
    if plan.rules {
        let after = crate::cleanup_rules::apply(&result.text);
        if after != result.text {
            result.rules_changed = true;
            result.text = after;
        }
    }
    result
}

/// What went wrong, so the caller can tell the user in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupError {
    /// No model file on disk yet.
    NotDownloaded,
    /// This copy of Sotto has no `llama-server`.
    RuntimeMissing,
    /// The server failed to start or crashed; the text is a technical detail.
    StartFailed(String),
    /// Still starting when the dictation ended.
    NotReady,
    /// No answer in time.
    TooSlow,
    /// A request error; technical detail.
    Failed(String),
    /// Too long to send to the model at all; typed as spoken.
    TooLong,
    /// The answer failed a safety check, so the words were kept.
    Rejected(Rejection),
}

// ---------------------------------------------------------------------------
// The server process, usable without a Tauri app (tests, benchmarks).
// ---------------------------------------------------------------------------

/// Where the model runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Device {
    /// A llama.cpp device name such as `Vulkan0`.
    Gpu(String),
    Cpu,
}

/// Requests the server answers at once. A long dictation's parts go two at
/// a time: measured 2026-12-20 on the RTX 5070, 600 words 14.9 s -> 11.3 s
/// and 1500 words 41 s -> 33 s (busy machine). Each slot gets 4096 tokens of
/// context, enough for one part, the prompt and its answer.
pub const SERVER_SLOTS: usize = 2;

/// The arguments Sotto starts llama-server with.
pub fn server_args(model: &Path, port: u16, device: &Device) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--model".into(),
        model.to_string_lossy().into_owned(),
        // Loopback only: nothing outside this computer can reach it.
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        // Unset, llama-server reserves the model's full trained context.
        "--ctx-size".into(),
        (4096 * SERVER_SLOTS).to_string(),
        "--parallel".into(),
        SERVER_SLOTS.to_string(),
        "--no-webui".into(),
        // Thinking off at the server too (PLAN.md trap 10).
        "--reasoning".into(),
        "off".into(),
        // The prompt cache otherwise reserves 8 GB of host memory.
        "--cache-ram".into(),
        "64".into(),
    ];
    match device {
        Device::Gpu(name) => args.extend([
            "--device".into(),
            name.clone(),
            "--n-gpu-layers".into(),
            "99".into(),
        ]),
        Device::Cpu => args.extend([
            "--device".into(),
            "none".into(),
            "--n-gpu-layers".into(),
            "0".into(),
        ]),
    }
    // Cleanup repeats most of the input, so the server can guess the next
    // words from the text it has already seen (the model card recommends
    // it). Measured on the processor 2026-12-19 (48-word answer 0.95-1.2 s ->
    // 0.62-0.72 s, identical answers) and on the RTX 5070 2026-12-20 (100
    // words 6.9 s -> 2.9 s, 40 words 3.0 s -> 1.2 s, same evaluation score;
    // docs/cleanup-eval.md).
    args.extend([
        "--spec-type".into(),
        "ngram-cache".into(),
        "--spec-draft-n-max".into(),
        "32".into(),
    ]);
    args
}

/// One running llama-server.
pub struct ServerProcess {
    child: Mutex<Child>,
    port: u16,
    api_key: String,
    client: reqwest::Client,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
}

impl ServerProcess {
    /// Starts llama-server on a free port. The port is found and released
    /// before llama-server binds it, so another program can take it in
    /// between; when the server reports that, start again on a new port.
    pub fn spawn(runtime: &Path, model: &Path, device: &Device) -> Result<Self, String> {
        let mut last = String::new();
        for attempt in 1..=PORT_ATTEMPTS {
            let port = free_loopback_port().map_err(|e| format!("no free port: {e}"))?;
            let process = Self::spawn_on(port, runtime, model, device)?;
            match process.exit_within(BIND_CHECK_WINDOW) {
                Some(detail) if is_port_conflict(&detail) => {
                    warn!("llama-server could not use port {port} (try {attempt}): {detail}");
                    last = detail;
                }
                _ => return Ok(process),
            }
        }
        Err(format!("no port was free for llama-server: {last}"))
    }

    /// Waits up to `window` for the process to exit; early exits are how a
    /// lost port race shows. Stops early once the port answers and the
    /// process is still running.
    fn exit_within(&self, window: Duration) -> Option<String> {
        let started = Instant::now();
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], self.port));
        while started.elapsed() < window {
            if let Some(detail) = self.exit_detail() {
                return Some(detail);
            }
            if std::net::TcpStream::connect_timeout(&address, Duration::from_millis(20)).is_ok() {
                std::thread::sleep(Duration::from_millis(50));
                return self.exit_detail();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        self.exit_detail()
    }

    fn spawn_on(port: u16, runtime: &Path, model: &Path, device: &Device) -> Result<Self, String> {
        let api_key = random_key();
        let mut command = guarded_command(runtime, &server_args(model, port, device));
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        // Settings meant for someone's own llama.cpp must not change ours.
        for (key, _) in std::env::vars_os() {
            let key = key.to_string_lossy().into_owned();
            if key.starts_with("LLAMA_ARG_") || key == "LLAMA_API_KEY" {
                command.env_remove(&key);
            }
        }
        // A key, so other programs (a web page through the browser, say) can't
        // use the server. Passed by environment to keep it off the command line.
        // The variable llama-server reads is LLAMA_API_KEY (`--help`: "env:
        // LLAMA_API_KEY"); LLAMA_ARG_API_KEY is ignored, which left the server
        // open to any program on this computer until 2026-12-20.
        command.env("LLAMA_API_KEY", &api_key);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start {}: {e}", runtime.display()))?;
        #[cfg(windows)]
        kill_on_exit::assign(&child);
        // On macOS and Linux the guard's stdin pipe is held open by `child`.
        // `ServerProcess::kill` closes it, and so does the operating system
        // if Sotto crashes; either way the guard then stops llama-server.

        let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_TAIL_LINES)));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            // Always drain stderr: a full pipe would block the server.
            let _ = std::thread::Builder::new()
                .name("llama-server-stderr".into())
                .spawn(move || {
                    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                        if let Ok(mut tail) = tail.lock() {
                            if tail.len() == STDERR_TAIL_LINES {
                                tail.pop_front();
                            }
                            tail.push_back(line);
                        }
                    }
                });
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_millis(500))
            .build()
            .map_err(|e| e.to_string())?;
        info!(
            "Started llama-server (pid {}) on 127.0.0.1:{port} with {} on {:?}",
            child.id(),
            model.display(),
            device
        );
        Ok(Self {
            child: Mutex::new(child),
            port,
            api_key,
            client,
            stderr_tail,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn exit_detail(&self) -> Option<String> {
        let status = self.child.lock().ok()?.try_wait().ok()??;
        let tail: Vec<String> = self
            .stderr_tail
            .lock()
            .map(|t| t.iter().cloned().collect())
            .unwrap_or_default();
        Some(format!(
            "llama-server exited ({status}): {}",
            tail.join(" | ")
        ))
    }

    /// Waits until the model is loaded and answering.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<(), String> {
        let started = Instant::now();
        loop {
            if let Some(detail) = self.exit_detail() {
                return Err(detail);
            }
            let health = self
                .client
                .get(self.url("/health"))
                .timeout(Duration::from_millis(250))
                .send()
                .await;
            if matches!(&health, Ok(r) if r.status().is_success()) {
                return Ok(());
            }
            if started.elapsed() > timeout {
                return Err(format!("llama-server not ready after {timeout:?}"));
            }
            tokio::time::sleep(HEALTH_POLL).await;
        }
    }

    /// One chat completion. Returns the answer text, unchecked.
    pub async fn complete(
        &self,
        system_prompt: &str,
        user_content: &str,
        max_tokens: usize,
        timeout: Duration,
    ) -> Result<String, CleanupError> {
        let body = local_cleanup::request_body(system_prompt, user_content, max_tokens);
        let response = self
            .client
            .post(self.url("/v1/chat/completions"))
            .bearer_auth(&self.api_key)
            .timeout(timeout)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    CleanupError::TooSlow
                } else if let Some(detail) = self.exit_detail() {
                    CleanupError::StartFailed(detail)
                } else {
                    CleanupError::Failed(e.to_string())
                }
            })?;
        let status = response.status();
        let json: serde_json::Value = response.json().await.map_err(|e| {
            if e.is_timeout() {
                CleanupError::TooSlow
            } else {
                CleanupError::Failed(e.to_string())
            }
        })?;
        if !status.is_success() {
            return Err(CleanupError::Failed(format!("HTTP {status}: {json}")));
        }
        // An answer stopped by the token limit ends mid-text: never use it.
        if local_cleanup::was_cut_off(&json) {
            return Err(CleanupError::Rejected(Rejection::Truncated));
        }
        local_cleanup::answer_text(&json)
            .ok_or_else(|| CleanupError::Failed("answer had no text".into()))
    }

    /// Runs the system prompt once so the first real dictation finds it
    /// cached and the graphics shaders compiled.
    pub async fn warm_up(&self, system_prompt: &str) {
        let warm = self
            .complete(
                system_prompt,
                &local_cleanup::wrap_transcript(""),
                1,
                STARTUP_TIMEOUT,
            )
            .await;
        if let Err(e) = warm {
            debug!("llama-server warm-up request failed: {e:?}");
        }
    }

    pub fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            if matches!(child.try_wait(), Ok(None)) {
                #[cfg(unix)]
                kill_group(child.id());
                let _ = child.kill();
                let _ = child.wait();
                info!("Stopped llama-server (pid {})", child.id());
            }
        }
    }
}

/// Why a model file could not be accepted.
#[derive(Debug)]
enum VerifyError {
    /// Right size, wrong contents.
    Corrupt,
    Io(std::io::Error),
}

/// How a model file was accepted.
#[derive(Debug, PartialEq, Eq)]
enum Verified {
    /// A marker from an earlier check still matched the file.
    FromMarker,
    /// The whole file was hashed.
    Hashed,
}

/// The note kept next to a model file once it has been checked.
fn marker_path(model: &Path) -> PathBuf {
    let mut name = model.as_os_str().to_owned();
    name.push(".verified");
    PathBuf::from(name)
}

/// What the marker must say for this exact file: the expected hash, the size
/// and the last-changed time. Any change to the file makes it stale.
fn marker_text(model: &Path, sha256: &str) -> Option<String> {
    let meta = model.metadata().ok()?;
    let changed = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!("{sha256} {} {changed}", meta.len()))
}

fn write_marker(model: &Path, sha256: &str) {
    if let Some(text) = marker_text(model, sha256) {
        if let Err(e) = std::fs::write(marker_path(model), text) {
            debug!("could not write the model marker: {e}");
        }
    }
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Checks a model file against its SHA-256, and remembers the answer.
fn verify_model_file(model: &Path, sha256: &str) -> Result<Verified, VerifyError> {
    let wanted = marker_text(model, sha256);
    if let (Some(wanted), Ok(found)) = (&wanted, std::fs::read_to_string(marker_path(model))) {
        if found.trim() == wanted {
            return Ok(Verified::FromMarker);
        }
    }
    let actual = hash_file(model).map_err(VerifyError::Io)?;
    if !actual.eq_ignore_ascii_case(sha256) {
        return Err(VerifyError::Corrupt);
    }
    write_marker(model, sha256);
    Ok(Verified::Hashed)
}

/// Runs a closure when dropped: on every way out of a function, including
/// the future being dropped half way.
struct OnDrop<F: FnMut()>(F);

impl<F: FnMut()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

/// How many ports to try before giving up.
const PORT_ATTEMPTS: usize = 3;
/// How long a new llama-server is watched for an early exit.
const BIND_CHECK_WINDOW: Duration = Duration::from_millis(500);
/// How long `--list-devices` may take. A stuck graphics driver would
/// otherwise hold up every cleanup.
const LIST_DEVICES_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether llama-server's last words say its port was taken.
fn is_port_conflict(detail: &str) -> bool {
    let d = detail.to_lowercase();
    d.contains("couldn't bind")
        || d.contains("could not bind")
        || d.contains("failed to bind")
        || d.contains("address already in use")
        || d.contains("only one usage of each socket address")
}

fn free_loopback_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

fn random_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Randomly seeded hashers: 128 unpredictable bits without a new
    // dependency. The key only has to keep other local programs out.
    let mut a = std::collections::hash_map::RandomState::new().build_hasher();
    a.write_u32(std::process::id());
    let mut b = std::collections::hash_map::RandomState::new().build_hasher();
    b.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

/// `SOTTO_LLAMA_SERVER`, honoured only outside the student edition.
fn dev_runtime_override() -> Option<std::ffi::OsString> {
    runtime_override(
        crate::edition::is_student_edition(),
        std::env::var_os("SOTTO_LLAMA_SERVER"),
    )
}

fn runtime_override(
    student: bool,
    from_env: Option<std::ffi::OsString>,
) -> Option<std::ffi::OsString> {
    if student {
        None
    } else {
        from_env
    }
}

/// Lists llama.cpp's devices (`--list-devices`) and picks where to run.
///
/// Dedicated card by name: NVIDIA, AMD Radeon RX/Pro. Otherwise the
/// processor: measured 2026-12-18, the integrated Radeon 890M was no faster
/// than the 12-core processor for the 2B model and took 2 to 4 s longer to
/// start, and the processor leaves the graphics memory to the speech model.
pub fn pick_device(list_devices_output: &str) -> Device {
    for line in list_devices_output.lines() {
        let line = line.trim();
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        if !name.starts_with("Vulkan") && !name.starts_with("CUDA") {
            continue;
        }
        if is_dedicated_gpu(rest) {
            return Device::Gpu(name.to_string());
        }
    }
    Device::Cpu
}

fn is_dedicated_gpu(description: &str) -> bool {
    let d = description.to_lowercase();
    d.contains("nvidia")
        || d.contains("geforce")
        || d.contains("quadro")
        || d.contains("radeon rx")
        || d.contains("radeon pro")
}

fn list_devices(runtime: &Path) -> String {
    let mut command = Command::new(runtime);
    command.arg("--list-devices");
    match run_with_timeout(command, LIST_DEVICES_TIMEOUT) {
        Ok(stdout) => stdout,
        Err(e) => {
            warn!("llama-server --list-devices failed: {e}");
            String::new()
        }
    }
}

/// Runs a command with no window and no input, and returns what it printed.
/// A command still running after `timeout` is killed.
fn run_with_timeout(mut command: Command, timeout: Duration) -> Result<String, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    // Read the output on another thread so a full pipe cannot stall the child.
    let mut stdout = child.stdout.take().ok_or("no output pipe")?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(format!("no answer after {timeout:?}"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let bytes = reader.join().map_err(|_| "reader thread failed")?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The command that starts llama-server (without output settings).
///
/// Windows: llama-server directly; `kill_on_exit` ties it to Sotto.
#[cfg(windows)]
fn guarded_command(runtime: &Path, args: &[String]) -> Command {
    let mut command = Command::new(runtime);
    command.args(args).stdin(Stdio::null());
    command
}

/// macOS and Linux have no job objects, and a program cannot ask to be killed
/// when its parent dies (Linux's `PR_SET_PDEATHSIG` does not exist on macOS).
/// So llama-server runs under a small shell guard instead:
/// - the guard has its own process group, and `kill_group` stops the whole
///   group (guard, watcher and llama-server) at once;
/// - the guard's stdin is a pipe whose only write end is Sotto's. When Sotto
///   exits or crashes, even by SIGKILL, the operating system closes it, the
///   watcher's `cat` sees end-of-file and stops llama-server.
/// The guard exits with llama-server's own exit status, so early failures
/// (port taken, bad model) are reported exactly as before.
#[cfg(unix)]
const GUARD_SCRIPT: &str = r#"
exec 3<&0
"$@" </dev/null 3<&- &
child=$!
( cat <&3; kill "$child" 2>/dev/null ) >/dev/null 2>&1 &
trap 'kill "$child" 2>/dev/null' TERM INT HUP
wait "$child"
status=$?
exit "$status"
"#;

#[cfg(unix)]
fn guarded_command(runtime: &Path, args: &[String]) -> Command {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(GUARD_SCRIPT)
        .arg("sotto-llama-guard")
        .arg(runtime)
        .args(args)
        .stdin(Stdio::piped())
        .process_group(0);
    command
}

/// Stops the guard's whole process group (the guard is its leader).
#[cfg(unix)]
fn kill_group(guard_pid: u32) {
    // SAFETY: killpg only sends a signal; the id is the group of a child we
    // started and have not yet reaped, so it cannot belong to anything else.
    unsafe {
        libc::killpg(guard_pid as libc::pid_t, libc::SIGKILL);
    }
}

#[cfg(windows)]
mod kill_on_exit {
    //! A job object that kills llama-server when Sotto's last handle to it
    //! closes: on exit, and also when Sotto crashes.
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct IoCounters([u64; 6]);
    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    }

    struct Job(*mut c_void);
    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    fn job() -> Option<&'static Job> {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        JOB.get_or_init(|| {
            // SAFETY: plain Win32 calls; the handle is kept for the life of
            // the process on purpose (closing it is what kills the children).
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let mut limits = ExtendedLimits::default();
                limits.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    &limits as *const ExtendedLimits as *const c_void,
                    std::mem::size_of::<ExtendedLimits>() as u32,
                );
                (ok != 0).then_some(Job(handle))
            }
        })
        .as_ref()
    }

    pub fn assign(child: &std::process::Child) {
        let Some(job) = job() else {
            log::warn!("No job object: llama-server may outlive a crash");
            return;
        };
        // SAFETY: the child's handle is valid while `child` lives.
        let ok = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
        if ok == 0 {
            log::warn!("Could not tie llama-server to Sotto's lifetime");
        }
    }
}

// ---------------------------------------------------------------------------
// The manager in Tauri state.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Readiness {
    Starting,
    Ready,
    Failed(String),
}

struct Running {
    process: Arc<ServerProcess>,
    model_path: PathBuf,
    ready: watch::Receiver<Readiness>,
}

#[derive(Default)]
struct State {
    server: Option<Running>,
    /// Bumped on every use; an idle stop only fires if nothing used the
    /// server since it was scheduled.
    use_generation: u64,
    downloading: Option<(String, CancellationToken)>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AiCleanupModelInfo {
    pub id: String,
    pub size_bytes: f64,
    pub downloaded: bool,
    pub partial_bytes: f64,
}

/// Everything the settings screen shows about AI cleanup.
#[derive(Debug, Clone, Serialize, Type)]
pub struct AiCleanupStatus {
    /// The switch.
    pub enabled: bool,
    /// Cleanup goes to this computer's model (provider `local`).
    pub uses_local_model: bool,
    /// This copy of Sotto includes llama-server.
    pub runtime_available: bool,
    /// The saved choice: `auto` or a model id.
    pub choice: String,
    /// What `auto` picks on this computer.
    pub recommended_model: String,
    /// The model that runs (the choice, or the recommendation for `auto`).
    pub active_model: String,
    pub models: Vec<AiCleanupModelInfo>,
    /// `off`, `starting`, `ready` or `failed`.
    pub server: String,
    pub server_error: Option<String>,
    /// Model id being downloaded.
    pub downloading: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AiCleanupDownloadProgress {
    pub model_id: String,
    pub downloaded: f64,
    pub total: f64,
}

pub struct LlmServerManager {
    app: AppHandle,
    state: Mutex<State>,
    devices: OnceLock<String>,
}

impl LlmServerManager {
    pub fn new(app: &AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app: app.clone(),
            state: Mutex::new(State::default()),
            devices: OnceLock::new(),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn models_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("SOTTO_AI_CLEANUP_DIR") {
            return Some(PathBuf::from(dir));
        }
        crate::portable::resolve_app_data(&self.app, "ai_cleanup").ok()
    }

    /// `llama-server` shipped in the app's resources, or `SOTTO_LLAMA_SERVER`
    /// for development. The public build only ever runs the bundled one: a
    /// program path from the environment is a developer convenience.
    pub fn runtime_path(&self) -> Option<PathBuf> {
        if let Some(path) = dev_runtime_override() {
            let path = PathBuf::from(path);
            return path.is_file().then_some(path);
        }
        let exe = if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        };
        self.app
            .path()
            .resolve(
                format!("resources/llama/{exe}"),
                tauri::path::BaseDirectory::Resource,
            )
            .ok()
            .filter(|p| p.is_file())
    }

    fn device_list(&self) -> &str {
        self.devices.get_or_init(|| match self.runtime_path() {
            Some(runtime) => list_devices(&runtime),
            None => String::new(),
        })
    }

    fn device(&self) -> Device {
        if let Ok(forced) = std::env::var("SOTTO_LLM_DEVICE") {
            return if forced.eq_ignore_ascii_case("cpu") {
                Device::Cpu
            } else {
                Device::Gpu(forced)
            };
        }
        pick_device(self.device_list())
    }

    /// Whether a model's file is on this computer, and how much of an
    /// unfinished download there is.
    pub fn model_info(&self, m: &CleanupModel) -> AiCleanupModelInfo {
        let partial = self
            .model_file(m)
            .map(|p| p.with_extension("gguf.partial"))
            .and_then(|p| p.metadata().ok())
            .map_or(0, |meta| meta.len());
        AiCleanupModelInfo {
            id: m.id.to_string(),
            size_bytes: m.size as f64,
            downloaded: self.is_present(m),
            partial_bytes: partial as f64,
        }
    }

    /// The model currently downloading, if any.
    pub fn downloading_model(&self) -> Option<String> {
        self.lock().downloading.as_ref().map(|(id, _)| id.clone())
    }

    pub fn recommended_model(&self) -> &'static str {
        default_model().id
    }

    fn model_file(&self, model: &CleanupModel) -> Option<PathBuf> {
        Some(self.models_dir()?.join(model.file_name))
    }

    /// A model counts as present when the file has the expected size (it is
    /// checked against its SHA-256 when downloaded).
    fn is_present(&self, model: &CleanupModel) -> bool {
        self.model_file(model)
            .and_then(|p| p.metadata().ok())
            .is_some_and(|m| m.len() == model.size)
    }

    fn active_model_id(&self, settings: &AppSettings) -> &'static str {
        active_model(settings).id
    }

    /// The model file to run: the chosen one. Another file is never swapped
    /// in, because each model has its own prompt.
    ///
    /// A file that is the right size is also checked against its SHA-256, once:
    /// the answer is remembered next to the file. Called on a background
    /// thread, because hashing a model takes a few seconds.
    fn model_to_run(
        &self,
        settings: &AppSettings,
        model: Option<&'static CleanupModel>,
    ) -> Result<PathBuf, CleanupError> {
        let wanted = model.unwrap_or_else(|| model_for(settings));
        if !self.is_present(wanted) {
            return Err(CleanupError::NotDownloaded);
        }
        let path = self.model_file(wanted).ok_or(CleanupError::NotDownloaded)?;
        match verify_model_file(&path, wanted.sha256) {
            Ok(_) => Ok(path),
            Err(VerifyError::Corrupt) => {
                warn!(
                    "{} does not match its SHA-256; removing it",
                    wanted.file_name
                );
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::remove_file(marker_path(&path));
                self.emit_status();
                Err(CleanupError::NotDownloaded)
            }
            Err(VerifyError::Io(e)) => Err(CleanupError::Failed(format!(
                "could not check the AI cleanup model: {e}"
            ))),
        }
    }

    /// Whether dictations should be cleaned on this computer right now.
    pub fn should_run(settings: &AppSettings) -> bool {
        (settings.post_process_enabled && settings.post_process_provider_id == LOCAL_PROVIDER_ID)
            || settings.prompt_mode_enabled
    }

    fn emit_status(&self) {
        let _ = self.app.emit(STATUS_EVENT, ());
    }

    /// Starts the server if it is not running with the right model.
    fn ensure_started(
        self: &Arc<Self>,
    ) -> Result<(Arc<ServerProcess>, watch::Receiver<Readiness>), CleanupError> {
        self.ensure_started_with(None)
    }

    /// `model`: run this one instead of the one the settings call for.
    fn ensure_started_with(
        self: &Arc<Self>,
        model: Option<&'static CleanupModel>,
    ) -> Result<(Arc<ServerProcess>, watch::Receiver<Readiness>), CleanupError> {
        let settings = get_settings(&self.app);
        let model_path = self.model_to_run(&settings, model)?;
        let runtime = self.runtime_path().ok_or(CleanupError::RuntimeMissing)?;
        let device = self.device();

        let mut state = self.lock();
        if let Some(running) = &state.server {
            let failed = matches!(*running.ready.borrow(), Readiness::Failed(_));
            if running.model_path == model_path
                && !failed
                && running.process.exit_detail().is_none()
            {
                return Ok((Arc::clone(&running.process), running.ready.clone()));
            }
        }
        if let Some(old) = state.server.take() {
            old.process.kill();
        }
        let process = Arc::new(
            ServerProcess::spawn(&runtime, &model_path, &device)
                .map_err(CleanupError::StartFailed)?,
        );
        let (tx, rx) = watch::channel(Readiness::Starting);
        state.server = Some(Running {
            process: Arc::clone(&process),
            model_path,
            ready: rx.clone(),
        });
        drop(state);
        self.emit_status();

        let this = Arc::clone(self);
        let starting = Arc::clone(&process);
        let prompt = if model.is_some() || settings.prompt_mode_enabled {
            crate::styles::PROMPT_INSTRUCTION.trim().to_string()
        } else {
            system_prompt_for(&settings)
        };
        tauri::async_runtime::spawn(async move {
            let started = Instant::now();
            let result = starting.wait_ready(STARTUP_TIMEOUT).await;
            let loaded = started.elapsed();
            let readiness = match result {
                Ok(()) => {
                    starting.warm_up(&prompt).await;
                    info!(
                        "llama-server ready: model loaded in {:.2?}, warm-up done at {:.2?}",
                        loaded,
                        started.elapsed()
                    );
                    Readiness::Ready
                }
                Err(e) => {
                    warn!("llama-server failed to start: {e}");
                    starting.kill();
                    Readiness::Failed(e)
                }
            };
            let _ = tx.send(readiness);
            this.emit_status();
        });
        Ok((process, rx))
    }

    /// Called on the talk key's key-down when this dictation will be cleaned.
    /// Starts loading so the model is ready by the time speech ends.
    pub fn prewarm(self: &Arc<Self>) {
        let settings = get_settings(&self.app);
        if !Self::should_run(&settings) {
            return;
        }
        let hold = self.idle_window(&settings).map(|w| w.max(MIN_PREWARM_HOLD));
        self.touch(hold);
        let this = Arc::clone(self);
        // Device listing and spawning take a moment: keep them off the key path.
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = this.ensure_started() {
                debug!("AI cleanup prewarm did not start the server: {e:?}");
            }
        });
    }

    fn idle_window(&self, settings: &AppSettings) -> Option<Duration> {
        settings
            .model_unload_timeout
            .to_seconds()
            .map(Duration::from_secs)
    }

    /// Marks a use and schedules a stop after `idle` with no further use.
    /// Used on its own when a dictation starts, and through `IdleStopGuard`
    /// when one ends.
    fn touch(self: &Arc<Self>, idle: Option<Duration>) {
        let generation = {
            let mut state = self.lock();
            state.use_generation += 1;
            state.use_generation
        };
        let Some(idle) = idle else { return };
        let this = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(idle).await;
            let stopped = {
                let mut state = this.lock();
                if state.use_generation != generation {
                    return;
                }
                state.server.take()
            };
            if let Some(running) = stopped {
                info!("Stopping llama-server after {idle:?} idle");
                running.process.kill();
                this.emit_status();
            }
        });
    }

    /// Cleans one dictation in parts (see [`clean_text`]), with the
    /// spoken-command rules when `rules` is on. `Ok` text is safe to type,
    /// with any part that could not be cleaned as spoken; `Err` means nothing
    /// could be cleaned (server missing, not ready, failed).
    pub async fn clean(
        self: &Arc<Self>,
        text: &str,
        system_prompt: &str,
        rules: bool,
    ) -> Result<CleanResult, CleanupError> {
        let _idle_stop = self.in_use();
        let process = self.ready_server().await?;
        let plan = CleanPlan {
            rules,
            ..CleanPlan::standard(text)
        };
        let started = Instant::now();
        let result = clean_text(text, &plan, |part| {
            let process = Arc::clone(&process);
            async move {
                process
                    .complete(
                        system_prompt,
                        &local_cleanup::wrap_transcript(&part),
                        local_cleanup::max_tokens_for(&part),
                        answer_timeout(&part),
                    )
                    .await
            }
        })
        .await;
        info!(
            "AI cleanup took {:.2?}: {}/{} parts cleaned{}",
            started.elapsed(),
            result.parts_cleaned,
            result.parts,
            result
                .first_error
                .as_ref()
                .map(|e| format!(", first problem: {e:?}"))
                .unwrap_or_default()
        );
        Ok(result)
    }

    /// Runs one instruction over the user's text on this computer's model
    /// (the one chosen in settings, started on demand) and checks the answer.
    ///
    /// This is the one entry point for every feature that sends dictated text
    /// to the local model (cleanup, prompt mode, styles):
    /// - `instruction` is the system message. For the OpenWhispr model build
    ///   it with [`local_cleanup::openwhispr_prompt_with_dictionary`] so
    ///   preferred spellings arrive in the shape it was trained on.
    /// - `text` is sent inside `<transcript>` tags, the model's input format.
    /// - `net` picks the safety check. Any `Err` means: type `text` as it was
    ///   spoken and tell the user why (see `actions::cleanup_notice`).
    ///
    /// Waits at most a few seconds for a server that is still starting, and
    /// gives the model time in proportion to the text's length. Text longer
    /// than [`local_cleanup::MAX_WORDS_FOR_MODEL`] is refused as too slow.
    #[allow(dead_code)] // public API: prompt mode and styles call it directly
    pub async fn run_instruction(
        self: &Arc<Self>,
        instruction: &str,
        text: &str,
        net: SafetyNet,
    ) -> Result<String, CleanupError> {
        self.run_instruction_on(None, instruction, text, net).await
    }

    /// [`Self::run_instruction`] on a chosen model instead of the one the
    /// settings call for (Prompt mode runs on [`prompt_model`]). Switching
    /// models restarts the server, which can take a few seconds.
    pub async fn run_instruction_on(
        self: &Arc<Self>,
        model: Option<&'static CleanupModel>,
        instruction: &str,
        text: &str,
        net: SafetyNet,
    ) -> Result<String, CleanupError> {
        if text.split_whitespace().count() > local_cleanup::MAX_WORDS_FOR_MODEL {
            return Err(CleanupError::TooLong);
        }
        let _idle_stop = self.in_use();
        let waited = Instant::now();
        let process = self.ready_server_with(model, net.ready_wait()).await?;
        let started = Instant::now();
        let answer = process
            .complete(
                instruction,
                &local_cleanup::wrap_transcript(text),
                net.max_tokens_for(text),
                net.timeout_for(text),
            )
            .await?;
        info!(
            "Local model answered in {:.2?} (waited {:.2?} for the server)",
            started.elapsed(),
            started.duration_since(waited)
        );
        net.check(text, &answer).map_err(CleanupError::Rejected)?;
        Ok(answer)
    }

    /// Marks the server as in use until the returned guard drops; then the
    /// idle stop is scheduled again, however the request ended (done, error,
    /// or the task dropped because the user cancelled).
    fn in_use(self: &Arc<Self>) -> OnDrop<impl FnMut()> {
        self.touch(None);
        let manager = Arc::clone(self);
        OnDrop(move || {
            let window = manager.idle_window(&get_settings(&manager.app));
            manager.touch(window);
        })
    }

    /// The running server, started if needed, once it is ready. Waits at most
    /// `READY_WAIT` for one that is still starting.
    async fn ready_server(self: &Arc<Self>) -> Result<Arc<ServerProcess>, CleanupError> {
        self.ready_server_with(None, READY_WAIT).await
    }

    /// [`Self::ready_server`] on a chosen model (`None`: the one the settings
    /// call for), waiting at most `ready_wait` for it to load.
    async fn ready_server_with(
        self: &Arc<Self>,
        model: Option<&'static CleanupModel>,
        ready_wait: Duration,
    ) -> Result<Arc<ServerProcess>, CleanupError> {
        let this = Arc::clone(self);
        let (process, mut ready) =
            tauri::async_runtime::spawn_blocking(move || this.ensure_started_with(model))
                .await
                .map_err(|e| CleanupError::Failed(e.to_string()))??;
        let wait = async {
            loop {
                let current = ready.borrow_and_update().clone();
                match current {
                    Readiness::Ready => return Ok(()),
                    Readiness::Failed(e) => return Err(CleanupError::StartFailed(e)),
                    Readiness::Starting => {
                        if ready.changed().await.is_err() {
                            return Err(CleanupError::StartFailed("server task ended".into()));
                        }
                    }
                }
            }
        };
        tokio::time::timeout(ready_wait, wait)
            .await
            .map_err(|_| CleanupError::NotReady)??;
        Ok(process)
    }

    /// Stops the server now and frees its memory.
    pub fn stop(&self) {
        let running = self.lock().server.take();
        if let Some(running) = running {
            running.process.kill();
            self.emit_status();
        }
    }

    /// Stops the server when settings no longer call for it (switch off, or
    /// another provider chosen).
    pub fn reconcile(&self) {
        if !Self::should_run(&get_settings(&self.app)) {
            self.stop();
        }
    }

    pub fn status(&self) -> AiCleanupStatus {
        let settings = get_settings(&self.app);
        let (server, server_error, downloading) = {
            let state = self.lock();
            let (server, error) = match &state.server {
                None => ("off", None),
                Some(running) => match &*running.ready.borrow() {
                    Readiness::Starting => ("starting", None),
                    Readiness::Ready => ("ready", None),
                    Readiness::Failed(e) => ("failed", Some(e.clone())),
                },
            };
            (
                server.to_string(),
                error,
                state.downloading.as_ref().map(|(id, _)| id.clone()),
            )
        };
        let models = offered_models()
            .iter()
            .map(|m| {
                let partial = self
                    .model_file(m)
                    .map(|p| p.with_extension("gguf.partial"))
                    .and_then(|p| p.metadata().ok())
                    .map_or(0, |meta| meta.len());
                AiCleanupModelInfo {
                    id: m.id.to_string(),
                    size_bytes: m.size as f64,
                    downloaded: self.is_present(m),
                    partial_bytes: partial as f64,
                }
            })
            .collect();
        AiCleanupStatus {
            enabled: settings.post_process_enabled,
            uses_local_model: settings.post_process_provider_id == LOCAL_PROVIDER_ID,
            runtime_available: self.runtime_path().is_some(),
            choice: if find_model(&settings.ai_cleanup_model).is_some() {
                settings.ai_cleanup_model.clone()
            } else {
                AUTO_MODEL.to_string()
            },
            recommended_model: self.recommended_model().to_string(),
            active_model: self.active_model_id(&settings).to_string(),
            models,
            server,
            server_error,
            downloading,
        }
    }

    /// Downloads a model with resume and SHA-256 check. `Ok(false)` when
    /// cancelled; the partial file stays for the next try.
    pub async fn download(self: &Arc<Self>, model_id: &str) -> Result<bool, String> {
        let model =
            find_downloadable(model_id).ok_or_else(|| format!("unknown model {model_id}"))?;
        let dir = self.models_dir().ok_or("no app data folder")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let final_path = dir.join(model.file_name);
        if self.is_present(model) {
            return Ok(true);
        }
        let partial = final_path.with_extension("gguf.partial");
        let token = CancellationToken::new();
        {
            let mut state = self.lock();
            if state.downloading.is_some() {
                return Err("a download is already running".into());
            }
            state.downloading = Some((model.id.to_string(), token.clone()));
        }
        self.emit_status();
        let app = self.app.clone();
        let id = model.id.to_string();
        let result = ModelManager::download_file(
            model.id,
            model.url,
            &partial,
            model.size,
            model.sha256,
            &token,
            &move |downloaded, total| {
                let _ = app.emit(
                    PROGRESS_EVENT,
                    AiCleanupDownloadProgress {
                        model_id: id.clone(),
                        downloaded: downloaded as f64,
                        total: total as f64,
                    },
                );
            },
        )
        .await;
        self.lock().downloading = None;
        let outcome = match result {
            Ok(true) => std::fs::rename(&partial, &final_path)
                .map(|_| {
                    // The download was checked against the hash already.
                    write_marker(&final_path, model.sha256);
                    true
                })
                .map_err(|e| e.to_string()),
            Ok(false) => Ok(false),
            Err(e) => Err(format!("{e:#}")),
        };
        self.emit_status();
        outcome
    }

    pub fn cancel_download(&self) {
        if let Some((_, token)) = &self.lock().downloading {
            token.cancel();
        }
    }
}

/// The model the server runs for these settings: Prompt mode's when it is
/// on, otherwise the cleanup model.
fn model_for(settings: &AppSettings) -> &'static CleanupModel {
    if settings.prompt_mode_enabled {
        prompt_model()
    } else {
        active_model(settings)
    }
}

/// The model that runs for these settings: the saved choice, or the default.
fn active_model(settings: &AppSettings) -> &'static CleanupModel {
    find_model(&settings.ai_cleanup_model).unwrap_or_else(default_model)
}

/// The prompt for the local model. A prompt the user picked themselves wins;
/// otherwise the built-in one: the running model's own tuned prompt, or
/// Sotto's.
pub fn system_prompt_for(settings: &AppSettings) -> String {
    let builtin = || {
        active_model(settings)
            .tuned_prompt
            .unwrap_or(local_cleanup::CLEANUP_PROMPT)
            .trim()
            .to_string()
    };
    settings
        .post_process_selected_prompt_id
        .as_ref()
        .filter(|id| id.as_str() != local_cleanup::LOCAL_CLEANUP_PROMPT_ID)
        .and_then(|id| settings.post_process_prompts.iter().find(|p| &p.id == id))
        .map(|p| p.prompt.trim().to_string())
        .filter(|p| !p.is_empty() && !p.contains("${output}"))
        .unwrap_or_else(builtin)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_public_build_ignores_a_llama_server_path_from_the_environment() {
        let planted = Some(std::ffi::OsString::from("C:\\Temp\\evil.exe"));
        assert_eq!(super::runtime_override(true, planted.clone()), None);
        assert_eq!(super::runtime_override(false, planted.clone()), planted);
    }

    use super::*;

    #[test]
    fn a_model_file_is_hashed_once_and_then_remembered() {
        use sha2::{Digest, Sha256};
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.gguf");
        std::fs::write(&model, b"pretend model bytes").unwrap();
        let hash = format!("{:x}", Sha256::digest(b"pretend model bytes"));

        assert!(matches!(
            verify_model_file(&model, &hash),
            Ok(Verified::Hashed)
        ));
        assert!(marker_path(&model).is_file());
        assert!(matches!(
            verify_model_file(&model, &hash),
            Ok(Verified::FromMarker)
        ));

        // A different expected hash is not covered by the old marker.
        let other = "0".repeat(64);
        assert!(matches!(
            verify_model_file(&model, &other),
            Err(VerifyError::Corrupt)
        ));

        // Same size, different bytes, newer time: hashed again and refused.
        std::fs::write(&model, b"pretend model BYTES").unwrap();
        let later = std::time::SystemTime::now() + Duration::from_secs(10);
        std::fs::File::options()
            .write(true)
            .open(&model)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(matches!(
            verify_model_file(&model, &hash),
            Err(VerifyError::Corrupt)
        ));
    }

    #[test]
    fn a_taken_port_is_recognised_from_the_servers_words() {
        assert!(is_port_conflict(
            "llama-server exited (exit code: 1): couldn't bind HTTP server socket, hostname: 127.0.0.1, port: 51234"
        ));
        assert!(is_port_conflict("Address already in use"));
        assert!(!is_port_conflict(
            "error loading model: tensor 'x' not found"
        ));
    }

    fn sleeper() -> Command {
        #[cfg(windows)]
        {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        }
        #[cfg(not(windows))]
        {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        }
    }

    /// Waits until `file` holds a process id, and returns it.
    #[cfg(unix)]
    fn wait_for_pid(file: &Path) -> i32 {
        let started = Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(file) {
                if let Ok(pid) = text.trim().parse::<i32>() {
                    return pid;
                }
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "no pid written"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(unix)]
    fn process_is_gone(pid: i32, within: Duration) -> bool {
        let started = Instant::now();
        loop {
            // SAFETY: signal 0 only checks that the process exists.
            if unsafe { libc::kill(pid, 0) } != 0 {
                return true;
            }
            if started.elapsed() >= within {
                return false;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// A stand-in for llama-server: writes its pid to `file`, then sleeps.
    #[cfg(unix)]
    fn stand_in_server(file: &Path) -> Command {
        let script = format!("echo $$ > '{}'; exec sleep 300", file.display());
        guarded_command(Path::new("/bin/sh"), &["-c".to_string(), script])
    }

    #[cfg(unix)]
    #[test]
    fn the_guard_stops_the_server_when_sotto_goes_away() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut guard = stand_in_server(&pid_file).spawn().unwrap();
        let server = wait_for_pid(&pid_file);
        // SAFETY: signal 0 only checks that the process exists.
        assert_eq!(unsafe { libc::kill(server, 0) }, 0, "server is running");
        // Sotto going away (even by SIGKILL) closes the pipe; so does this.
        drop(guard.stdin.take());
        assert!(
            process_is_gone(server, Duration::from_secs(10)),
            "the server outlived its parent"
        );
        let _ = guard.wait();
    }

    /// Not a test by itself: the "Sotto" of `sotto_killed_by_force_takes_the_server_with_it`.
    /// Started in its own process with SOTTO_GUARD_PARENT_PIDFILE set, it starts a
    /// guarded stand-in server and then waits to be killed.
    #[cfg(unix)]
    #[test]
    fn guard_parent_helper() {
        let Some(file) = std::env::var_os("SOTTO_GUARD_PARENT_PIDFILE") else {
            return;
        };
        let file = PathBuf::from(file);
        let _guard = stand_in_server(&file.with_extension("server"))
            .spawn()
            .unwrap();
        std::fs::write(&file, std::process::id().to_string()).unwrap();
        std::thread::sleep(Duration::from_secs(120));
    }

    #[cfg(unix)]
    #[test]
    fn sotto_killed_by_force_takes_the_server_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let parent_file = dir.path().join("parent");
        let mut parent = Command::new(std::env::current_exe().unwrap())
            .args(["guard_parent_helper", "--nocapture", "--test-threads=1"])
            .env("SOTTO_GUARD_PARENT_PIDFILE", &parent_file)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        wait_for_pid(&parent_file);
        let server = wait_for_pid(&parent_file.with_extension("server"));
        // SAFETY: signal 0 only checks that the process exists.
        assert_eq!(unsafe { libc::kill(server, 0) }, 0, "server is running");
        // The harshest end there is: no chance to clean up.
        parent.kill().unwrap();
        let _ = parent.wait();
        assert!(
            process_is_gone(server, Duration::from_secs(10)),
            "the server outlived a force-killed Sotto"
        );
    }

    #[cfg(unix)]
    #[test]
    fn killing_the_group_stops_the_guard_and_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut guard = stand_in_server(&pid_file).spawn().unwrap();
        let server = wait_for_pid(&pid_file);
        kill_group(guard.id());
        let _ = guard.wait();
        assert!(
            process_is_gone(server, Duration::from_secs(10)),
            "the server survived kill_group"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_guard_passes_on_the_servers_exit_status_and_output() {
        let mut command = guarded_command(
            Path::new("/bin/sh"),
            &["-c".to_string(), "echo oops >&2; exit 3".to_string()],
        );
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        // Sotto is still alive: its end of the pipe stays open.
        let _sotto = child.stdin.take();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(3));
        assert!(String::from_utf8_lossy(&output.stderr).contains("oops"));
    }

    #[cfg(unix)]
    #[test]
    fn the_guard_does_not_hand_its_input_pipe_to_the_server() {
        // The server reads stdin: it must see end-of-file at once (/dev/null),
        // not wait on Sotto's pipe.
        let mut command = guarded_command(
            Path::new("/bin/sh"),
            &["-c".to_string(), "cat; echo done".to_string()],
        );
        command.stdout(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let _sotto = child.stdin.take();
        let output = child.wait_with_output().unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).contains("done"));
    }

    #[test]
    fn a_stuck_command_is_stopped_at_the_timeout() {
        let started = Instant::now();
        let result = run_with_timeout(sleeper(), Duration::from_millis(300));
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_quick_command_returns_its_output() {
        #[cfg(windows)]
        let mut command = Command::new("cmd");
        #[cfg(windows)]
        command.args(["/C", "echo hello"]);
        #[cfg(not(windows))]
        let mut command = Command::new("echo");
        #[cfg(not(windows))]
        command.arg("hello");
        let out = run_with_timeout(command, Duration::from_secs(10)).unwrap();
        assert!(out.contains("hello"));
    }

    #[test]
    fn on_drop_runs_on_every_way_out() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let runs = Arc::new(AtomicUsize::new(0));
        let guarded = |fail: bool| -> Result<(), ()> {
            let runs = Arc::clone(&runs);
            let _guard = OnDrop(move || {
                runs.fetch_add(1, Ordering::SeqCst);
            });
            if fail {
                return Err(());
            }
            Ok(())
        };
        let _ = guarded(false);
        let _ = guarded(true);
        assert_eq!(runs.load(Ordering::SeqCst), 2);

        // A task dropped half way (the user cancels the dictation).
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let counter = Arc::clone(&runs);
        rt.block_on(async move {
            let cancelled = tokio::time::timeout(Duration::from_millis(20), async move {
                let _guard = OnDrop(move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                });
                std::future::pending::<()>().await;
            })
            .await;
            assert!(cancelled.is_err());
        });
        assert_eq!(runs.load(Ordering::SeqCst), 3);
    }

    // --- clean_text with a stand-in model --------------------------------

    fn run_clean<F, Fut>(raw: &str, plan: &CleanPlan, complete: F) -> CleanResult
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<String, CleanupError>>,
    {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(clean_text(raw, plan, complete))
    }

    fn plan(part_words: usize, budget_ms: u64) -> CleanPlan {
        CleanPlan {
            rules: true,
            part_words,
            budget: Duration::from_millis(budget_ms),
            slots: 1,
        }
    }

    fn model_must_not_run() -> Result<String, CleanupError> {
        panic!("the model must not be called")
    }

    /// Fifteen numbered sentences of five words each.
    fn numbered_text() -> String {
        (1..=15)
            .map(|i| format!("Sentence number {i} is here."))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn clean_text_cleans_every_part_and_keeps_their_order() {
        let raw = numbered_text();
        let r = run_clean(&raw, &plan(20, 5_000), |part| async move { Ok(part) });
        assert_eq!(r.text, raw);
        assert_eq!(r.parts, 4);
        assert_eq!(r.parts_cleaned, 4);
        assert!(r.first_error.is_none());
    }

    #[test]
    fn clean_text_types_a_rejected_part_as_spoken_and_keeps_the_rest() {
        let raw = numbered_text();
        // The model "answers" the third part with one word: rejected.
        let r = run_clean(&raw, &plan(20, 5_000), |part| async move {
            if part.contains("number 9 ") {
                Ok("Okay.".to_string())
            } else {
                Ok(part.to_uppercase())
            }
        });
        assert_eq!(r.parts_cleaned, 3);
        assert!(matches!(r.first_error, Some(CleanupError::Rejected(_))));
        assert!(r.text.contains("Sentence number 9 is here."), "{}", r.text);
        assert!(r.text.starts_with("SENTENCE NUMBER 1 IS HERE."));
        assert_eq!(
            r.text.split_whitespace().count(),
            raw.split_whitespace().count()
        );
    }

    #[test]
    fn clean_text_types_parts_as_spoken_once_the_time_is_up() {
        let raw = numbered_text();
        let r = run_clean(&raw, &plan(20, 300), |part| async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            Ok(part.to_uppercase())
        });
        assert!(r.parts_cleaned >= 1 && r.parts_cleaned < 4, "{r:?}");
        assert_eq!(r.first_error, Some(CleanupError::TooSlow));
        // Cleaned parts first, then the rest as spoken: never reordered.
        assert!(r.text.starts_with("SENTENCE NUMBER 1"));
        assert!(r.text.ends_with("Sentence number 15 is here."));
        assert_eq!(r.text.to_lowercase(), raw.to_lowercase());
    }

    #[test]
    fn clean_text_with_two_slots_runs_parts_at_once_and_keeps_their_order() {
        let raw = numbered_text();
        let mut p = plan(20, 5_000);
        p.slots = 2;
        let started = Instant::now();
        let r = run_clean(&raw, &p, |part| async move {
            // Later parts answer faster: order must still hold.
            let wait = if part.contains("number 1 ") { 150 } else { 50 };
            tokio::time::sleep(Duration::from_millis(wait)).await;
            Ok(part.to_uppercase())
        });
        assert_eq!(r.text, raw.to_uppercase());
        assert_eq!(r.parts_cleaned, 4);
        // Four parts at 150+50+50+50 ms one by one is 300 ms; two at once
        // finish well before that.
        assert!(
            started.elapsed() < Duration::from_millis(290),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_budget_grows_with_length_and_is_capped() {
        assert_eq!(
            local_cleanup::cleanup_budget("a b c"),
            Duration::from_millis(8_045)
        );
        assert_eq!(
            local_cleanup::cleanup_budget(&"w ".repeat(600)),
            Duration::from_millis(17_000)
        );
        assert_eq!(
            local_cleanup::cleanup_budget(&"w ".repeat(5000)),
            Duration::from_secs(30)
        );
    }

    #[test]
    fn the_server_has_a_slot_and_context_per_part() {
        let args = server_args(Path::new("m.gguf"), 1234, &Device::Cpu).join(" ");
        assert!(args.contains(&format!("--parallel {SERVER_SLOTS}")));
        assert!(args.contains(&format!("--ctx-size {}", 4096 * SERVER_SLOTS)));
    }

    #[test]
    fn clean_text_keeps_a_part_whose_model_call_failed() {
        let r = run_clean(
            "Please bring the blue folder tomorrow.",
            &plan(250, 5_000),
            |_| async { Err(CleanupError::Failed("connection refused".into())) },
        );
        assert_eq!(r.text, "Please bring the blue folder tomorrow.");
        assert_eq!(r.parts_cleaned, 0);
    }

    #[test]
    fn clean_text_skips_the_model_for_very_long_text() {
        let raw = "word ".repeat(local_cleanup::MAX_WORDS_FOR_MODEL + 1);
        let r = run_clean(&raw, &plan(250, 5_000), |_| async { model_must_not_run() });
        assert_eq!(r.first_error, Some(CleanupError::TooLong));
        assert_eq!(r.text, raw.trim());
    }

    #[test]
    fn clean_text_applies_the_rules_before_the_model() {
        let r = run_clean(
            "Hey, how's it going? Wait, never mind, scratch that. What are you doing today?",
            &plan(250, 5_000),
            |part| async move {
                assert_eq!(part, "What are you doing today?");
                Ok(part)
            },
        );
        assert_eq!(r.text, "What are you doing today?");
        assert!(r.rules_changed);
    }

    #[test]
    fn clean_text_applies_the_rules_to_the_models_punctuation() {
        let r = run_clean(
            "hi mom im at the store do you need anything scratch all that ill call you instead",
            &plan(250, 5_000),
            |_| async {
                Ok("Hi Mom, I'm at the store. Do you need anything? Scratch all that. I'll call you instead.".to_string())
            },
        );
        assert_eq!(r.text, "I'll call you instead.");
    }

    #[test]
    fn clean_text_without_rules_leaves_commands_to_the_model() {
        let mut p = plan(250, 5_000);
        p.rules = false;
        let raw = "The quiz is Monday. Scratch that. The quiz is Wednesday.";
        let r = run_clean(raw, &p, |part| async move { Ok(part) });
        assert_eq!(r.text, raw);
        assert!(!r.rules_changed);
    }

    #[test]
    fn clean_text_does_not_call_the_model_for_two_words() {
        let r = run_clean("Thanks everyone.", &plan(250, 5_000), |_| async {
            model_must_not_run()
        });
        assert_eq!(r.text, "Thanks everyone.");
        assert_eq!(r.parts, 0);
    }

    #[test]
    fn a_rewrite_safety_net_allows_new_wording() {
        assert_eq!(
            SafetyNet::Rewrite.check(
                "um so write me a function that sorts names",
                "Write a function that sorts a list of names."
            ),
            Ok(())
        );
        assert!(SafetyNet::KeepWords
            .check("Tell him not to include the invoice.", "Okay.")
            .is_err());
    }

    #[test]
    fn the_default_is_the_openwhispr_model() {
        assert_eq!(default_model().id, "openwhispr-text-edit-0.8b");
        assert_eq!(MODELS[0].size, 811_843_616);
    }

    #[test]
    fn students_are_offered_the_openwhispr_model_only() {
        if crate::edition::is_student_edition() {
            assert_eq!(offered_models().len(), 1);
            assert!(find_model("qwen3.5-2b").is_none());
            assert!(find_model("qwen3.5-0.8b").is_none());
        } else {
            assert_eq!(offered_models().len(), 3);
            assert!(find_model("qwen3.5-2b").is_some());
            assert!(find_model("qwen3.5-0.8b").is_some());
        }
        assert!(find_model("openwhispr-text-edit-0.8b").is_some());
    }

    #[test]
    fn each_model_gets_its_own_prompt() {
        let mut settings = crate::settings::get_default_settings();
        settings.ai_cleanup_model = AUTO_MODEL.to_string();
        assert_eq!(
            system_prompt_for(&settings),
            local_cleanup::OPENWHISPR_TUNED_PROMPT.trim()
        );
        if !crate::edition::is_student_edition() {
            settings.ai_cleanup_model = "qwen3.5-2b".to_string();
            assert_eq!(
                system_prompt_for(&settings),
                local_cleanup::CLEANUP_PROMPT.trim()
            );
        }
        // A prompt the user wrote is used as it is.
        settings
            .post_process_prompts
            .push(crate::settings::LLMPrompt {
                id: "mine".into(),
                name: "Mine".into(),
                prompt: "Fix commas only.".into(),
            });
        settings.post_process_selected_prompt_id = Some("mine".into());
        assert_eq!(system_prompt_for(&settings), "Fix commas only.");
    }

    #[test]
    fn device_prefers_a_dedicated_card_and_skips_integrated_graphics() {
        let both = "Available devices:\n  Vulkan0: AMD Radeon(TM) 890M Graphics (16188 MiB, 15379 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 5070 Laptop GPU (8151 MiB, 7400 MiB free)\n";
        assert_eq!(pick_device(both), Device::Gpu("Vulkan1".into()));
        let integrated = "Available devices:\n  Vulkan0: AMD Radeon(TM) 890M Graphics (16188 MiB, 15379 MiB free)\n";
        assert_eq!(pick_device(integrated), Device::Cpu);
        assert_eq!(pick_device(""), Device::Cpu);
    }

    #[test]
    fn server_listens_on_loopback_only_with_thinking_off() {
        let args = server_args(Path::new("m.gguf"), 1234, &Device::Cpu);
        let joined = args.join(" ");
        assert!(joined.contains("--host 127.0.0.1"));
        assert!(joined.contains("--reasoning off"));
        assert!(joined.contains("--device none"));
        assert!(joined.contains("--spec-type ngram-cache"));
        let gpu = server_args(Path::new("m.gguf"), 1234, &Device::Gpu("Vulkan1".into()));
        assert!(gpu.join(" ").contains("--spec-type ngram-cache"));
        assert!(!joined.contains("0.0.0.0"));
    }

    #[test]
    fn answer_time_grows_with_length_and_is_capped() {
        assert_eq!(answer_timeout("a b c"), Duration::from_millis(3_180));
        assert_eq!(answer_timeout(&"w ".repeat(1000)), Duration::from_secs(15));
    }

    #[test]
    fn model_table_is_consistent() {
        for m in MODELS {
            assert_eq!(m.sha256.len(), 64);
            assert!(m.url.ends_with(m.file_name));
            assert!(m.url.starts_with("https://huggingface.co/"));
            // The pinned revision: a commit hash, never a moving branch.
            assert!(m.url.contains("/resolve/") && !m.url.contains("/resolve/main/"));
        }
    }

    /// Runs the real process and prompt against a real model. Not part of the
    /// normal test run: set SOTTO_LLAMA_SERVER and SOTTO_TEST_CLEANUP_MODEL and
    /// run `cargo test --lib llm_server -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_server_cleans_and_keeps_words() {
        let runtime =
            PathBuf::from(std::env::var("SOTTO_LLAMA_SERVER").expect("SOTTO_LLAMA_SERVER"));
        let model = PathBuf::from(
            std::env::var("SOTTO_TEST_CLEANUP_MODEL").expect("SOTTO_TEST_CLEANUP_MODEL"),
        );
        let device = match std::env::var("SOTTO_LLM_DEVICE") {
            Ok(d) if !d.eq_ignore_ascii_case("cpu") => Device::Gpu(d),
            _ => Device::Cpu,
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let t0 = Instant::now();
            let server = ServerProcess::spawn(&runtime, &model, &device).unwrap();
            server.wait_ready(STARTUP_TIMEOUT).await.unwrap();
            let loaded = t0.elapsed();
            server.warm_up(local_cleanup::OPENWHISPR_TUNED_PROMPT).await;
            println!("cold start {loaded:.2?}, with warm-up {:.2?}", t0.elapsed());
            for (raw, must) in [
                (
                    "Send the report on Tuesday, actually Wednesday.",
                    "Wednesday",
                ),
                (
                    "Tell him not to include the invoice.",
                    "not to include the invoice",
                ),
                (
                    "Cross the eggs off the shopping list, we already have some.",
                    "eggs",
                ),
            ] {
                let t = Instant::now();
                let out = server
                    .complete(
                        local_cleanup::OPENWHISPR_TUNED_PROMPT,
                        &local_cleanup::wrap_transcript(raw),
                        local_cleanup::max_tokens_for(raw),
                        answer_timeout(raw),
                    )
                    .await
                    .unwrap();
                let verdict = local_cleanup::check_answer(raw, &out);
                println!("{:.2?} {raw:?} -> {out:?} {verdict:?}", t.elapsed());
                assert!(out.contains(must) || verdict.is_err());
                assert!(!out.contains("<think>"));
            }
            // The server wants its key: a request without it is refused.
            let url = format!("http://127.0.0.1:{}/v1/chat/completions", server.port);
            let status = reqwest::Client::new()
                .post(url)
                .json(&serde_json::json!({"messages": [{"role": "user", "content": "hi"}], "max_tokens": 1}))
                .send()
                .await
                .unwrap()
                .status();
            assert_eq!(status.as_u16(), 401, "a request without the key must be refused");
            server.kill();
            assert!(server.exit_detail().is_some(), "process is gone after kill");
        });
    }
}
