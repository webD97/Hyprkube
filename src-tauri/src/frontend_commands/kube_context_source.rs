use serde::{Deserialize, Serialize};

/// The `provider` of every [`KubeContextSource`] that is read from a kubeconfig file on
/// disk. The `source` is the file's path.
pub const FILE_CONTEXT_SOURCE_PROVIDER: &str = "file";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct KubeContextSource {
    pub provider: String,
    pub source: String,
    pub context: String,
}

impl KubeContextSource {
    /// Key for per-cluster persisted data such as caches.
    ///
    /// File-based contexts keep using the bare context name for compatibility with existing
    /// caches. Other sources may produce the same context name more than once (and may change
    /// it between runs), so they are keyed by their source instead.
    pub fn cache_key(&self) -> String {
        match self.provider.as_str() {
            FILE_CONTEXT_SOURCE_PROVIDER => self.context.clone(),
            provider => format!("{provider}-{}", self.source),
        }
    }
}

impl std::fmt::Display for KubeContextSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://{}#{}", self.provider, self.source, self.context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(provider: &str, source: &str, context: &str) -> KubeContextSource {
        KubeContextSource {
            provider: provider.to_owned(),
            source: source.to_owned(),
            context: context.to_owned(),
        }
    }

    #[test]
    fn test_cache_key() {
        assert_eq!(
            "dev",
            source(FILE_CONTEXT_SOURCE_PROVIDER, "/home/me/.kube/config", "dev").cache_key()
        );
        assert_eq!("script-abc", source("script", "abc", "dev").cache_key());
    }
}
