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
//!   exits, even after a crash.
//!
//! Process handling follows OpenWhispr src/helpers/llamaServer.js (MIT, see
//! THIRD_PARTY_NOTICES.md): loopback host, explicit context size, capped
//! prompt cache, `enable_thinking: false`, idle stop. The code is new.

use crate::local_cleanup::{self, Rejection};
use crate::managers::model::ModelManager;
use crate::settings::{get_settings, AppSettings};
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
fn answer_timeout(text: &str) -> Duration {
    let words = text.split_whitespace().count() as u64;
    Duration::from_millis((3_000 + words * 60).min(15_000))
}
/// A prewarm keeps the server for at least this long even in "unload
/// immediately" mode, so a dictation in progress finds it running.
const MIN_PREWARM_HOLD: Duration = Duration::from_secs(60);
const HEALTH_POLL: Duration = Duration::from_millis(50);
const STDERR_TAIL_LINES: usize = 20;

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
        "4096".into(),
        "--parallel".into(),
        "1".into(),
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
            // Cleanup repeats most of the input, so the server can guess the
            // next words from the text it has already seen. Measured
            // 2026-12-19 on the processor with the OpenWhispr model: a
            // 48-word answer 0.95-1.2 s -> 0.62-0.72 s, same 26/27 score and
            // identical answers on every case. Processor only: not measured
            // on a graphics card.
            "--spec-type".into(),
            "ngram-cache".into(),
            "--spec-draft-n-max".into(),
            "32".into(),
        ]),
    }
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
        let mut command = Command::new(runtime);
        command
            .args(server_args(model, port, device))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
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
    /// for development.
    pub fn runtime_path(&self) -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("SOTTO_LLAMA_SERVER") {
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
    fn model_to_run(&self, settings: &AppSettings) -> Result<PathBuf, CleanupError> {
        let wanted = active_model(settings);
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
        settings.post_process_enabled && settings.post_process_provider_id == LOCAL_PROVIDER_ID
    }

    fn emit_status(&self) {
        let _ = self.app.emit(STATUS_EVENT, ());
    }

    /// Starts the server if it is not running with the right model.
    fn ensure_started(
        self: &Arc<Self>,
    ) -> Result<(Arc<ServerProcess>, watch::Receiver<Readiness>), CleanupError> {
        let settings = get_settings(&self.app);
        let model_path = self.model_to_run(&settings)?;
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
        let prompt = system_prompt_for(&settings);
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

    /// Cleans one dictation. `Ok` text is safe to type; any `Err` means the
    /// caller types the transcript as spoken.
    pub async fn clean(
        self: &Arc<Self>,
        text: &str,
        system_prompt: &str,
    ) -> Result<String, CleanupError> {
        self.touch(None);
        // However this dictation ends (done, error, not ready in time, or the
        // user cancels and the task is dropped) the idle stop is scheduled
        // again, so the server never stays loaded for good.
        let manager = Arc::clone(self);
        let _idle_stop = OnDrop(move || {
            let window = manager.idle_window(&get_settings(&manager.app));
            manager.touch(window);
        });
        let this = Arc::clone(self);
        let (process, mut ready) =
            tauri::async_runtime::spawn_blocking(move || this.ensure_started())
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
        let waited = Instant::now();
        tokio::time::timeout(READY_WAIT, wait)
            .await
            .map_err(|_| CleanupError::NotReady)??;

        let started = Instant::now();
        let answer = process
            .complete(
                system_prompt,
                &local_cleanup::wrap_transcript(text),
                local_cleanup::max_tokens_for(text),
                answer_timeout(text),
            )
            .await;
        let answer = answer?;
        info!(
            "AI cleanup answered in {:.2?} (waited {:.2?} for the server)",
            started.elapsed(),
            started.duration_since(waited)
        );
        local_cleanup::check_answer(text, &answer).map_err(CleanupError::Rejected)?;
        Ok(answer)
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
        let model = find_model(model_id).ok_or_else(|| format!("unknown model {model_id}"))?;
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
        assert!(!gpu.join(" ").contains("--spec-type"));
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
