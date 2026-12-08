use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use futures::{Stream, StreamExt};
use k8s_openapi::apiextensions_apiserver::pkg::apis::apiextensions::v1::CustomResourceDefinition;
use kube::{
    api::{GroupVersionKind, ListParams},
    config::{KubeConfigOptions, Kubeconfig},
};
use serde::Serialize;

use crate::{
    app_state::{ChannelTasks, ClusterStateRegistry, ManagerExt},
    cluster_discovery::{
        ApiGroupSource, ClusterDiscovery, ClusterState, CompletedDiscovery, DiscoveredResource,
        InflightDiscovery,
    },
    frontend_commands::{KubeContextSource, FILE_CONTEXT_SOURCE_PROVIDER},
    kubeconfig_providers::{KubeconfigProviders, CONTEXT_SOURCE_PROVIDER},
    persistence::{
        apiserver_version_cache_service::{ApiserverVersionCacheService, CachedApiserverVersion},
        discovery_cache_service::DiscoveryCacheService,
        repository::Repository,
    },
    scripting::{
        resource_context_menu_facade::ResourceContextMenuFacade,
        resource_presentation_facade::ResourcePresentationFacade,
        scripts_provider::ScriptsProvider,
    },
};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub enum FrontendDiscoveryEvent {
    /// A resource kind that was either discovered from the cluster or read from cache
    DiscoveredResource(DiscoveredResource),
    /// A resource kind that was previously cached but vanished from the cluster (i.e. CRD uninstall)
    RemovedResource(DiscoveredResource),
    CustomResourceDefinition((GroupVersionKind, Box<CustomResourceDefinition>)),
    DiscoveryComplete(()),
}

impl From<&InternalDiscoveryEvent> for FrontendDiscoveryEvent {
    fn from(value: &InternalDiscoveryEvent) -> Self {
        match value {
            InternalDiscoveryEvent::DiscoveredResource(resource) => {
                FrontendDiscoveryEvent::DiscoveredResource(resource.clone())
            }
            InternalDiscoveryEvent::CustomResourceDefinition(inner) => {
                FrontendDiscoveryEvent::CustomResourceDefinition(inner.clone())
            }
            InternalDiscoveryEvent::DiscoveryComplete(_) => {
                FrontendDiscoveryEvent::DiscoveryComplete(())
            }
        }
    }
}

pub enum InternalDiscoveryEvent {
    /// A resource kind that was either discovered from the cluster or read from cache
    DiscoveredResource(DiscoveredResource),
    CustomResourceDefinition((GroupVersionKind, Box<CustomResourceDefinition>)),
    DiscoveryComplete(kube::Discovery),
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn connect_cluster(
    app: tauri::AppHandle,
    channel: tauri::ipc::Channel<FrontendDiscoveryEvent>,
    context_source: KubeContextSource,
) -> Result<(), String> {
    crate::internal::tracing::set_span_request_id();

    let clusters = app.state::<ClusterStateRegistry>();
    let background_tasks = Arc::clone(&app.state::<ChannelTasks>());
    let scripts_provider = app.state::<ScriptsProvider>();
    let repository = app.state::<Repository>();

    let repository = Arc::clone(&repository);
    let clusters = Arc::clone(&clusters);
    let scripts_provider = Arc::clone(&scripts_provider);

    let _ = background_tasks.submit(channel.id(), async move {
        // Fast path: If there is already a discovery, use its results
        if let Ok(discovery) = clusters.discovery_for(&context_source) {
            match &*discovery {
                ClusterDiscovery::Inflight(discovery) => {
                    tracing::info!("Attaching to inflight discovery");

                    let mut stream = std::pin::pin!(discovery.subscribe());
                    while let Some(event) = stream.next().await {
                        channel.send(event)?;
                    }
                }
                ClusterDiscovery::Completed(discovery) => {
                    tracing::info!("Skipping discovery, serving in-memory results");

                    for resource in discovery.resources.values() {
                        channel
                            .send(FrontendDiscoveryEvent::DiscoveredResource(resource.clone()))?;
                    }
                }
            }

            channel.send(FrontendDiscoveryEvent::DiscoveryComplete(()))?;

            return Ok(());
        }

        tracing::info!("Starting discovery for cluster {}", context_source);

        let client = make_client(&app, &context_source).await?;

        let resource_presentation_facade = ResourcePresentationFacade::new(app.clone());
        resource_presentation_facade.evaluate(&scripts_provider)?;

        let context_menu_facade = ResourceContextMenuFacade::new(app.clone(), client.clone());
        context_menu_facade.evaluate(&scripts_provider)?;

        // Attachable stuff
        let inflight = Arc::new(InflightDiscovery::new());

        let cluster_state = clusters.manage(ClusterState::new(
            context_source.clone(),
            client.clone(),
            Arc::new(ClusterDiscovery::Inflight(Arc::clone(&inflight))),
            context_menu_facade,
            resource_presentation_facade,
        ));

        // Cached part
        tracing::info!("Serving cached resources");
        let discovery_cache =
            DiscoveryCacheService::new(&context_source.cache_key(), Arc::clone(&repository));

        let previously_cached = discovery_cache.read_cache().unwrap_or_else(|e| {
            tracing::error!("Failed to read on-disk discovery cache: {e}");
            HashSet::new()
        });

        for cached in &previously_cached {
            inflight.send(FrontendDiscoveryEvent::DiscoveredResource(cached.clone()));
            channel.send(FrontendDiscoveryEvent::DiscoveredResource(cached.clone()))?;
        }

        // Online part
        tracing::info!("Performing live-discovery against cluster");

        let version_cache =
            ApiserverVersionCacheService::new(&context_source.cache_key(), Arc::clone(&repository));
        let version_client = client.clone();

        let discovery_fut = async move {
            let mut confirmed_resources = HashSet::new();
            let mut resources: HashMap<GroupVersionKind, DiscoveredResource> = HashMap::new();
            let mut crds: HashMap<GroupVersionKind, CustomResourceDefinition> = HashMap::new();

            let mut discovery_stream = std::pin::pin!(online_discovery(client.clone()));
            let mut kube_discovery: Option<Arc<kube::Discovery>> = None;

            while let Some(msg) = discovery_stream.next().await {
                let msg = msg?;

                // Save
                match msg {
                    InternalDiscoveryEvent::DiscoveredResource(resource) => {
                        confirmed_resources.insert(resource.clone());

                        let gvk = GroupVersionKind::gvk(
                            &resource.group,
                            &resource.version,
                            &resource.kind,
                        );

                        resources.entry(gvk).insert_entry(resource.clone());

                        // Forward to inflight cache
                        inflight.send(FrontendDiscoveryEvent::DiscoveredResource(resource.clone()));

                        // Forward to frontend
                        channel.send(FrontendDiscoveryEvent::DiscoveredResource(resource))?;
                    }
                    InternalDiscoveryEvent::CustomResourceDefinition((gvk, crd)) => {
                        crds.entry(gvk.clone()).insert_entry(*crd.clone());
                        // Forward to inflight cache
                        inflight.send(FrontendDiscoveryEvent::CustomResourceDefinition((
                            gvk.clone(),
                            crd.clone(),
                        )));

                        // Forward to frontend
                        channel
                            .send(FrontendDiscoveryEvent::CustomResourceDefinition((gvk, crd)))?;
                    }
                    InternalDiscoveryEvent::DiscoveryComplete(discovery) => {
                        kube_discovery = Some(Arc::new(discovery))
                    }
                }
            }

            // Find resource kinds that vanished from the cluster and remove them from UI and cache
            for removed_resource in previously_cached.difference(&confirmed_resources) {
                tracing::info!(
                    "Removing stale resource {}.{} from cache as it no longer exists in the cluster",
                    removed_resource.kind,
                    removed_resource.group
                );

                let msg = FrontendDiscoveryEvent::RemovedResource(removed_resource.to_owned());

                inflight.send(msg.clone());
                channel.send(msg)?;
            }

            if let Err(e) = discovery_cache.set_cache(confirmed_resources) {
                tracing::warn!("Error updating resource cache: {}", e);
            }

            let result = CompletedDiscovery { resources, crds };

            cluster_state.finalize_discovery(result, kube_discovery);

            channel.send(FrontendDiscoveryEvent::DiscoveryComplete(()))?;

            Ok::<(), anyhow::Error>(())
        };

        let version_fut = async move {
            match version_client.apiserver_version().await {
                Ok(info) => {
                    let cached = CachedApiserverVersion {
                        git_version: info.git_version,
                        fetched_at: chrono::Utc::now().to_rfc3339(),
                    };

                    if let Err(e) = version_cache.set(&cached) {
                        tracing::warn!("Failed to cache apiserver version: {e}");
                    }
                }
                Err(e) => tracing::warn!("Failed to query apiserver version: {e}"),
            }
        };

        let (discovery_result, ()) = tokio::join!(discovery_fut, version_fut);
        discovery_result?;

        Ok(())
    });

    Ok(())
}

#[tauri::command]
#[tracing::instrument(skip_all, fields(request_id = tracing::field::Empty))]
pub async fn get_apiserver_gitversion(
    app: tauri::AppHandle,
    context_source: KubeContextSource,
) -> Result<Option<CachedApiserverVersion>, String> {
    crate::internal::tracing::set_span_request_id();

    let repository = Arc::clone(&app.state::<Repository>());
    let service = ApiserverVersionCacheService::new(&context_source.cache_key(), repository);

    service.read().map_err(|e| e.to_string())
}

async fn make_client(
    app: &tauri::AppHandle,
    context_source: &KubeContextSource,
) -> anyhow::Result<kube::Client> {
    let context_name = &context_source.context;

    let kubeconfig = match context_source.provider.as_str() {
        FILE_CONTEXT_SOURCE_PROVIDER => Kubeconfig::read_from(&context_source.source)?,
        CONTEXT_SOURCE_PROVIDER => {
            let providers = Arc::clone(&app.state::<KubeconfigProviders>());
            providers.wait_ready().await;
            providers.kubeconfig_for(context_source)?
        }
        provider => anyhow::bail!("Unsupported kubeconfig provider: {provider}"),
    };

    let options = &KubeConfigOptions {
        context: Some(context_name.clone()),
        ..Default::default()
    };

    let client_config = kube::Config::from_custom_kubeconfig(kubeconfig, options).await?;

    Ok(kube::Client::try_from(client_config)?)
}

/// Whether an API group ships with Kubernetes (vs. being provided by a CRD): the core group
/// (empty name), any dotless group, and the reserved `*.k8s.io` groups are treated as builtin.
fn is_builtin_group(name: &str) -> bool {
    name.ends_with(".k8s.io") || !name.contains('.')
}

/// Performs a discovery of available resources against the given cluster.
///
/// A single aggregated discovery (`kube::Discovery::run_aggregated`) is run up front, so the
/// time-to-first-event is the cost of that full discovery — this does not optimize latency by
/// fetching builtins separately. Once it completes, events are yielded in a stable order:
/// builtin (non-CRD) resources first, then custom resources, then the cached
/// `CustomResourceDefinition`s, and finally a `DiscoveryComplete` event.
fn online_discovery(
    client: kube::Client,
) -> impl Stream<Item = anyhow::Result<InternalDiscoveryEvent>> {
    async_stream::stream! {
        let full_discovery = kube::Discovery::new(client.clone())
            .run_aggregated()
            .await?;

        // Discover builtin resources
        tracing::info!("Starting discovery of builtin resources");
        {
            for group in full_discovery.groups().filter(|group| is_builtin_group(group.name())) {
                for (ar, capabilities) in group.resources_by_stability() {
                    if !capabilities.supports_operation(kube::discovery::verbs::WATCH) {
                        continue;
                    }

                    let resource = DiscoveredResource {
                        group: ar.group.clone(),
                        kind: ar.kind.clone(),
                        plural: ar.plural.clone(),
                        version: ar.version.clone(),
                        source: ApiGroupSource::Builtin,
                        scope: capabilities.scope.into(),
                    };

                    yield Ok(InternalDiscoveryEvent::DiscoveredResource(resource.clone()));
                }
            }
        }
        tracing::debug!("Finished discovery of builtin resources");

        // Discover custom resources
        tracing::info!("Starting discovery of custom resources");
        {
            for group in full_discovery.groups().filter(|group| !is_builtin_group(group.name())) {
                for (ar, capabilities) in group.resources_by_stability() {
                    if !capabilities.supports_operation(kube::discovery::verbs::WATCH) {
                        continue;
                    }

                    let resource = DiscoveredResource {
                        group: ar.group.clone(),
                        kind: ar.kind.clone(),
                        plural: ar.plural.clone(),
                        version: ar.version.clone(),
                        source: ApiGroupSource::CustomResource,
                        scope: capabilities.scope.into(),
                    };

                    yield Ok(InternalDiscoveryEvent::DiscoveredResource(resource.clone()));
                }
            }
        }
        tracing::debug!("Finished discovery of custom resources");

        // Cache custom resource definitions
        tracing::info!("Starting caching of custom resource definitions");
        {
            let api: kube::Api<CustomResourceDefinition> = kube::Api::all(client.clone());
            let crd_list = api.list(&ListParams::default()).await?;

            // Handle groups for custom resources
            for crd in crd_list.items {
                let latest = crd.spec.versions.first();

                if let Some(latest) = latest {
                    let gvk = GroupVersionKind::gvk(&crd.spec.group, &latest.name, &crd.spec.names.kind);
                    yield Ok(InternalDiscoveryEvent::CustomResourceDefinition((gvk, Box::new(crd))));
                } else {
                    tracing::error!("CustomResourceDefinition {}.{} has no versions.", crd.spec.names.kind, crd.spec.group);
                    continue;
                }
            }
        }
        tracing::debug!("Finished caching of custom resource definitions");

        yield Ok(InternalDiscoveryEvent::DiscoveryComplete(full_discovery));
    }
}
