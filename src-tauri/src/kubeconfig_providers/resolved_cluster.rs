use kube::config::Kubeconfig;
use serde::Serialize;

use crate::frontend_commands::KubeContextSource;

/// One cluster that running a provider instance produced.
#[derive(Clone, Debug)]
pub enum ResolvedCluster {
    Ready {
        /// Display name; `None` lets the frontend derive one from the context name
        title: Option<String>,
        context_source: KubeContextSource,
        /// The kubeconfig, if it only exists in memory (script providers). File-based
        /// clusters are read from disk on connect instead.
        kubeconfig: Option<Box<Kubeconfig>>,
    },
    /// Part of the instance could not be read, e.g. one broken file in a directory.
    Failed { title: String, error: String },
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FrontendCluster {
    /// Display name; `None` if the frontend should derive one from the context name
    pub title: Option<String>,
    /// How to connect to the cluster; `None` if it could not be read
    pub context_source: Option<KubeContextSource>,
    /// Why the cluster could not be read, if it couldn't
    pub error: Option<String>,
}

impl From<&ResolvedCluster> for FrontendCluster {
    fn from(cluster: &ResolvedCluster) -> Self {
        match cluster {
            ResolvedCluster::Ready {
                title,
                context_source,
                ..
            } => Self {
                title: title.clone(),
                context_source: Some(context_source.clone()),
                error: None,
            },
            ResolvedCluster::Failed { title, error } => Self {
                title: Some(title.clone()),
                context_source: None,
                error: Some(error.clone()),
            },
        }
    }
}
