use crate::domain::*;
use crate::errors::{PackageError, Result};
use chrono::{TimeZone, Utc};
use std::collections::HashSet;
use tokio::process::Command as TokioCommand;

pub struct PackageInventoryService;

impl PackageInventoryService {
    pub async fn load_installed_packages() -> Result<Vec<InstalledPackage>> {
        // Get list of foreign (AUR) packages
        let foreign_packages = Self::get_foreign_packages().await.unwrap_or_default();

        let output = TokioCommand::new("pacman")
            .args(["-Qi"])
            .output()
            .await
            .map_err(|e| PackageError::LocalLoadError(e.to_string()))?;

        if !output.status.success() {
            return Err(PackageError::LocalLoadError(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        let output_str = String::from_utf8_lossy(&output.stdout);
        let mut packages = Self::parse_pacman_qi_output(&output_str);

        // Mark foreign packages correctly
        for pkg in &mut packages {
            if foreign_packages.contains(&pkg.name.0) {
                pkg.origin = PackageOrigin::Foreign;
            }
        }

        Ok(packages)
    }

    async fn get_foreign_packages() -> Result<HashSet<String>> {
        let output = TokioCommand::new("pacman")
            .args(["-Qm"])
            .output()
            .await
            .map_err(|e| PackageError::LocalLoadError(e.to_string()))?;

        if !output.status.success() {
            return Ok(HashSet::new());
        }

        let output_str = String::from_utf8_lossy(&output.stdout);
        let foreign: HashSet<String> = output_str
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split_whitespace().collect();
                parts.first().map(|s| s.to_string())
            })
            .collect();

        Ok(foreign)
    }

    fn parse_pacman_qi_output(output: &str) -> Vec<InstalledPackage> {
        let mut packages = Vec::new();

        // Packages are separated by blank lines in pacman -Qi output
        for block in output.split("\n\n") {
            let block = block.trim();
            if block.is_empty() {
                continue;
            }

            if let Some(pkg) = Self::parse_package_block(block) {
                packages.push(pkg);
            }
        }

        packages
    }

    fn parse_package_block(block: &str) -> Option<InstalledPackage> {
        // Parse "Key<spaces>: Value" lines, handling continuation lines
        let mut fields: Vec<(String, String)> = Vec::new();

        for line in block.lines() {
            if let Some((key, value)) = Self::parse_field_line(line) {
                fields.push((key, value));
            } else if let Some(last) = fields.last_mut() {
                // Continuation line — append to previous field's value
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    last.1.push('\n');
                    last.1.push_str(trimmed);
                }
            }
        }

        let get = |key: &str| -> Option<String> {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        };

        let name = get("Name")?;
        let version = get("Version").unwrap_or_default();

        let repo_name = get("Repository").and_then(|r| {
            if r == "None" || r.is_empty() {
                None
            } else {
                Some(r)
            }
        });

        let install_reason = match get("Install Reason").as_deref() {
            Some(s) if s.contains("Explicitly") => InstallReason::Explicit,
            _ => InstallReason::Dependency,
        };

        let install_date = get("Install Date")
            .and_then(|d| Self::parse_install_date(&d))
            .unwrap_or_else(Utc::now);

        let size = get("Installed Size").and_then(|s| Self::parse_size(&s));

        let depends = Self::parse_space_list(&get("Depends On").unwrap_or_default());
        let provides = Self::parse_space_list(&get("Provides").unwrap_or_default());
        let replaces = Self::parse_space_list(&get("Replaces").unwrap_or_default());
        let conflicts = Self::parse_space_list(&get("Conflicts With").unwrap_or_default());
        let optdepends = Self::parse_optdepends(&get("Optional Deps").unwrap_or_default());

        Some(InstalledPackage {
            name: PackageId(name),
            installed_version: version,
            origin: PackageOrigin::Repo, // Will be updated by caller
            repo_name,
            install_reason,
            install_date,
            depends,
            optdepends,
            provides,
            replaces,
            conflicts,
            size,
        })
    }

    fn parse_field_line(line: &str) -> Option<(String, String)> {
        // pacman -Qi fields: "Key<spaces>: Value"
        // Continuation lines start with whitespace — skip those here.
        if line.starts_with(' ') || line.starts_with('\t') {
            return None;
        }
        let idx = line.find(" : ")?;
        let key = line[..idx].trim().to_string();
        let value = line[idx + 3..].trim().to_string();
        if key.is_empty() {
            return None;
        }
        Some((key, value))
    }

    fn parse_install_date(date_str: &str) -> Option<chrono::DateTime<Utc>> {
        let formats = [
            "%a %d %b %Y %I:%M:%S %p %Z",
            "%a %d %b %Y %H:%M:%S %Z",
            "%Y-%m-%dT%H:%M:%S%z",
            "%a %b %d %H:%M:%S %Y",
            "%a %d %b %Y %I:%M:%S %p",
            "%a %d %b %Y %H:%M:%S",
        ];

        for fmt in &formats {
            if let Ok(dt) = chrono::DateTime::parse_from_str(date_str.trim(), fmt) {
                return Some(dt.with_timezone(&Utc));
            }
        }

        // Try NaiveDateTime and assume UTC
        let naive_formats = [
            "%a %d %b %Y %I:%M:%S %p %Z",
            "%a %d %b %Y %H:%M:%S %Z",
            "%a %d %b %Y %I:%M:%S %p",
            "%a %d %b %Y %H:%M:%S",
        ];
        for fmt in &naive_formats {
            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(date_str.trim(), fmt) {
                return Some(Utc.from_utc_datetime(&naive));
            }
        }

        if let Ok(secs) = date_str.trim().parse::<i64>() {
            return Utc.timestamp_opt(secs, 0).single();
        }

        None
    }

    fn parse_size(size_str: &str) -> Option<u64> {
        let size_str = size_str.trim();
        if size_str == "None" || size_str.is_empty() {
            return None;
        }

        let parts: Vec<&str> = size_str.split_whitespace().collect();
        if parts.is_empty() {
            return None;
        }

        let number: f64 = parts[0].parse().ok()?;
        let unit = parts.get(1).copied().unwrap_or("B");

        let bytes = match unit {
            "B" => number,
            "KiB" => number * 1024.0,
            "MiB" => number * 1024.0 * 1024.0,
            "GiB" => number * 1024.0 * 1024.0 * 1024.0,
            "TiB" => number * 1024.0 * 1024.0 * 1024.0 * 1024.0,
            "kB" => number * 1000.0,
            "MB" => number * 1_000_000.0,
            "GB" => number * 1_000_000_000.0,
            _ => number,
        };

        Some(bytes as u64)
    }

    fn parse_space_list(value: &str) -> Vec<String> {
        let trimmed = value.trim();
        if trimmed == "None" || trimmed.is_empty() {
            return Vec::new();
        }
        trimmed.split_whitespace().map(|s| s.to_string()).collect()
    }

    fn parse_optdepends(value: &str) -> Vec<String> {
        let trimmed = value.trim();
        if trimmed == "None" || trimmed.is_empty() {
            return Vec::new();
        }
        // Optional deps can span multiple lines (joined with \n in our parsing).
        trimmed
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && l != "None")
            .collect()
    }

    pub async fn get_orphan_packages(_packages: &[InstalledPackage]) -> Result<Vec<PackageId>> {
        let output = TokioCommand::new("pacman")
            .args(["-Qtdq"])
            .output()
            .await
            .map_err(|e| PackageError::LocalLoadError(e.to_string()))?;

        let output_str = String::from_utf8_lossy(&output.stdout);
        let orphans: Vec<PackageId> = output_str
            .lines()
            .map(|line| PackageId(line.trim().to_string()))
            .collect();

        Ok(orphans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_field_line_basic() {
        let result = PackageInventoryService::parse_field_line("Name            : linux");
        assert_eq!(result, Some(("Name".to_string(), "linux".to_string())));
    }

    #[test]
    fn parse_field_line_ignores_continuation() {
        let result =
            PackageInventoryService::parse_field_line("                  some continuation");
        assert_eq!(result, None);
    }

    #[test]
    fn parse_size_bytes() {
        assert_eq!(PackageInventoryService::parse_size("1024 B"), Some(1024));
    }

    #[test]
    fn parse_size_kib() {
        assert_eq!(PackageInventoryService::parse_size("2.0 KiB"), Some(2048));
    }

    #[test]
    fn parse_size_mib() {
        assert_eq!(
            PackageInventoryService::parse_size("1.0 MiB"),
            Some(1048576)
        );
    }

    #[test]
    fn parse_size_none() {
        assert_eq!(PackageInventoryService::parse_size("None"), None);
        assert_eq!(PackageInventoryService::parse_size(""), None);
    }

    #[test]
    fn parse_space_list_basic() {
        let result = PackageInventoryService::parse_space_list("glibc gcc-libs zlib");
        assert_eq!(result, vec!["glibc", "gcc-libs", "zlib"]);
    }

    #[test]
    fn parse_space_list_none() {
        assert!(PackageInventoryService::parse_space_list("None").is_empty());
        assert!(PackageInventoryService::parse_space_list("").is_empty());
    }

    #[test]
    fn parse_pacman_qi_output_single_package() {
        let output = r#"Name            : coreutils
Version         : 9.4-1
Repository      : core
Install Reason  : Explicitly installed
Install Date    : Mon 01 Jan 2024 12:00:00 AM UTC
Installed Size  : 17.5 MiB
Depends On      : glibc
Optional Deps   : None
Provides        : None
Replaces        : None
Conflicts With  : None"#;

        let packages = PackageInventoryService::parse_pacman_qi_output(output);
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name.0, "coreutils");
        assert_eq!(packages[0].installed_version, "9.4-1");
        assert_eq!(packages[0].install_reason, InstallReason::Explicit);
    }

    #[test]
    fn parse_pacman_qi_output_multiple_packages() {
        let output = "Name            : pkg-a\nVersion         : 1.0\nInstall Reason  : Explicitly installed\nInstall Date    : Mon 01 Jan 2024 12:00:00 AM UTC\nInstalled Size  : 1.0 MiB\nDepends On      : None\nOptional Deps   : None\nProvides        : None\nReplaces        : None\nConflicts With  : None\n\nName            : pkg-b\nVersion         : 2.0\nInstall Reason  : Installed as a dependency\nInstall Date    : Mon 01 Jan 2024 12:00:00 AM UTC\nInstalled Size  : 2.0 MiB\nDepends On      : None\nOptional Deps   : None\nProvides        : None\nReplaces        : None\nConflicts With  : None";

        let packages = PackageInventoryService::parse_pacman_qi_output(output);
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[0].name.0, "pkg-a");
        assert_eq!(packages[1].name.0, "pkg-b");
        assert_eq!(packages[1].install_reason, InstallReason::Dependency);
    }
}
