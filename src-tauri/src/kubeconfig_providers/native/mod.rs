//! Kubeconfig providers implemented in Rust.
//!
//! Script providers are pure and can't touch the file system. Reading kubeconfigs from disk
//! is therefore done natively. Native providers show up next to script providers and are
//! saved and listed the same way.

mod kubeconfig_directory;
mod kubeconfig_file;

use std::{
    path::{Path, PathBuf, MAIN_SEPARATOR},
    sync::Arc,
};

use kube::config::Kubeconfig;

pub use kubeconfig_directory::{KubeconfigDirectory, KUBECONFIG_DIRECTORY_PROVIDER};
pub use kubeconfig_file::{KubeconfigFile, KUBECONFIG_FILE_PROVIDER};

use crate::{
    frontend_commands::{KubeContextSource, FILE_CONTEXT_SOURCE_PROVIDER},
    kubeconfig_providers::ResolvedCluster,
    scripting::types::form_widgets::{FormValues, FormWidget, TextInput, WidgetBase},
};

/// Form key of the path input shared by all native providers.
pub const PATH_KEY: &str = "path";
/// Form key of the optional display name shared by all native providers.
pub const NAME_KEY: &str = "name";

pub trait NativeProvider: Send + Sync {
    fn name(&self) -> &'static str;

    fn form(&self) -> Vec<FormWidget>;

    /// Name of the cluster list that an instance with the given values is shown in. Every
    /// instance of a native provider gets a list of its own.
    fn section(&self, values: &FormValues) -> String;

    /// Reads the clusters for the given (already validated) values.
    fn run(&self, values: &FormValues) -> Result<Vec<ResolvedCluster>, String>;

    /// Whether users can add instances via the "Add cluster from provider…" menu. Providers
    /// that only back built-in sources return `false`.
    fn addable(&self) -> bool {
        true
    }
}

/// All native providers, in the order they are offered to the user.
pub fn all(paths: Paths) -> Vec<Arc<dyn NativeProvider>> {
    vec![
        Arc::new(KubeconfigFile::new(paths.clone())),
        Arc::new(KubeconfigDirectory::new(paths)),
    ]
}

/// Resolves and displays user-entered paths relative to the home directory.
#[derive(Clone, Debug)]
pub struct Paths {
    home: Option<PathBuf>,
}

impl Paths {
    pub fn new(home: Option<PathBuf>) -> Self {
        Self { home }
    }

    /// Expands a leading `~` and requires the result to be absolute.
    pub fn expand(&self, raw: &str) -> Result<PathBuf, String> {
        let path = match raw.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', MAIN_SEPARATOR]) => self
                .home
                .as_ref()
                .ok_or("The home directory is unknown")?
                .join(rest.trim_start_matches(['/', MAIN_SEPARATOR])),
            _ => PathBuf::from(raw),
        };

        if !path.is_absolute() {
            return Err(format!("{raw} is not an absolute path"));
        }

        Ok(path)
    }

    /// Shortens paths in the home directory to `~/...`.
    pub fn display(&self, path: &Path) -> String {
        match self
            .home
            .as_ref()
            .and_then(|home| path.strip_prefix(home).ok())
        {
            Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
            None => path.display().to_string(),
        }
    }

    /// The section of a native provider instance: its display name, else its path.
    fn section(&self, values: &FormValues) -> String {
        if let Some(name) = values.text(NAME_KEY) {
            return name.to_owned();
        }

        let raw = values.text(PATH_KEY).unwrap_or_default();

        self.expand(raw)
            .map(|path| self.display(&path))
            .unwrap_or_else(|_| raw.to_owned())
    }

    fn expand_value(&self, values: &FormValues) -> Result<PathBuf, String> {
        self.expand(values.text(PATH_KEY).ok_or("A path is required")?)
    }
}

fn path_form(path_placeholder: &str) -> Vec<FormWidget> {
    vec![
        FormWidget::TextInput(TextInput {
            base: WidgetBase {
                key: PATH_KEY.to_owned(),
                label: "Path".to_owned(),
                placeholder: Some(path_placeholder.to_owned()),
                default: None,
                required: true,
            },
        }),
        FormWidget::TextInput(TextInput {
            base: WidgetBase {
                key: NAME_KEY.to_owned(),
                label: "Display name".to_owned(),
                placeholder: Some("Defaults to the path".to_owned()),
                default: None,
                required: false,
            },
        }),
    ]
}

/// One cluster per context of the kubeconfig at `path`.
fn clusters_of_file(path: &Path) -> Result<Vec<ResolvedCluster>, String> {
    let kubeconfig = Kubeconfig::read_from(path).map_err(|e| e.to_string())?;
    let source = path.to_string_lossy().into_owned();

    Ok(kubeconfig
        .contexts
        .into_iter()
        .map(|context| ResolvedCluster::Ready {
            title: None,
            context_source: KubeContextSource {
                provider: FILE_CONTEXT_SOURCE_PROVIDER.to_owned(),
                source: source.clone(),
                context: context.name,
            },
            kubeconfig: None,
        })
        .collect())
}

#[cfg(test)]
pub(super) mod test_support {
    use std::path::Path;

    use crate::kubeconfig_providers::ResolvedCluster;

    pub fn kubeconfig(contexts: &[&str]) -> String {
        let contexts = contexts
            .iter()
            .map(|c| format!("  - name: {c}\n    context:\n      cluster: c\n      user: u\n"))
            .collect::<String>();

        format!(
            "apiVersion: v1\nkind: Config\nclusters:\n  - name: c\n    cluster:\n      server: https://127.0.0.1:6443\nusers:\n  - name: u\n    user: {{}}\ncontexts:\n{contexts}"
        )
    }

    pub fn write(path: &Path, content: &str) {
        std::fs::write(path, content).unwrap();
    }

    /// `(source, context)` of ready clusters, `title: error` of failed ones.
    pub fn summarize(clusters: &[ResolvedCluster]) -> Vec<String> {
        clusters
            .iter()
            .map(|cluster| match cluster {
                ResolvedCluster::Ready { context_source, .. } => format!(
                    "{}#{}",
                    Path::new(&context_source.source)
                        .file_name()
                        .unwrap()
                        .to_string_lossy(),
                    context_source.context
                ),
                ResolvedCluster::Failed { title, .. } => format!("failed:{title}"),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Paths {
        Paths::new(Some(PathBuf::from("/home/me")))
    }

    #[test]
    fn test_expand_tilde() {
        assert_eq!(
            PathBuf::from("/home/me/.kube/config"),
            paths().expand("~/.kube/config").unwrap()
        );
        assert_eq!(PathBuf::from("/home/me"), paths().expand("~").unwrap());
        assert_eq!(
            PathBuf::from("/etc/kube"),
            paths().expand("/etc/kube").unwrap()
        );
    }

    #[test]
    fn test_expand_rejects_relative_paths() {
        assert!(paths().expand("kube/config").is_err());
        assert!(paths().expand("~other/config").is_err());
        assert!(Paths::new(None).expand("~/.kube/config").is_err());
    }

    #[test]
    fn test_display_shortens_home() {
        assert_eq!(
            "~/.kube/config",
            paths().display(Path::new("/home/me/.kube/config"))
        );
        assert_eq!("/etc/kube", paths().display(Path::new("/etc/kube")));
    }

    #[test]
    fn test_section_prefers_name() {
        let named = FormValues::from_iter([(PATH_KEY, "/home/me/a"), (NAME_KEY, "Work")]);
        let unnamed = FormValues::from_iter([(PATH_KEY, "/home/me/a"), (NAME_KEY, " ")]);

        assert_eq!("Work", paths().section(&named));
        assert_eq!("~/a", paths().section(&unnamed));
    }
}
