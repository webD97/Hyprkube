use std::{collections::BTreeSet, sync::Arc};

use crate::persistence::repository::{self, Context, Repository};

const PERSISTENCE_KEY: &str = "disabled_builtin_kubeconfig_sources";

/// Remembers which built-in kubeconfig sources the user switched off. Only switched-off ids
/// are stored, so built-ins added in later versions start out switched on.
pub struct BuiltinKubeconfigSourcesService {
    repository: Arc<Repository>,
}

impl BuiltinKubeconfigSourcesService {
    pub fn new(repository: Arc<Repository>) -> Self {
        Self { repository }
    }

    pub fn disabled(&self) -> Result<BTreeSet<String>, Error> {
        Ok(self
            .repository
            .read_key(&Context::ApplicationWide, PERSISTENCE_KEY)?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default())
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), Error> {
        let mut disabled = self.disabled()?;

        if enabled {
            disabled.remove(id);
        } else {
            disabled.insert(id.to_owned());
        }

        Ok(self.repository.set_key(
            &Context::ApplicationWide,
            PERSISTENCE_KEY,
            serde_json::to_value(disabled)?,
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
