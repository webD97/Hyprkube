use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    persistence::repository::{self, Context, Repository},
    scripting::types::form_widgets::FormValues,
};

const PERSISTENCE_KEY: &str = "kubeconfig_provider_instances";

/// A provider plus the form values the user entered for it. The resulting kubeconfig is
/// deliberately not persisted: it is rebuilt from these values on every start.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedProviderInstance {
    pub id: String,
    pub provider: String,
    pub values: FormValues,
}

/// Persists saved kubeconfig provider instances. Values may contain credentials (e.g. a
/// pasted kubeconfig), so they live in the [`Context::Credentials`] store.
pub struct KubeconfigProviderInstanceService {
    repository: Arc<Repository>,
}

impl KubeconfigProviderInstanceService {
    pub fn new(repository: Arc<Repository>) -> Self {
        Self { repository }
    }

    pub fn list(&self) -> Result<Vec<SavedProviderInstance>, Error> {
        Ok(self
            .repository
            .read_key(&Context::Credentials, PERSISTENCE_KEY)?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default())
    }

    pub fn add(&self, instance: SavedProviderInstance) -> Result<(), Error> {
        let mut instances = self.list()?;
        instances.push(instance);
        self.save(instances)
    }

    pub fn remove(&self, id: &str) -> Result<(), Error> {
        let mut instances = self.list()?;
        instances.retain(|i| i.id != id);
        self.save(instances)
    }

    fn save(&self, instances: Vec<SavedProviderInstance>) -> Result<(), Error> {
        Ok(self.repository.set_key(
            &Context::Credentials,
            PERSISTENCE_KEY,
            serde_json::to_value(instances)?,
        )?)
    }
}

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error(transparent)]
    Repository(#[from] repository::Error),

    #[error(transparent)]
    Serialization(#[from] serde_json::Error),
}
