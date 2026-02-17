use crate::domain::*;
use crate::errors::Result;
use std::collections::{HashMap, HashSet};

pub struct RepoMetadataService;

impl RepoMetadataService {
    pub async fn get_repo_latest_versions(
        packages: &[InstalledPackage],
    ) -> Result<HashMap<PackageId, RemotePackageInfo>> {
        let repo_names: HashSet<&str> = packages
            .iter()
            .filter(|p| p.origin == PackageOrigin::Repo)
            .map(|p| p.name.0.as_str())
            .collect();

        if repo_names.is_empty() {
            return Ok(HashMap::new());
        }

        let output = tokio::process::Command::new("pacman")
            .arg("-Si")
            .output()
            .await
            .map_err(|e| crate::errors::PackageError::RepoError(e.to_string()))?;

        if !output.status.success() {
            return Err(crate::errors::PackageError::RepoError(
                "pacman -Si failed".to_string(),
            ));
        }

        let output_str = String::from_utf8_lossy(&output.stdout);
        let all_packages = Self::parse_repo_output(&output_str);

        let mut results = HashMap::new();
        for (name, version) in all_packages {
            if repo_names.contains(name.as_str()) {
                let pkg_id = PackageId(name);
                results.insert(
                    pkg_id.clone(),
                    RemotePackageInfo {
                        name: pkg_id,
                        latest_version: version,
                        source: PackageSource::Repo,
                        aur_metadata: None,
                    },
                );
            }
        }

        Ok(results)
    }

    fn parse_repo_output(output: &str) -> Vec<(String, String)> {
        let mut results = Vec::new();

        for block in output.split("\n\n") {
            let mut name = None;
            let mut version = None;

            for line in block.lines() {
                if let Some(val) = line.strip_prefix("Name") {
                    name = val
                        .trim_start()
                        .strip_prefix(':')
                        .map(|s| s.trim().to_string());
                } else if let Some(val) = line.strip_prefix("Version") {
                    version = val
                        .trim_start()
                        .strip_prefix(':')
                        .map(|s| s.trim().to_string());
                }
            }

            if let (Some(n), Some(v)) = (name, version) {
                results.push((n, v));
            }
        }

        results
    }
}
