use std::sync::{Arc, RwLock};

use kube::config::Kubeconfig;
use serde::Serialize;
use tokio::sync::watch;

use crate::{
    app_state::{ClusterStateRegistry, ManagedState, ManagerExt as _},
    frontend_commands::KubeContextSource,
    internal::mini_id::random_id,
    persistence::{
        kubeconfig_provider_instance_service::{
            self, KubeconfigProviderInstanceService, SavedProviderInstance,
        },
        repository::Repository,
    },
    scripting::{
        kubeconfig_provider_facade::{
            KubeconfigProviderError, KubeconfigProviderFacade, ProviderDescriptor, ProviderOutput,
        },
        scripts_provider::ScriptsProvider,
        types::form_widgets::FormValues,
    },
};

/// The `provider` of every [`KubeContextSource`] backed by a kubeconfig provider instance.
/// The `source` is the instance id.
pub const CONTEXT_SOURCE_PROVIDER: &str = "script";

enum InstanceState {
    Ready(Box<ProviderOutput>),
    Failed(String),
}

struct ProviderInstance {
    saved: SavedProviderInstance,
    state: InstanceState,
}

impl ProviderInstance {
    fn context_source(&self) -> Option<KubeContextSource> {
        match &self.state {
            InstanceState::Ready(output) => Some(KubeContextSource {
                provider: CONTEXT_SOURCE_PROVIDER.to_owned(),
                source: self.saved.id.clone(),
                context: output.context.clone(),
            }),
            InstanceState::Failed(_) => None,
        }
    }

    fn to_frontend(&self, section: String) -> FrontendProviderInstance {
        let (title, error) = match &self.state {
            InstanceState::Ready(output) => (
                Some(output.title.clone().unwrap_or(output.context.clone())),
                None,
            ),
            InstanceState::Failed(error) => (None, Some(error.clone())),
        };

        FrontendProviderInstance {
            id: self.saved.id.clone(),
            provider: self.saved.provider.clone(),
            section,
            title,
            context_source: self.context_source(),
            error,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FrontendProviderInstance {
    pub id: String,
    pub provider: String,
    /// Name of the cluster list to show this instance in
    pub section: String,
    /// Display name of the cluster; `None` if the provider failed
    pub title: Option<String>,
    /// How to connect to the cluster; `None` if the provider failed
    pub context_source: Option<KubeContextSource>,
    /// Why the provider failed, if it did
    pub error: Option<String>,
}

/// Saved kubeconfig provider instances and the kubeconfigs they produced during this run.
///
/// Kubeconfigs only live in memory. They are rebuilt from the saved form values on every
/// start (see [`KubeconfigProviders::initialize`]) and on [`KubeconfigProviders::refresh`],
/// so changes to a provider script always take effect.
pub struct KubeconfigProviders {
    app: tauri::AppHandle,
    facade: Arc<KubeconfigProviderFacade>,
    service: KubeconfigProviderInstanceService,
    instances: RwLock<Vec<ProviderInstance>>,
    ready: watch::Sender<bool>,
}

impl ManagedState for KubeconfigProviders {
    type WrappedState = Arc<KubeconfigProviders>;

    fn build(app: tauri::AppHandle) -> Self::WrappedState {
        let repository = Arc::clone(&app.state::<Repository>());

        Arc::new(Self {
            app,
            facade: KubeconfigProviderFacade::new(),
            service: KubeconfigProviderInstanceService::new(repository),
            instances: RwLock::new(Vec::new()),
            ready: watch::Sender::new(false),
        })
    }
}

impl KubeconfigProviders {
    /// Evaluates the provider scripts and re-runs every saved instance. Until this has
    /// finished, [`Self::wait_ready`] blocks.
    pub async fn initialize(self: Arc<Self>, scripts_provider: Arc<ScriptsProvider>) {
        let this = Arc::clone(&self);

        let result = tokio::task::spawn_blocking(move || {
            this.facade.evaluate(&scripts_provider);

            let saved = this.service.list().unwrap_or_else(|e| {
                tracing::error!("Failed to read saved kubeconfig provider instances: {e}");
                Vec::new()
            });

            let instances = saved
                .into_iter()
                .map(|saved| {
                    let state = this.run(&saved);
                    ProviderInstance { saved, state }
                })
                .collect();

            *this.instances.write().unwrap() = instances;
        })
        .await;

        if let Err(e) = result {
            tracing::error!("Initializing kubeconfig providers failed: {e}");
        }

        // Mark ready even after a failure so that callers don't wait forever
        self.ready.send_replace(true);
    }

    pub async fn wait_ready(&self) {
        let _ = self.ready.subscribe().wait_for(|ready| *ready).await;
    }

    fn run(&self, saved: &SavedProviderInstance) -> InstanceState {
        match self.facade.run(&saved.provider, &saved.values) {
            Ok(output) => InstanceState::Ready(Box::new(output)),
            Err(e) => {
                tracing::warn!(
                    "Kubeconfig provider '{}' failed for instance {}: {e}",
                    saved.provider,
                    saved.id
                );
                InstanceState::Failed(e.to_string())
            }
        }
    }

    fn to_frontend(&self, instance: &ProviderInstance) -> FrontendProviderInstance {
        instance.to_frontend(self.facade.section_for(&instance.saved.provider))
    }

    pub fn list_providers(&self) -> Vec<ProviderDescriptor> {
        self.facade.list_providers()
    }

    pub fn list_instances(&self) -> Vec<FrontendProviderInstance> {
        self.instances
            .read()
            .unwrap()
            .iter()
            .map(|instance| self.to_frontend(instance))
            .collect()
    }

    /// Runs the provider and saves the instance only if that succeeded.
    ///
    /// Blocks while the provider script runs; call from a blocking context.
    pub fn add(
        &self,
        provider: &str,
        values: FormValues,
    ) -> Result<FrontendProviderInstance, KubeconfigProvidersError> {
        let output = self.facade.run(provider, &values)?;

        let saved = SavedProviderInstance {
            id: random_id(8),
            provider: provider.to_owned(),
            values,
        };

        self.service.add(saved.clone())?;

        let instance = ProviderInstance {
            saved,
            state: InstanceState::Ready(Box::new(output)),
        };
        let frontend = self.to_frontend(&instance);

        self.instances.write().unwrap().push(instance);

        Ok(frontend)
    }

    pub fn remove(&self, id: &str) -> Result<(), KubeconfigProvidersError> {
        self.service.remove(id)?;

        let removed = {
            let mut instances = self.instances.write().unwrap();
            let index = instances.iter().position(|i| i.saved.id == id);
            index.map(|index| instances.remove(index))
        };

        if let Some(source) = removed.as_ref().and_then(ProviderInstance::context_source) {
            self.app.state::<ClusterStateRegistry>().forget(&source);
        }

        Ok(())
    }

    /// Re-runs the provider of an instance, e.g. to obtain fresh credentials.
    ///
    /// The cluster's managed state is dropped so that the next connection uses the new
    /// kubeconfig; tabs that are already open need to be reopened.
    ///
    /// Blocks while the provider script runs; call from a blocking context.
    pub fn refresh(&self, id: &str) -> Result<FrontendProviderInstance, KubeconfigProvidersError> {
        let saved = self
            .instances
            .read()
            .unwrap()
            .iter()
            .find(|i| i.saved.id == id)
            .map(|i| i.saved.clone())
            .ok_or_else(|| KubeconfigProvidersError::NoSuchInstance(id.to_owned()))?;

        let state = self.run(&saved);

        let (previous_source, frontend) = {
            let mut instances = self.instances.write().unwrap();
            let instance = instances
                .iter_mut()
                .find(|i| i.saved.id == id)
                .ok_or_else(|| KubeconfigProvidersError::NoSuchInstance(id.to_owned()))?;

            let previous_source = instance.context_source();
            instance.state = state;

            let frontend = instance.to_frontend(self.facade.section_for(&instance.saved.provider));

            (previous_source, frontend)
        };

        if let Some(source) = previous_source {
            self.app.state::<ClusterStateRegistry>().forget(&source);
        }

        Ok(frontend)
    }

    /// Returns the in-memory kubeconfig backing the given context source.
    pub fn kubeconfig_for(
        &self,
        context_source: &KubeContextSource,
    ) -> Result<Kubeconfig, KubeconfigProvidersError> {
        let instances = self.instances.read().unwrap();
        let instance = instances
            .iter()
            .find(|i| i.saved.id == context_source.source)
            .ok_or_else(|| {
                KubeconfigProvidersError::NoSuchInstance(context_source.source.clone())
            })?;

        match &instance.state {
            InstanceState::Ready(output) => Ok(output.kubeconfig.clone()),
            InstanceState::Failed(error) => {
                Err(KubeconfigProvidersError::Unavailable(error.clone()))
            }
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum KubeconfigProvidersError {
    #[error("No saved kubeconfig provider instance with id {0}")]
    NoSuchInstance(String),

    #[error("The kubeconfig provider failed: {0}")]
    Unavailable(String),

    #[error(transparent)]
    Provider(#[from] KubeconfigProviderError),

    #[error("Failed to save kubeconfig provider instances: {0}")]
    Persistence(#[from] kubeconfig_provider_instance_service::Error),
}
