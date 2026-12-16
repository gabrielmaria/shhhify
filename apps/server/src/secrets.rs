use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use async_trait::async_trait;
use thiserror::Error;

#[derive(Debug, Error, Clone)]
pub enum SecretError {
    #[error("secret storage is unavailable")]
    Unavailable,
}

/// Secrets live in the operating system credential store. Implementations must
/// never write secrets to the application database or configuration files.
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
    async fn set(&self, account: &str, value: &str) -> Result<(), SecretError>;
    async fn delete(&self, account: &str) -> Result<(), SecretError>;
}

pub struct KeychainStore {
    service: String,
}

impl KeychainStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

async fn keychain_task<T, F>(operation: F) -> Result<T, SecretError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, SecretError> + Send + 'static,
{
    match tokio::task::spawn_blocking(operation).await {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "Keychain worker failed");
            Err(SecretError::Unavailable)
        }
    }
}

#[async_trait]
impl SecretStore for KeychainStore {
    async fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        let service = self.service.clone();
        let account = account.to_string();
        keychain_task(move || {
            let entry =
                keyring::Entry::new(&service, &account).map_err(|_| SecretError::Unavailable)?;
            match entry.get_password() {
                Ok(secret) => Ok(Some(secret)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(error) => {
                    tracing::warn!(%error, "Could not read Keychain item");
                    Err(SecretError::Unavailable)
                }
            }
        })
        .await
    }

    async fn set(&self, account: &str, value: &str) -> Result<(), SecretError> {
        let service = self.service.clone();
        let account = account.to_string();
        let value = value.to_string();
        keychain_task(move || {
            let entry =
                keyring::Entry::new(&service, &account).map_err(|_| SecretError::Unavailable)?;
            entry.set_password(&value).map_err(|error| {
                tracing::warn!(%error, "Could not save Keychain item");
                SecretError::Unavailable
            })
        })
        .await
    }

    async fn delete(&self, account: &str) -> Result<(), SecretError> {
        let service = self.service.clone();
        let account = account.to_string();
        keychain_task(move || {
            let entry =
                keyring::Entry::new(&service, &account).map_err(|_| SecretError::Unavailable)?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(error) => {
                    tracing::warn!(%error, "Could not delete Keychain item");
                    Err(SecretError::Unavailable)
                }
            }
        })
        .await
    }
}

/// In-memory implementation for tests. Never used by the application binary.
#[derive(Clone, Default)]
pub struct MemorySecretStore {
    values: Arc<RwLock<HashMap<String, String>>>,
}

#[async_trait]
impl SecretStore for MemorySecretStore {
    async fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        Ok(self
            .values
            .read()
            .map_err(|_| SecretError::Unavailable)?
            .get(account)
            .cloned())
    }

    async fn set(&self, account: &str, value: &str) -> Result<(), SecretError> {
        self.values
            .write()
            .map_err(|_| SecretError::Unavailable)?
            .insert(account.to_string(), value.to_string());
        Ok(())
    }

    async fn delete(&self, account: &str) -> Result<(), SecretError> {
        self.values
            .write()
            .map_err(|_| SecretError::Unavailable)?
            .remove(account);
        Ok(())
    }
}
