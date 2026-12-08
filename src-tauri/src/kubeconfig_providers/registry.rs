use std::sync::{Arc, RwLock};

use kube::config::Kubeconfig;
use serde::Serialize;
use tokio::sync::watch;

use crate::{
    app_state::{ClusterStateRegistry, ManagedState, ManagerExt as _},
    frontend_commands::KubeContextSource,
    internal::mini_id::random_id,
    kubeconfig_providers::{
        builtins::{builtin_sources, BuiltinSource, FrontendBuiltinSource},
        native::{self, NativeProvider, Paths},
        FrontendCluster, ResolvedCluster,
    },
    persistence::{
        builtin_kubeconfig_sources_service::{self, BuiltinKubeconfigSourcesService},
        kubeconfig_provider_instance_service::{
            self, KubeconfigProviderInstanceService, SavedProviderInstance,
        },
        repository::Repository,
    },
    scripting::{
        kubeconfig_provider_facade::{
            KubeconfigProviderError, KubeconfigProviderFacade, ProviderDescriptor,
        },
        scripts_provider::ScriptsProvider,
        types::form_widgets::FormValues,
    },
};

/// The `provider` of every [`KubeContextSource`] backed by a script provider instance.
/// The `source` is the instance id.
pub const CONTEXT_SOURCE_PROVIDER: &str = "script";

enum InstanceState {
    Ready(Vec<ResolvedCluster>),
    Failed(String),
}

struct ProviderInstance {
    saved: SavedProviderInstance,
    builtin: bool,
    state: InstanceState,
}

impl ProviderInstance {
    /// Context sources whose kubeconfig only exists in memory. Their managed cluster state
    /// must be dropped when the kubeconfig changes or goes away.
    fn in_memory_sources(&self) -> Vec<KubeContextSource> {
        match &self.state {
            InstanceState::Ready(clusters) => clusters
                .iter()
                .filter_map(|cluster| match cluster {
                    ResolvedCluster::Ready {
                        context_source,
                        kubeconfig: Some(_),
                        ..
                    } => Some(context_source.clone()),
                    _ => None,
                })
                .collect(),
            InstanceState::Failed(_) => Vec::new(),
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
    /// Whether this instance is the only one in its section (native providers). Actions on
    /// the instance then belong to the section rather than to a single cluster.
    pub owns_section: bool,
    /// Built-ins can be switched off but not removed
    pub builtin: bool,
    pub clusters: Vec<FrontendCluster>,
    /// Why the provider failed, if it did
    pub error: Option<String>,
}

/// Saved kubeconfig provider instances, the built-in ones and the clusters they produced.
///
/// Script providers are re-run on every start (see [`KubeconfigProviders::initialize`]) and
/// on [`KubeconfigProviders::refresh`]; their kubeconfigs only live in memory. Native
/// providers read files, which is cheap, so they are re-run whenever instances are listed.
pub struct KubeconfigProviders {
    app: tauri::AppHandle,
    facade: Arc<KubeconfigProviderFacade>,
    natives: Vec<Arc<dyn NativeProvider>>,
    builtins: Vec<BuiltinSource>,
    service: KubeconfigProviderInstanceService,
    builtin_settings: BuiltinKubeconfigSourcesService,
    instances: RwLock<Vec<ProviderInstance>>,
    ready: watch::Sender<bool>,
}

impl ManagedState for KubeconfigProviders {
    type WrappedState = Arc<KubeconfigProviders>;

    fn build(app: tauri::AppHandle) -> Self::WrappedState {
        let repository = Arc::clone(&app.state::<Repository>());
        // Fully qualified: `ManagerExt` also has a `state` method
        let home = tauri::Manager::path(&app).home_dir().ok();
        let config_dir = tauri::Manager::path(&app).config_dir().ok();
        let paths = Paths::new(home.clone());

        Arc::new(Self {
            facade: KubeconfigProviderFacade::new(),
            natives: native::all(paths.clone()),
            builtins: builtin_sources(&paths, home.as_deref(), config_dir.as_deref()),
            service: KubeconfigProviderInstanceService::new(Arc::clone(&repository)),
            builtin_settings: BuiltinKubeconfigSourcesService::new(repository),
            instances: RwLock::new(Vec::new()),
            ready: watch::Sender::new(false),
            app,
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

            for provider in this.facade.list_providers() {
                if this.native(&provider.name).is_some() {
                    tracing::warn!(
                        "Ignoring kubeconfig provider script '{}': a built-in provider has that name",
                        provider.name
                    );
                }
            }

            let saved = this.service.list().unwrap_or_else(|e| {
                tracing::error!("Failed to read saved kubeconfig provider instances: {e}");
                Vec::new()
            });

            let instances = saved
                .into_iter()
                .map(|saved| {
                    let state = this.run(&saved);
                    ProviderInstance {
                        saved,
                        builtin: false,
                        state,
                    }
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

    fn native(&self, provider: &str) -> Option<&Arc<dyn NativeProvider>> {
        self.natives.iter().find(|p| p.name() == provider)
    }

    fn try_run(
        &self,
        saved: &SavedProviderInstance,
    ) -> Result<Vec<ResolvedCluster>, KubeconfigProvidersError> {
        if let Some(native) = self.native(&saved.provider) {
            saved
                .values
                .validate(&native.form())
                .map_err(KubeconfigProviderError::from)?;

            return native
                .run(&saved.values)
                .map_err(KubeconfigProvidersError::Native);
        }

        let output = self.facade.run(&saved.provider, &saved.values)?;

        Ok(vec![ResolvedCluster::Ready {
            title: Some(output.title.unwrap_or(output.context.clone())),
            context_source: KubeContextSource {
                provider: CONTEXT_SOURCE_PROVIDER.to_owned(),
                source: saved.id.clone(),
                context: output.context,
            },
            kubeconfig: Some(Box::new(output.kubeconfig)),
        }])
    }

    fn run(&self, saved: &SavedProviderInstance) -> InstanceState {
        match self.try_run(saved) {
            Ok(clusters) => InstanceState::Ready(clusters),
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
        let (section, owns_section) = match self.native(&instance.saved.provider) {
            Some(native) => (native.section(&instance.saved.values), true),
            None => (self.facade.section_for(&instance.saved.provider), false),
        };

        let (clusters, error) = match &instance.state {
            InstanceState::Ready(clusters) => (clusters.iter().map(Into::into).collect(), None),
            InstanceState::Failed(error) => (Vec::new(), Some(error.clone())),
        };

        FrontendProviderInstance {
            id: instance.saved.id.clone(),
            provider: instance.saved.provider.clone(),
            section,
            owns_section,
            builtin: instance.builtin,
            clusters,
            error,
        }
    }

    /// Native providers first, then script providers.
    pub fn list_providers(&self) -> Vec<ProviderDescriptor> {
        self.natives
            .iter()
            .filter(|native| native.addable())
            .map(|native| ProviderDescriptor {
                name: native.name().to_owned(),
                form: native.form(),
            })
            .chain(
                self.facade
                    .list_providers()
                    .into_iter()
                    .filter(|p| self.native(&p.name).is_none()),
            )
            .collect()
    }

    fn disabled_builtins(&self) -> std::collections::BTreeSet<String> {
        self.builtin_settings.disabled().unwrap_or_else(|e| {
            tracing::error!("Failed to read the built-in kubeconfig source settings: {e}");
            Default::default()
        })
    }

    /// Built-ins that are switched on and whose file or directory exists.
    fn active_builtins(&self) -> Vec<ProviderInstance> {
        let disabled = self.disabled_builtins();

        self.builtins
            .iter()
            .filter(|builtin| !disabled.contains(&builtin.id) && builtin.exists())
            .map(|builtin| {
                let saved = builtin.instance();
                let state = self.run(&saved);
                ProviderInstance {
                    saved,
                    builtin: true,
                    state,
                }
            })
            .collect()
    }

    /// Re-runs all saved instances of native providers so that changes on disk show up.
    fn rescan_native_instances(&self) {
        let natives: Vec<SavedProviderInstance> = self
            .instances
            .read()
            .unwrap()
            .iter()
            .filter(|i| self.native(&i.saved.provider).is_some())
            .map(|i| i.saved.clone())
            .collect();

        // Run without holding the lock; reading files may be slow
        let states: Vec<_> = natives
            .iter()
            .map(|saved| (&saved.id, self.run(saved)))
            .collect();

        let mut instances = self.instances.write().unwrap();
        for (id, state) in states {
            if let Some(instance) = instances.iter_mut().find(|i| &i.saved.id == id) {
                instance.state = state;
            }
        }
    }

    /// Built-ins first, then saved instances in the order they were added.
    ///
    /// Blocks while native providers read their files; call from a blocking context.
    pub fn list_instances(&self) -> Vec<FrontendProviderInstance> {
        let builtins = self.active_builtins();
        self.rescan_native_instances();

        let instances = self.instances.read().unwrap();

        builtins
            .iter()
            .chain(instances.iter())
            .map(|instance| self.to_frontend(instance))
            .collect()
    }

    pub fn list_builtin_sources(&self) -> Vec<FrontendBuiltinSource> {
        let disabled = self.disabled_builtins();

        self.builtins
            .iter()
            .map(|builtin| FrontendBuiltinSource {
                id: builtin.id.clone(),
                label: builtin.label.clone(),
                path: builtin.path.to_string_lossy().into_owned(),
                enabled: !disabled.contains(&builtin.id),
                exists: builtin.exists(),
            })
            .collect()
    }

    pub fn set_builtin_source_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<(), KubeconfigProvidersError> {
        if !self.builtins.iter().any(|b| b.id == id) {
            return Err(KubeconfigProvidersError::NoSuchInstance(id.to_owned()));
        }

        Ok(self.builtin_settings.set_enabled(id, enabled)?)
    }

    /// Runs the provider and saves the instance only if that succeeded.
    ///
    /// Blocks while the provider runs; call from a blocking context.
    pub fn add(
        &self,
        provider: &str,
        values: FormValues,
    ) -> Result<FrontendProviderInstance, KubeconfigProvidersError> {
        if self
            .native(provider)
            .is_some_and(|native| !native.addable())
        {
            return Err(KubeconfigProvidersError::NotAddable(provider.to_owned()));
        }

        let saved = SavedProviderInstance {
            id: random_id(8),
            provider: provider.to_owned(),
            values,
        };

        let clusters = self.try_run(&saved)?;

        self.service.add(saved.clone())?;

        let instance = ProviderInstance {
            saved,
            builtin: false,
            state: InstanceState::Ready(clusters),
        };
        let frontend = self.to_frontend(&instance);

        self.instances.write().unwrap().push(instance);

        Ok(frontend)
    }

    pub fn remove(&self, id: &str) -> Result<(), KubeconfigProvidersError> {
        if BuiltinSource::is_builtin_id(id) {
            return Err(KubeconfigProvidersError::NotRemovable(id.to_owned()));
        }

        self.service.remove(id)?;

        let removed = {
            let mut instances = self.instances.write().unwrap();
            let index = instances.iter().position(|i| i.saved.id == id);
            index.map(|index| instances.remove(index))
        };

        for source in removed.iter().flat_map(ProviderInstance::in_memory_sources) {
            self.app.state::<ClusterStateRegistry>().forget(&source);
        }

        Ok(())
    }

    /// Re-runs the provider of an instance, e.g. to obtain fresh credentials.
    ///
    /// For script providers, the cluster's managed state is dropped so that the next
    /// connection uses the new kubeconfig; tabs that are already open need to be reopened.
    ///
    /// Blocks while the provider runs; call from a blocking context.
    pub fn refresh(&self, id: &str) -> Result<FrontendProviderInstance, KubeconfigProvidersError> {
        if let Some(builtin) = self.builtins.iter().find(|b| b.id == id) {
            let saved = builtin.instance();
            let state = self.run(&saved);

            return Ok(self.to_frontend(&ProviderInstance {
                saved,
                builtin: true,
                state,
            }));
        }

        let saved = self
            .instances
            .read()
            .unwrap()
            .iter()
            .find(|i| i.saved.id == id)
            .map(|i| i.saved.clone())
            .ok_or_else(|| KubeconfigProvidersError::NoSuchInstance(id.to_owned()))?;

        let state = self.run(&saved);

        let (previous_sources, frontend) = {
            let mut instances = self.instances.write().unwrap();
            let instance = instances
                .iter_mut()
                .find(|i| i.saved.id == id)
                .ok_or_else(|| KubeconfigProvidersError::NoSuchInstance(id.to_owned()))?;

            let previous_sources = instance.in_memory_sources();
            instance.state = state;

            (previous_sources, self.to_frontend(instance))
        };

        for source in previous_sources {
            self.app.state::<ClusterStateRegistry>().forget(&source);
        }

        Ok(frontend)
    }

    /// Returns the in-memory kubeconfig backing the given script context source.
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
            InstanceState::Ready(clusters) => clusters
                .iter()
                .find_map(|cluster| match cluster {
                    ResolvedCluster::Ready {
                        context_source: source,
                        kubeconfig: Some(kubeconfig),
                        ..
                    } if source == context_source => Some(kubeconfig.as_ref().clone()),
                    _ => None,
                })
                .ok_or_else(|| {
                    KubeconfigProvidersError::NoSuchInstance(context_source.to_string())
                }),
            InstanceState::Failed(error) => {
                Err(KubeconfigProvidersError::Unavailable(error.clone()))
            }
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum KubeconfigProvidersError {
    #[error("No kubeconfig provider instance with id {0}")]
    NoSuchInstance(String),

    #[error("The built-in kubeconfig source {0} can't be removed, only switched off")]
    NotRemovable(String),

    #[error("The kubeconfig provider {0} only backs built-in sources and can't be added")]
    NotAddable(String),

    #[error("The kubeconfig provider failed: {0}")]
    Unavailable(String),

    #[error(transparent)]
    Provider(#[from] KubeconfigProviderError),

    #[error("{0}")]
    Native(String),

    #[error("Failed to save kubeconfig provider instances: {0}")]
    Persistence(#[from] kubeconfig_provider_instance_service::Error),

    #[error("Failed to save the built-in kubeconfig source settings: {0}")]
    Settings(#[from] builtin_kubeconfig_sources_service::Error),
}
