use std::sync::Arc;

use crate::{
    app_state::ManagerExt as _,
    frontend_types::BackendError,
    kubeconfig_providers::{
        builtins::FrontendBuiltinSource, FrontendProviderInstance, KubeconfigProviders,
    },
    scripting::{kubeconfig_provider_facade::ProviderDescriptor, types::form_widgets::FormValues},
};

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn list_kubeconfig_providers(
    app: tauri::AppHandle,
) -> Result<Vec<ProviderDescriptor>, BackendError> {
    crate::internal::tracing::set_span_request_id();

    let providers = Arc::clone(&app.state::<KubeconfigProviders>());
    providers.wait_ready().await;

    Ok(providers.list_providers())
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn list_kubeconfig_provider_instances(
    app: tauri::AppHandle,
) -> Result<Vec<FrontendProviderInstance>, BackendError> {
    crate::internal::tracing::set_span_request_id();

    let providers = Arc::clone(&app.state::<KubeconfigProviders>());
    providers.wait_ready().await;

    // Native providers read files
    tokio::task::spawn_blocking(move || providers.list_instances())
        .await
        .map_err(|e| BackendError::Generic(format!("provider task failed: {e}")))
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn list_builtin_kubeconfig_sources(
    app: tauri::AppHandle,
) -> Result<Vec<FrontendBuiltinSource>, BackendError> {
    crate::internal::tracing::set_span_request_id();

    Ok(app.state::<KubeconfigProviders>().list_builtin_sources())
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn set_builtin_kubeconfig_source_enabled(
    app: tauri::AppHandle,
    id: String,
    enabled: bool,
) -> Result<(), BackendError> {
    crate::internal::tracing::set_span_request_id();

    Ok(app
        .state::<KubeconfigProviders>()
        .set_builtin_source_enabled(&id, enabled)?)
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn add_kubeconfig_provider_instance(
    app: tauri::AppHandle,
    provider: String,
    values: FormValues,
) -> Result<FrontendProviderInstance, BackendError> {
    crate::internal::tracing::set_span_request_id();

    let providers = Arc::clone(&app.state::<KubeconfigProviders>());
    providers.wait_ready().await;

    // Provider scripts run synchronously; keep them off the core runtime workers
    Ok(
        tokio::task::spawn_blocking(move || providers.add(&provider, values))
            .await
            .map_err(|e| BackendError::Generic(format!("provider task failed: {e}")))??,
    )
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn remove_kubeconfig_provider_instance(
    app: tauri::AppHandle,
    id: String,
) -> Result<(), BackendError> {
    crate::internal::tracing::set_span_request_id();

    let providers = Arc::clone(&app.state::<KubeconfigProviders>());
    providers.wait_ready().await;

    Ok(providers.remove(&id)?)
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn refresh_kubeconfig_provider_instance(
    app: tauri::AppHandle,
    id: String,
) -> Result<FrontendProviderInstance, BackendError> {
    crate::internal::tracing::set_span_request_id();

    let providers = Arc::clone(&app.state::<KubeconfigProviders>());
    providers.wait_ready().await;

    Ok(tokio::task::spawn_blocking(move || providers.refresh(&id))
        .await
        .map_err(|e| BackendError::Generic(format!("provider task failed: {e}")))??)
}
