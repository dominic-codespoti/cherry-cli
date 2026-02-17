use crate::domain::*;
use std::collections::HashMap;
use std::process::Command;

pub struct StatusResolver;

impl StatusResolver {
    pub fn resolve(
        installed: &[InstalledPackage],
        repo_info: &HashMap<PackageId, RemotePackageInfo>,
        aur_info: &HashMap<PackageId, RemotePackageInfo>,
        orphan_ids: &[PackageId],
    ) -> Vec<PackageStatus> {
        installed
            .iter()
            .map(|pkg| {
                let remote = match pkg.origin {
                    PackageOrigin::Repo => repo_info.get(&pkg.name).cloned(),
                    PackageOrigin::Foreign => aur_info.get(&pkg.name).cloned(),
                };

                let (upgradable, version_delta, mut notes) = Self::compute_status(pkg, &remote);

                if orphan_ids.iter().any(|id| id.0 == pkg.name.0) {
                    notes.push("orphan".to_string());
                }

                PackageStatus {
                    installed: pkg.clone(),
                    remote,
                    upgradable,
                    version_delta,
                    notes,
                }
            })
            .collect()
    }

    fn compute_status(
        installed: &InstalledPackage,
        remote: &Option<RemotePackageInfo>,
    ) -> (bool, Option<VersionDelta>, Vec<String>) {
        let mut notes = Vec::new();
        let mut upgradable = false;
        let mut version_delta = None;

        if let Some(remote_info) = remote {
            let installed_ver = &installed.installed_version;
            let remote_ver = &remote_info.latest_version;

            if Self::is_upgradable(installed_ver, remote_ver) {
                upgradable = true;
                version_delta = Some(VersionDelta {
                    installed: installed_ver.clone(),
                    latest: remote_ver.clone(),
                });
            }

            if let Some(aur_meta) = &remote_info.aur_metadata {
                if aur_meta.out_of_date.is_some() {
                    notes.push("AUR: out of date".to_string());
                }
            }
        } else if installed.origin == PackageOrigin::Foreign {
            notes.push("AUR: not found in AUR".to_string());
        }

        if installed.name.0.ends_with("-git")
            || installed.name.0.ends_with("-hg")
            || installed.name.0.ends_with("-bzr")
            || installed.name.0.ends_with("-svn")
        {
            notes.push("VCS package".to_string());
        }

        (upgradable, version_delta, notes)
    }

    fn is_upgradable(installed: &str, latest: &str) -> bool {
        let installed = installed.trim();
        let latest = latest.trim();

        if installed == "unknown" || latest == "unknown" {
            return false;
        }

        match Command::new("vercmp").args([installed, latest]).output() {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).trim() == "-1"
            }
            _ => installed != latest && installed < latest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_pkg(name: &str, version: &str, origin: PackageOrigin) -> InstalledPackage {
        InstalledPackage {
            name: PackageId(name.to_string()),
            installed_version: version.to_string(),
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

    fn make_remote(name: &str, version: &str, source: PackageSource) -> RemotePackageInfo {
        RemotePackageInfo {
            name: PackageId(name.to_string()),
            latest_version: version.to_string(),
            source,
            aur_metadata: None,
        }
    }

    #[test]
    fn resolve_marks_upgradable_when_newer() {
        let installed = vec![make_pkg("foo", "1.0", PackageOrigin::Repo)];
        let mut repo = HashMap::new();
        repo.insert(
            PackageId("foo".to_string()),
            make_remote("foo", "2.0", PackageSource::Repo),
        );
        let aur = HashMap::new();
        let orphans = vec![];

        let statuses = StatusResolver::resolve(&installed, &repo, &aur, &orphans);
        assert_eq!(statuses.len(), 1);
        assert!(statuses[0].upgradable);
        assert!(statuses[0].version_delta.is_some());
    }

    #[test]
    fn resolve_not_upgradable_when_same_version() {
        let installed = vec![make_pkg("foo", "1.0", PackageOrigin::Repo)];
        let mut repo = HashMap::new();
        repo.insert(
            PackageId("foo".to_string()),
            make_remote("foo", "1.0", PackageSource::Repo),
        );
        let statuses = StatusResolver::resolve(&installed, &repo, &HashMap::new(), &[]);
        assert!(!statuses[0].upgradable);
    }

    #[test]
    fn resolve_marks_orphan() {
        let installed = vec![make_pkg("bar", "1.0", PackageOrigin::Repo)];
        let orphans = vec![PackageId("bar".to_string())];
        let statuses =
            StatusResolver::resolve(&installed, &HashMap::new(), &HashMap::new(), &orphans);
        assert!(statuses[0].is_orphan());
    }

    #[test]
    fn resolve_vcs_note() {
        let installed = vec![make_pkg("thing-git", "r100", PackageOrigin::Foreign)];
        let statuses = StatusResolver::resolve(&installed, &HashMap::new(), &HashMap::new(), &[]);
        assert!(statuses[0].is_vcs());
        assert!(statuses[0].notes.iter().any(|n| n.contains("VCS")));
    }

    #[test]
    fn resolve_foreign_not_in_aur_gets_note() {
        let installed = vec![make_pkg("custom", "1.0", PackageOrigin::Foreign)];
        let statuses = StatusResolver::resolve(&installed, &HashMap::new(), &HashMap::new(), &[]);
        assert!(statuses[0]
            .notes
            .iter()
            .any(|n| n.contains("not found in AUR")));
    }

    #[test]
    fn unknown_version_not_upgradable() {
        assert!(!StatusResolver::is_upgradable("unknown", "1.0"));
        assert!(!StatusResolver::is_upgradable("1.0", "unknown"));
    }
}
