use crate::errors::Result;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry<T> {
    pub data: T,
    pub timestamp: DateTime<Utc>,
    pub ttl_seconds: i64,
}

impl<T> CacheEntry<T> {
    pub fn is_expired(&self) -> bool {
        let duration = Duration::seconds(self.ttl_seconds);
        Utc::now() > self.timestamp + duration
    }

    pub fn new(data: T, ttl_seconds: i64) -> Self {
        Self {
            data,
            timestamp: Utc::now(),
            ttl_seconds,
        }
    }
}

pub struct CacheService {
    cache_dir: PathBuf,
}

impl Clone for CacheService {
    fn clone(&self) -> Self {
        Self {
            cache_dir: self.cache_dir.clone(),
        }
    }
}

impl CacheService {
    pub fn new() -> Result<Self> {
        let cache_dir = dirs::cache_dir()
            .ok_or(crate::errors::PackageError::CacheError(
                "Cannot determine cache directory".to_string(),
            ))?
            .join("cherry-tui")
            .join("package-cache");

        std::fs::create_dir_all(&cache_dir)?;

        Ok(Self { cache_dir })
    }

    pub fn get_cache_path(&self, key: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.json", key))
    }

    pub async fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let path = self.get_cache_path(key);

        if !path.exists() {
            return Ok(None);
        }

        let content = tokio::fs::read_to_string(&path).await?;
        let entry: CacheEntry<T> = serde_json::from_str(&content)?;

        if entry.is_expired() {
            tokio::fs::remove_file(&path).await.ok();
            return Ok(None);
        }

        Ok(Some(entry.data))
    }

    pub async fn set<T: serde::ser::Serialize>(
        &self,
        key: &str,
        data: T,
        ttl_seconds: i64,
    ) -> Result<()> {
        let path = self.get_cache_path(key);
        let entry = CacheEntry::new(data, ttl_seconds);

        let content = serde_json::to_string(&entry)?;
        tokio::fs::write(&path, content).await?;

        Ok(())
    }

    pub async fn get_full_packages(&self) -> Result<Option<Vec<crate::domain::PackageStatus>>> {
        self.get("packages").await
    }

    pub async fn set_full_packages(
        &self,
        packages: Vec<crate::domain::PackageStatus>,
    ) -> Result<()> {
        // Cache for 1 day (86400 seconds)
        self.set("packages", packages, 86400).await
    }

    pub async fn clear(&self) -> Result<()> {
        tokio::fs::remove_dir_all(&self.cache_dir).await?;
        std::fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }
}

impl Default for CacheService {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            cache_dir: PathBuf::from("/tmp/cherry-tui-cache"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_entry_not_expired() {
        let entry = CacheEntry::new("data", 3600);
        assert!(!entry.is_expired());
    }

    #[test]
    fn cache_entry_expired() {
        let entry = CacheEntry {
            data: "data",
            timestamp: Utc::now() - Duration::seconds(100),
            ttl_seconds: 10,
        };
        assert!(entry.is_expired());
    }

    #[test]
    fn cache_entry_zero_ttl_expires_immediately() {
        let entry = CacheEntry {
            data: 42,
            timestamp: Utc::now() - Duration::seconds(1),
            ttl_seconds: 0,
        };
        assert!(entry.is_expired());
    }
}
