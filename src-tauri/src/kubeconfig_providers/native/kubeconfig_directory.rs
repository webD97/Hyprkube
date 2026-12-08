use crate::{
    kubeconfig_providers::ResolvedCluster,
    scripting::types::form_widgets::{FormValues, FormWidget},
};

use super::{clusters_of_file, path_form, NativeProvider, Paths};

pub const KUBECONFIG_DIRECTORY_PROVIDER: &str = "Kubeconfig directory";

/// Every context of every kubeconfig file in a directory (not recursive), e.g. the
/// directories Lens and OpenLens keep their kubeconfigs in.
pub struct KubeconfigDirectory {
    paths: Paths,
}

impl KubeconfigDirectory {
    pub fn new(paths: Paths) -> Self {
        Self { paths }
    }
}

impl NativeProvider for KubeconfigDirectory {
    fn name(&self) -> &'static str {
        KUBECONFIG_DIRECTORY_PROVIDER
    }

    fn form(&self) -> Vec<FormWidget> {
        path_form("~/.kube/configs")
    }

    fn section(&self, values: &FormValues) -> String {
        self.paths.section(values)
    }

    /// Hidden files and subdirectories are skipped. A file that isn't a valid kubeconfig
    /// becomes a failed cluster so that it doesn't hide the other files.
    fn run(&self, values: &FormValues) -> Result<Vec<ResolvedCluster>, String> {
        let dir = self.paths.expand_value(values)?;
        let cannot_read =
            |e: std::io::Error| format!("Cannot read {}: {e}", self.paths.display(&dir));

        let mut files = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(cannot_read)? {
            let entry = entry.map_err(cannot_read)?;
            let path = entry.path();

            if entry.file_name().to_string_lossy().starts_with('.') || !path.is_file() {
                continue;
            }

            files.push(path);
        }

        // read_dir order is unspecified; keep the cluster list stable
        files.sort();

        Ok(files
            .into_iter()
            .flat_map(|path| {
                clusters_of_file(&path).unwrap_or_else(|error| {
                    vec![ResolvedCluster::Failed {
                        title: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        error,
                    }]
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kubeconfig_providers::native::{test_support::*, PATH_KEY};

    fn run(path: &std::path::Path) -> Result<Vec<ResolvedCluster>, String> {
        KubeconfigDirectory::new(Paths::new(None))
            .run(&FormValues::from_iter([(PATH_KEY, path.to_str().unwrap())]))
    }

    #[test]
    fn test_lists_contexts_of_all_files_sorted() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("b"), &kubeconfig(&["b1", "b2"]));
        write(&dir.path().join("a"), &kubeconfig(&["a1"]));

        assert_eq!(
            vec!["a#a1", "b#b1", "b#b2"],
            summarize(&run(dir.path()).unwrap())
        );
    }

    #[test]
    fn test_skips_hidden_files_and_subdirectories() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("a"), &kubeconfig(&["a1"]));
        write(&dir.path().join(".hidden"), &kubeconfig(&["hidden"]));
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        write(&dir.path().join("sub").join("c"), &kubeconfig(&["c1"]));

        assert_eq!(vec!["a#a1"], summarize(&run(dir.path()).unwrap()));
    }

    #[test]
    fn test_broken_file_becomes_failed_cluster() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("a"), &kubeconfig(&["a1"]));
        write(&dir.path().join("broken"), "contexts: 42");

        assert_eq!(
            vec!["a#a1", "failed:broken"],
            summarize(&run(dir.path()).unwrap())
        );
    }

    #[test]
    fn test_err_on_missing_directory() {
        let dir = tempfile::tempdir().unwrap();

        assert!(run(&dir.path().join("missing")).is_err());
    }
}
