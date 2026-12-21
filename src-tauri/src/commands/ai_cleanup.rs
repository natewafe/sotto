//! Commands behind the "AI cleanup" switch in settings.

use crate::managers::llm_server::{
    find_model, AiCleanupStatus, LlmServerManager, AUTO_MODEL, LOCAL_PROVIDER_ID,
};
use crate::settings::{self, get_settings};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

fn manager(app: &AppHandle) -> Arc<LlmServerManager> {
    Arc::clone(&app.state::<Arc<LlmServerManager>>())
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_cleanup_status(app: AppHandle) -> Result<AiCleanupStatus, String> {
    let llm = manager(&app);
    // The first call asks llama-server which graphics cards it sees.
    tauri::async_runtime::spawn_blocking(move || llm.status())
        .await
        .map_err(|e| e.to_string())
}

/// What the switch does to the selected provider: the provider to select and
/// the one to remember. Turning on selects "This computer" and remembers what
/// was selected; turning off puts that back, if it still exists and the user
/// has not picked something else in the meantime.
fn provider_after_switch(
    enabled: bool,
    current: &str,
    remembered: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> (String, Option<String>) {
    if enabled {
        if current == LOCAL_PROVIDER_ID {
            // Already local: keep what was remembered earlier.
            return (current.to_string(), remembered.map(str::to_string));
        }
        return (LOCAL_PROVIDER_ID.to_string(), Some(current.to_string()));
    }
    match remembered {
        Some(before)
            if current == LOCAL_PROVIDER_ID && before != LOCAL_PROVIDER_ID && exists(before) =>
        {
            (before.to_string(), None)
        }
        // Nothing to put back, or the user chose a provider themselves.
        _ => (current.to_string(), None),
    }
}

/// The switch. On means cleanup on this computer: it also selects the local
/// provider (an online service can still be picked on the Post Process page
/// of the default build), and turning it off selects the provider that was
/// chosen before. Off stops llama-server at once.
#[tauri::command]
#[specta::specta]
pub fn set_ai_cleanup_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut settings = get_settings(&app);
    let (provider, remembered) = provider_after_switch(
        enabled,
        &settings.post_process_provider_id,
        settings.ai_cleanup_previous_provider.as_deref(),
        |id| settings.post_process_providers.iter().any(|p| p.id == id),
    );
    if provider != settings.post_process_provider_id
        || remembered != settings.ai_cleanup_previous_provider
    {
        settings.post_process_provider_id = provider;
        settings.ai_cleanup_previous_provider = remembered;
        settings::write_settings(&app, settings);
    }
    crate::shortcut::change_post_process_enabled_setting(app.clone(), enabled)?;
    manager(&app).reconcile();
    Ok(())
}

/// `auto` or a model id.
#[tauri::command]
#[specta::specta]
pub fn set_ai_cleanup_model(app: AppHandle, choice: String) -> Result<(), String> {
    if choice != AUTO_MODEL && find_model(&choice).is_none() {
        return Err(format!("unknown model {choice}"));
    }
    let mut settings = get_settings(&app);
    settings.ai_cleanup_model = choice;
    settings::write_settings(&app, settings);
    // The next dictation starts the server with the new model.
    manager(&app).stop();
    Ok(())
}

/// Downloads a model (resumes a partial one). `true` when the file is ready,
/// `false` when cancelled.
#[tauri::command]
#[specta::specta]
pub async fn download_ai_cleanup_model(app: AppHandle, model_id: String) -> Result<bool, String> {
    manager(&app).download(&model_id).await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_ai_cleanup_download(app: AppHandle) -> Result<(), String> {
    manager(&app).cancel_download();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: &str) -> bool {
        id == "openai" || id == LOCAL_PROVIDER_ID
    }

    #[test]
    fn turning_on_remembers_the_provider_and_off_puts_it_back() {
        let (on, remembered) = provider_after_switch(true, "openai", None, known);
        assert_eq!(on, LOCAL_PROVIDER_ID);
        assert_eq!(remembered.as_deref(), Some("openai"));
        let (off, remembered) = provider_after_switch(false, &on, remembered.as_deref(), known);
        assert_eq!(off, "openai");
        assert_eq!(remembered, None);
    }

    #[test]
    fn turning_on_twice_keeps_the_first_provider() {
        let (provider, remembered) =
            provider_after_switch(true, LOCAL_PROVIDER_ID, Some("openai"), known);
        assert_eq!(provider, LOCAL_PROVIDER_ID);
        assert_eq!(remembered.as_deref(), Some("openai"));
    }

    #[test]
    fn turning_off_leaves_a_provider_the_user_picked_since() {
        let (provider, remembered) = provider_after_switch(false, "openai", Some("other"), known);
        assert_eq!(provider, "openai");
        assert_eq!(remembered, None);
    }

    #[test]
    fn turning_off_without_a_memory_changes_nothing() {
        let (provider, _) = provider_after_switch(false, LOCAL_PROVIDER_ID, None, known);
        assert_eq!(provider, LOCAL_PROVIDER_ID);
        // A provider that no longer exists is not restored.
        let (provider, _) = provider_after_switch(false, LOCAL_PROVIDER_ID, Some("gone"), known);
        assert_eq!(provider, LOCAL_PROVIDER_ID);
    }
}
