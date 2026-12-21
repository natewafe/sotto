//! Commands behind the Style setting (As spoken / Clean up / Prompt).

use crate::managers::llm_server::{prompt_model, AiCleanupModelInfo, LlmServerManager};
use crate::settings::{get_settings, write_settings};
use serde::Serialize;
use specta::Type;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

fn manager(app: &AppHandle) -> Arc<LlmServerManager> {
    Arc::clone(&app.state::<Arc<LlmServerManager>>())
}

/// What the Style setting shows about Prompt mode.
#[derive(Debug, Clone, Serialize, Type)]
pub struct PromptModeStatus {
    pub enabled: bool,
    pub spoken_trigger: bool,
    pub runtime_available: bool,
    /// The model Prompt mode needs, and whether it is on this computer.
    pub model: AiCleanupModelInfo,
    pub downloading: bool,
    /// The model's licence, shown before it is downloaded.
    pub license: String,
    pub model_name: String,
}

#[tauri::command]
#[specta::specta]
pub async fn get_prompt_mode_status(app: AppHandle) -> Result<PromptModeStatus, String> {
    let llm = manager(&app);
    let settings = get_settings(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let model = prompt_model();
        PromptModeStatus {
            enabled: settings.prompt_mode_enabled,
            spoken_trigger: settings.prompt_mode_spoken_trigger,
            runtime_available: llm.status().runtime_available,
            model: llm.model_info(model),
            downloading: llm.downloading_model().as_deref() == Some(model.id),
            license: "Apache-2.0".to_string(),
            model_name: "Qwen3.5 2B (Alibaba Qwen, quantized by Unsloth)".to_string(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The tray's Style menu: `spoken`, `clean` or `prompt`. Returns false when the
/// style needs a model that is not on this computer yet (nothing changes; the
/// caller opens the window so the download can be asked for first).
pub fn apply_style_from_tray(app: &AppHandle, style: &str) -> bool {
    let llm = manager(app);
    let mut settings = get_settings(app);
    match style {
        "spoken" | "clean" => {
            let want_clean = style == "clean";
            if want_clean {
                let status = llm.status();
                let ready = status
                    .models
                    .iter()
                    .any(|m| m.id == status.active_model && m.downloaded);
                if !ready {
                    return false;
                }
            }
            if settings.prompt_mode_enabled {
                settings.prompt_mode_enabled = false;
                write_settings(app, settings);
            }
            let _ = crate::commands::ai_cleanup::set_ai_cleanup_enabled(app.clone(), want_clean);
        }
        "prompt" => {
            if !llm.model_info(prompt_model()).downloaded {
                return false;
            }
            let _ = crate::commands::ai_cleanup::set_ai_cleanup_enabled(app.clone(), false);
            let mut settings = get_settings(app);
            settings.prompt_mode_enabled = true;
            write_settings(app, settings);
            llm.reconcile();
            llm.prewarm();
        }
        _ => return false,
    }
    // The settings window refreshes its Style card.
    let _ = tauri::Emitter::emit(app, crate::managers::llm_server::STATUS_EVENT, ());
    true
}

/// Turns Prompt mode on or off. Turning it on needs the model on this
/// computer: the page asks first and downloads it, then calls this.
#[tauri::command]
#[specta::specta]
pub fn set_prompt_mode(app: AppHandle, enabled: bool) -> Result<(), String> {
    let llm = manager(&app);
    if enabled && !llm.model_info(prompt_model()).downloaded {
        return Err("Prompt mode's model is not downloaded yet.".into());
    }
    let mut settings = get_settings(&app);
    settings.prompt_mode_enabled = enabled;
    write_settings(&app, settings);
    llm.reconcile();
    if enabled {
        llm.prewarm();
    }
    crate::tray::update_tray_menu(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_prompt_mode_trigger(app: AppHandle, enabled: bool) {
    let mut settings = get_settings(&app);
    settings.prompt_mode_spoken_trigger = enabled;
    write_settings(&app, settings);
}

/// Downloads Prompt mode's model (the page has asked, and shown size and
/// licence). `Ok(false)` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn download_prompt_model(app: AppHandle) -> Result<bool, String> {
    manager(&app).download(prompt_model().id).await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_prompt_model_download(app: AppHandle) {
    manager(&app).cancel_download();
}
