//! Commands for the guided voice recording screen (`voice::capture`).
//!
//! Errors are short codes (`voice::capture::Fail::code`); the window owns the
//! wording.

use tauri::AppHandle;

use crate::voice::capture::{self, Fail, Take, VoiceSetupStatus};

/// The recorder calls block (opening a device, stopping a stream), so none of
/// them may run on the async runtime's own threads.
async fn blocking<T, F>(work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, Fail> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| {
            log::error!("voice setup: task failed: {e}");
            "internal".to_string()
        })?
        .map_err(|fail| fail.code().to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn voice_setup_status(app: AppHandle) -> Result<VoiceSetupStatus, String> {
    blocking(move || capture::status(&app)).await
}

/// Progress through the second script (new sentences, test clips only).
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_check_status(app: AppHandle) -> Result<VoiceSetupStatus, String> {
    blocking(move || capture::check_status(&app)).await
}

/// Open the microphone and hold it between takes.
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_begin(app: AppHandle) -> Result<(), String> {
    blocking(move || capture::begin(&app)).await
}

/// Discard any take in progress and release the microphone.
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_end(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        capture::end(&app);
        Ok(())
    })
    .await
}

/// Returns once audio is arriving from the microphone.
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_start_take(
    app: AppHandle,
    round: String,
    index: u32,
) -> Result<(), String> {
    blocking(move || capture::start_take(&app, &round, index)).await
}

/// Stop, check and save the take in progress.
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_finish_take(app: AppHandle) -> Result<Take, String> {
    blocking(move || capture::finish_take(&app)).await
}

#[tauri::command]
#[specta::specta]
pub async fn voice_setup_cancel_take(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        capture::cancel_take(&app);
        Ok(())
    })
    .await
}

/// Keep a take although one of its checks failed.
#[tauri::command]
#[specta::specta]
pub async fn voice_setup_accept_take(
    app: AppHandle,
    round: String,
    index: u32,
) -> Result<VoiceSetupStatus, String> {
    blocking(move || capture::accept_take(&app, &round, index)).await
}
