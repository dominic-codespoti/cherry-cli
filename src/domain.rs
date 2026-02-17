use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PackageId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageOrigin {
    #[serde(rename = "repo")]
    Repo,
    #[serde(rename = "foreign")]
    Foreign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageManager {
    #[serde(rename = "pacman")]
    Pacman,
    #[serde(rename = "aur")]
    Aur,
}

impl std::fmt::Display for PackageManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackageManager::Pacman => write!(f, "pacman"),
            PackageManager::Aur => write!(f, "aur"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallReason {
    #[serde(rename = "explicit")]
    Explicit,
    #[serde(rename = "dependency")]
    Dependency,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackage {
    pub name: PackageId,
    pub installed_version: String,
    pub origin: PackageOrigin,
    pub repo_name: Option<String>,
    pub install_reason: InstallReason,
    pub install_date: DateTime<Utc>,
    pub depends: Vec<String>,
    pub optdepends: Vec<String>,
    pub provides: Vec<String>,
    pub replaces: Vec<String>,
    pub conflicts: Vec<String>,
    pub size: Option<u64>,
}

impl InstalledPackage {
    pub fn package_manager(&self) -> PackageManager {
        match self.origin {
            PackageOrigin::Repo => PackageManager::Pacman,
            PackageOrigin::Foreign => PackageManager::Aur,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotePackageInfo {
    pub name: PackageId,
    pub latest_version: String,
    pub source: PackageSource,
    pub aur_metadata: Option<AurMetadata>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageSource {
    #[serde(rename = "repo")]
    Repo,
    #[serde(rename = "aur")]
    Aur,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AurMetadata {
    pub maintainer: Option<String>,
    pub votes: u32,
    pub popularity: f64,
    pub out_of_date: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageStatus {
    pub installed: InstalledPackage,
    pub remote: Option<RemotePackageInfo>,
    pub upgradable: bool,
    pub version_delta: Option<VersionDelta>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDelta {
    pub installed: String,
    pub latest: String,
}

impl PackageStatus {
    pub fn has_update(&self) -> bool {
        self.upgradable
    }

    pub fn is_vcs(&self) -> bool {
        self.installed.name.0.ends_with("-git")
            || self.installed.name.0.ends_with("-hg")
            || self.installed.name.0.ends_with("-bzr")
            || self.installed.name.0.ends_with("-svn")
    }

    pub fn is_orphan(&self) -> bool {
        self.notes.iter().any(|n| n.contains("orphan"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_installed(name: &str, origin: PackageOrigin) -> InstalledPackage {
        InstalledPackage {
            name: PackageId(name.to_string()),
            installed_version: "1.0.0".to_string(),
            origin,
            repo_name: None,
            install_reason: InstallReason::Explicit,
            install_date: Utc::now(),
            depends: vec![],
            optdepends: vec![],
            provides: vec![],
            replaces: vec![],
            conflicts: vec![],
            size: None,
        }
    }

    fn make_status(name: &str, notes: Vec<&str>) -> PackageStatus {
        PackageStatus {
            installed: make_installed(name, PackageOrigin::Repo),
            remote: None,
            upgradable: false,
            version_delta: None,
            notes: notes.into_iter().map(String::from).collect(),
        }
    }

    #[test]
    fn package_manager_from_origin() {
        let repo = make_installed("pkg", PackageOrigin::Repo);
        assert_eq!(repo.package_manager(), PackageManager::Pacman);

        let foreign = make_installed("pkg", PackageOrigin::Foreign);
        assert_eq!(foreign.package_manager(), PackageManager::Aur);
    }

    #[test]
    fn package_manager_display() {
        assert_eq!(format!("{}", PackageManager::Pacman), "pacman");
        assert_eq!(format!("{}", PackageManager::Aur), "aur");
    }

    #[test]
    fn is_vcs_detects_suffixes() {
        for suffix in &["-git", "-hg", "-bzr", "-svn"] {
            let name = format!("pkg{}", suffix);
            let status = make_status(&name, vec![]);
            assert!(status.is_vcs(), "{} should be VCS", name);
        }
        let status = make_status("normal-pkg", vec![]);
        assert!(!status.is_vcs());
    }

    #[test]
    fn is_orphan_checks_notes() {
        let orphan = make_status("pkg", vec!["orphan"]);
        assert!(orphan.is_orphan());

        let not_orphan = make_status("pkg", vec!["VCS package"]);
        assert!(!not_orphan.is_orphan());
    }

    #[test]
    fn has_update_matches_upgradable() {
        let mut status = make_status("pkg", vec![]);
        assert!(!status.has_update());
        status.upgradable = true;
        assert!(status.has_update());
    }
}
