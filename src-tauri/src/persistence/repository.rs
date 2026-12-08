use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Wry};
use tauri_plugin_store::{Store, StoreExt};

use crate::{app_state::ManagedState, cluster_profiles};

#[allow(dead_code)]
pub enum Context {
    ApplicationWide,
    PerClusterProfile(cluster_profiles::ClusterProfileId),
    PerCluster(String),
    /// Data that may contain credentials. On Unix, its file is only readable by the user.
    Credentials,
}

pub struct Repository {
    app: AppHandle,
}

impl ManagedState for Repository {
    type WrappedState = Arc<Repository>;

    fn build(app: tauri::AppHandle) -> Self::WrappedState {
        Arc::new(Self { app })
    }
}

impl Repository {
    pub fn read_key(
        &self,
        context: &Context,
        key: &str,
    ) -> Result<Option<serde_json::Value>, self::Error> {
        Ok(self.get_tauri_store(context)?.get(key))
    }

    pub fn set_key(
        &self,
        context: &Context,
        key: &str,
        value: serde_json::Value,
    ) -> Result<(), self::Error> {
        let store = self.get_tauri_store(context)?;
        store.set(key, value);
        store.save()?;
        Ok(())
    }

    fn get_tauri_store(&self, context: &Context) -> Result<Arc<Store<Wry>>, self::Error> {
        let filename = match context {
            Context::ApplicationWide => "persistence/settings".to_owned(),
            Context::PerCluster(c) => format!("persistence/clusters/{}", c),
            Context::PerClusterProfile(p) => format!("persistence/profiles/{}", p),
            Context::Credentials => "persistence/credentials".to_owned(),
        };

        if let Context::Credentials = context {
            restrict_permissions(&tauri_plugin_store::resolve_store_path(
                &self.app, &filename,
            )?)?;
        }

        Ok(self.app.store(filename)?)
    }
}

/// Makes sure the file at `path` exists and is only accessible by its owner.
///
/// The store plugin writes with `fs::write`, which keeps the mode of an existing file, so
/// creating the file up front means credentials never hit the disk world-readable.
#[cfg(unix)]
fn restrict_permissions(path: &std::path::Path) -> Result<(), self::Error> {
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;

    // Also covers files created before this was in place
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;

    Ok(())
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &std::path::Path) -> Result<(), self::Error> {
    Ok(())
}

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error(transparent)]
    TauriStoreError(#[from] tauri_plugin_store::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Serialize for Error {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::ser::Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    #[test]
    fn test_restrict_permissions_creates_private_file_and_keeps_content() {
        let dir = std::env::temp_dir().join(format!(
            "hyprkube-test-{}",
            crate::internal::mini_id::random_id(8)
        ));
        let path = dir.join("nested").join("credentials");

        restrict_permissions(&path).unwrap();
        assert_eq!(
            0o600,
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777
        );

        std::fs::write(&path, "secret").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

        restrict_permissions(&path).unwrap();
        assert_eq!(
            0o600,
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777
        );
        assert_eq!("secret", std::fs::read_to_string(&path).unwrap());

        std::fs::remove_dir_all(dir).unwrap();
    }
}
