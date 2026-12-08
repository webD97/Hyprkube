use crate::{
    kubeconfig_providers::ResolvedCluster,
    scripting::types::form_widgets::{FormValues, FormWidget},
};

use super::{clusters_of_file, path_form, NativeProvider, Paths};

pub const KUBECONFIG_FILE_PROVIDER: &str = "Kubeconfig file";

/// Every context of a single kubeconfig file.
pub struct KubeconfigFile {
    paths: Paths,
}

impl KubeconfigFile {
    pub fn new(paths: Paths) -> Self {
        Self { paths }
    }
}

impl NativeProvider for KubeconfigFile {
    fn name(&self) -> &'static str {
        KUBECONFIG_FILE_PROVIDER
    }

    fn form(&self) -> Vec<FormWidget> {
        path_form("~/.kube/config")
    }

    /// Only backs the built-in `~/.kube/config` source. A single extra file is better added
    /// as a directory or pasted.
    fn addable(&self) -> bool {
        false
    }

    fn section(&self, values: &FormValues) -> String {
        self.paths.section(values)
    }

    fn run(&self, values: &FormValues) -> Result<Vec<ResolvedCluster>, String> {
        let path = self.paths.expand_value(values)?;

        if !path.is_file() {
            return Err(format!("{} is not a file", self.paths.display(&path)));
        }

        clusters_of_file(&path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kubeconfig_providers::native::{test_support::*, PATH_KEY};

    fn run(path: &std::path::Path) -> Result<Vec<ResolvedCluster>, String> {
        KubeconfigFile::new(Paths::new(None))
            .run(&FormValues::from_iter([(PATH_KEY, path.to_str().unwrap())]))
    }

    #[test]
    fn test_lists_every_context() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        write(&path, &kubeconfig(&["dev", "prod"]));

        assert_eq!(
            vec!["config#dev", "config#prod"],
            summarize(&run(&path).unwrap())
        );
    }

    #[test]
    fn test_err_on_missing_or_invalid_file() {
        let dir = tempfile::tempdir().unwrap();
        let invalid = dir.path().join("invalid");
        write(&invalid, "contexts: 42");

        assert!(run(&dir.path().join("missing")).is_err());
        assert!(run(dir.path()).is_err());
        assert!(run(&invalid).is_err());
    }
}
