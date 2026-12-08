use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{
    kubeconfig_providers::native::{
        Paths, KUBECONFIG_DIRECTORY_PROVIDER, KUBECONFIG_FILE_PROVIDER, NAME_KEY, PATH_KEY,
    },
    persistence::kubeconfig_provider_instance_service::SavedProviderInstance,
    scripting::types::form_widgets::FormValues,
};

/// Prefix of the ids of built-in sources. Saved instances use random ids without a colon.
const BUILTIN_ID_PREFIX: &str = "builtin:";

/// A provider instance that is always present unless the user switches it off. Built-ins are
/// defined here, not saved, so they can't be removed.
#[derive(Clone, Debug)]
pub struct BuiltinSource {
    pub id: String,
    pub label: String,
    pub provider: &'static str,
    pub path: PathBuf,
}

impl BuiltinSource {
    fn new(id: &str, label: String, provider: &'static str, path: PathBuf) -> Self {
        Self {
            id: format!("{BUILTIN_ID_PREFIX}{id}"),
            label,
            provider,
            path,
        }
    }

    pub fn is_builtin_id(id: &str) -> bool {
        id.starts_with(BUILTIN_ID_PREFIX)
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// The instance that this built-in stands for.
    pub fn instance(&self) -> SavedProviderInstance {
        SavedProviderInstance {
            id: self.id.clone(),
            provider: self.provider.to_owned(),
            values: FormValues::from_iter([
                (PATH_KEY, self.path.to_string_lossy().into_owned()),
                (NAME_KEY, self.label.clone()),
            ]),
        }
    }
}

/// The default kubeconfig and the kubeconfig directories of Lens, OpenLens and Freelens.
pub fn builtin_sources(
    paths: &Paths,
    home: Option<&Path>,
    config_dir: Option<&Path>,
) -> Vec<BuiltinSource> {
    let mut sources = Vec::new();

    if let Some(home) = home {
        let path = home.join(".kube").join("config");
        sources.push(BuiltinSource::new(
            "kubeconfig",
            paths.display(&path),
            KUBECONFIG_FILE_PROVIDER,
            path,
        ));
    }

    if let Some(config_dir) = config_dir {
        for lens in ["Lens", "OpenLens", "Freelens"] {
            sources.push(BuiltinSource::new(
                &lens.to_lowercase(),
                lens.to_owned(),
                KUBECONFIG_DIRECTORY_PROVIDER,
                config_dir.join(lens).join("kubeconfigs"),
            ));
        }
    }

    sources
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FrontendBuiltinSource {
    pub id: String,
    pub label: String,
    pub path: String,
    pub enabled: bool,
    /// Whether the file or directory exists. Missing built-ins are not listed as clusters.
    pub exists: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_sources() {
        let home = PathBuf::from("/home/me");
        let config = PathBuf::from("/home/me/.config");
        let paths = Paths::new(Some(home.clone()));

        let sources = builtin_sources(&paths, Some(&home), Some(&config));
        let summary: Vec<_> = sources
            .iter()
            .map(|s| (s.id.as_str(), s.label.as_str(), s.provider))
            .collect();

        assert_eq!(
            vec![
                (
                    "builtin:kubeconfig",
                    "~/.kube/config",
                    KUBECONFIG_FILE_PROVIDER
                ),
                ("builtin:lens", "Lens", KUBECONFIG_DIRECTORY_PROVIDER),
                (
                    "builtin:openlens",
                    "OpenLens",
                    KUBECONFIG_DIRECTORY_PROVIDER
                ),
                (
                    "builtin:freelens",
                    "Freelens",
                    KUBECONFIG_DIRECTORY_PROVIDER
                ),
            ],
            summary
        );
        assert_eq!(
            PathBuf::from("/home/me/.config/OpenLens/kubeconfigs"),
            sources[2].path
        );
        assert_eq!(
            PathBuf::from("/home/me/.config/Freelens/kubeconfigs"),
            sources[3].path
        );
        assert!(sources.iter().all(|s| BuiltinSource::is_builtin_id(&s.id)));
    }
}
