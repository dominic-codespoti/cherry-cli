use crate::cache::CacheService;
use crate::domain::*;
use crate::errors::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAurPackage {
    pub info: RemotePackageInfo,
}

pub struct SmartAurService {
    cache: CacheService,
    client: reqwest::Client,
}

impl SmartAurService {
    pub fn new(cache: CacheService) -> Self {
        Self {
            cache,
            client: reqwest::Client::new(),
        }
    }

    pub async fn get_aur_packages_smart(
        &self,
        packages: &[InstalledPackage],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        let foreign_packages: Vec<&InstalledPackage> = packages
            .iter()
            .filter(|p| p.origin == PackageOrigin::Foreign)
            .collect();

        if foreign_packages.is_empty() {
            return Ok(HashMap::new());
        }

        let mut results = HashMap::new();
        let mut remaining = foreign_packages.clone();

        // FIRST: Always try yay/paru as they have the most accurate data
        // They compare against what they have cached locally
        if let Ok(helper_results) = self.query_all_helpers(&remaining).await {
            for (name, info) in &helper_results {
                results.insert(name.clone(), info.clone());
            }
            // Remove packages we found from remaining list
            remaining.retain(|pkg| !helper_results.contains_key(&pkg.name));
        }

        // SECOND: For packages not found in yay/paru, check our local app cache
        let mut to_query = Vec::new();
        for pkg in remaining {
            if let Ok(Some(cached)) = self.get_cached_aur(&pkg.name).await {
                results.insert(pkg.name.clone(), cached);
            } else {
                to_query.push(pkg);
            }
        }

        // THIRD: Query remaining packages from official AUR API
        if !to_query.is_empty() {
            let batch_results = self.query_aur_parallel(&to_query).await?;
            for (name, info) in batch_results {
                // Cache the result (1 hour TTL)
                if let Err(e) = self.cache_aur(&name, &info, 3600).await {
                    tracing::warn!("Failed to cache AUR package {}: {}", name.0, e);
                }
                results.insert(name, info);
            }
        }

        Ok(results)
    }

    async fn query_all_helpers(
        &self,
        packages: &[&InstalledPackage],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        let mut results = HashMap::new();

        // Try paru first (preferred), then yay
        for helper in &["paru", "yay"] {
            if Self::query_helper_exists(helper).await {
                if let Ok(helper_results) = self.query_helper(helper, packages).await {
                    results.extend(helper_results);
                    // Return immediately if we got results from first helper
                    return Ok(results);
                }
            }
        }

        Ok(results)
    }

    async fn query_helper_exists(helper: &str) -> bool {
        tokio::process::Command::new("which")
            .arg(helper)
            .output()
            .await
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    async fn query_helper(
        &self,
        helper: &str,
        packages: &[&InstalledPackage],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        let mut results = HashMap::new();

        let names: Vec<&str> = packages.iter().map(|p| p.name.0.as_str()).collect();

        let output = tokio::process::Command::new(helper)
            .arg("-Si")
            .args(&names)
            .output()
            .await;

        if let Ok(output) = output {
            if output.status.success() {
                let output_str = String::from_utf8_lossy(&output.stdout);
                for (name, version) in Self::parse_helper_output(&output_str) {
                    let pkg_id = PackageId(name);
                    results.insert(
                        pkg_id.clone(),
                        RemotePackageInfo {
                            name: pkg_id,
                            latest_version: version,
                            source: PackageSource::Aur,
                            aur_metadata: None,
                        },
                    );
                }
            }
        }

        Ok(results)
    }

    fn parse_helper_output(output: &str) -> Vec<(String, String)> {
        let mut results = Vec::new();
        let mut current_name: Option<String> = None;
        let mut current_version: Option<String> = None;

        for line in output.lines() {
            if line.starts_with("Name") {
                if let Some(val) = line.split(':').nth(1) {
                    current_name = Some(val.trim().to_string());
                }
            } else if line.starts_with("Version") {
                if let Some(val) = line.split(':').nth(1) {
                    current_version = Some(val.trim().to_string());
                }
            } else if line.trim().is_empty() {
                if let (Some(name), Some(version)) = (current_name.take(), current_version.take()) {
                    results.push((name, version));
                }
            }
        }
        // Handle last block without trailing blank line
        if let (Some(name), Some(version)) = (current_name, current_version) {
            results.push((name, version));
        }

        results
    }

    async fn get_cached_aur(&self, pkg_id: &PackageId) -> Result<Option<RemotePackageInfo>> {
        let cache_key = format!("aur_pkg_{}", pkg_id.0);
        let cached: Option<CachedAurPackage> = self.cache.get(&cache_key).await?;
        Ok(cached.map(|c| c.info))
    }

    async fn cache_aur(
        &self,
        pkg_id: &PackageId,
        info: &RemotePackageInfo,
        ttl: i64,
    ) -> Result<()> {
        let cache_key = format!("aur_pkg_{}", pkg_id.0);
        self.cache
            .set(&cache_key, CachedAurPackage { info: info.clone() }, ttl)
            .await
    }

    async fn query_aur_parallel(
        &self,
        packages: &[&InstalledPackage],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        let chunks: Vec<Vec<String>> = packages
            .chunks(100)
            .map(|chunk| chunk.iter().map(|p| p.name.0.clone()).collect())
            .collect();

        let client = Arc::new(self.client.clone());
        let mut join_set = tokio::task::JoinSet::new();

        for names in chunks {
            let client = Arc::clone(&client);
            join_set.spawn(async move { Self::batch_query_aur_with_client(&client, &names).await });
        }

        let mut results = HashMap::new();
        while let Some(res) = join_set.join_next().await {
            match res {
                Ok(Ok(batch)) => results.extend(batch),
                Ok(Err(e)) => tracing::warn!("AUR batch query failed: {}", e),
                Err(e) => tracing::warn!("AUR batch task panicked: {}", e),
            }
        }

        Ok(results)
    }

    async fn batch_query_aur_with_client(
        client: &reqwest::Client,
        package_names: &[String],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        #[derive(Debug, serde::Deserialize)]
        struct AurRpcResponse {
            #[serde(default)]
            results: Vec<AurPackageResponse>,
        }

        #[derive(Debug, serde::Deserialize)]
        struct AurPackageResponse {
            #[serde(rename = "Name")]
            name: String,
            #[serde(rename = "Version")]
            version: String,
            #[serde(rename = "Maintainer")]
            maintainer: Option<String>,
            #[serde(rename = "NumVotes")]
            num_votes: u32,
            #[serde(rename = "Popularity")]
            popularity: f64,
            #[serde(rename = "OutOfDate")]
            out_of_date: Option<u64>,
        }

        if package_names.is_empty() {
            return Ok(HashMap::new());
        }

        let args = package_names.join("&arg[]=");
        let url = format!("https://aur.archlinux.org/rpc/v5/info?arg[]={}", args);

        let response = client
            .get(&url)
            .send()
            .await
            .map_err(|e| crate::errors::PackageError::AurError(e.to_string()))?;

        let aur_response: AurRpcResponse = response
            .json()
            .await
            .map_err(|e| crate::errors::PackageError::AurError(e.to_string()))?;

        let results = aur_response
            .results
            .into_iter()
            .map(|pkg| {
                (
                    PackageId(pkg.name.clone()),
                    RemotePackageInfo {
                        name: PackageId(pkg.name),
                        latest_version: pkg.version,
                        source: PackageSource::Aur,
                        aur_metadata: Some(AurMetadata {
                            maintainer: pkg.maintainer,
                            votes: pkg.num_votes,
                            popularity: pkg.popularity,
                            out_of_date: pkg.out_of_date,
                        }),
                    },
                )
            })
            .collect();

        Ok(results)
    }
}
