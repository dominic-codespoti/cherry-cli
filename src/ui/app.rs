use super::state::{AppState, FilterType};
use crate::cache::CacheService;
use crate::errors::Result;
use crate::services::{
    PackageInventoryService, RepoMetadataService, SmartAurService, StatusResolver,
};
use std::sync::{Arc, Mutex};

pub struct App {
    pub state: AppState,
    cache: CacheService,
    /// Shared slot for background refresh to deliver fresh package data
    pending_refresh: Arc<Mutex<Option<Vec<crate::domain::PackageStatus>>>>,
}

impl App {
    pub fn new() -> Result<Self> {
        Ok(Self {
            state: AppState::new(),
            cache: CacheService::new()?,
            pending_refresh: Arc::new(Mutex::new(None)),
        })
    }

    pub async fn load_packages(&mut self) -> Result<()> {
        self.state.loading = true;
        self.state.error_message = None;

        // Try to load from cache first (Approach 2)
        if let Ok(Some(cached_packages)) = self.cache.get_full_packages().await {
            // Show cached immediately, but indicate background refresh
            self.state.set_packages(cached_packages);
            self.state.loading = true;
            self.state.loading_stage = crate::ui::state::LoadingStage::LoadingRemote;
            self.state.refreshing_in_background = true;

            // Always spawn background refresh to keep data current
            let cache = self.cache.clone();
            let pending = self.pending_refresh.clone();
            tokio::spawn(async move {
                if let Ok(fresh_packages) = Self::perform_fresh_load().await {
                    let _ = cache.set_full_packages(fresh_packages.clone()).await;
                    // Deliver fresh data to UI via shared slot
                    if let Ok(mut slot) = pending.lock() {
                        *slot = Some(fresh_packages);
                    }
                }
            });

            return Ok(());
        }

        // If not cached or cache expired, do full load
        match self.perform_load().await {
            Ok(packages) => {
                self.state.set_packages(packages.clone());
                self.state.loading = false;
                self.state.loading_stage = crate::ui::state::LoadingStage::NotLoading;

                // Cache the result for next run
                let cache = self.cache.clone();
                tokio::spawn(async move {
                    let _ = cache.set_full_packages(packages).await;
                });

                Ok(())
            }
            Err(e) => {
                self.state.error_message = Some(e.to_string());
                self.state.loading = false;
                self.state.loading_stage = crate::ui::state::LoadingStage::NotLoading;
                Err(e)
            }
        }
    }

    async fn perform_fresh_load() -> Result<Vec<crate::domain::PackageStatus>> {
        let installed = PackageInventoryService::load_installed_packages().await?;

        let cache = CacheService::new()?;
        let smart_aur = SmartAurService::new(cache);

        let (repo_info, aur_info, orphan_ids) = tokio::join!(
            RepoMetadataService::get_repo_latest_versions(&installed),
            smart_aur.get_aur_packages_smart(&installed),
            PackageInventoryService::get_orphan_packages(&installed)
        );

        let repo_info = repo_info?;
        let aur_info = aur_info?;
        let orphan_ids = orphan_ids.unwrap_or_default();

        let statuses = StatusResolver::resolve(&installed, &repo_info, &aur_info, &orphan_ids);
        Ok(statuses)
    }

    async fn perform_load(&mut self) -> Result<Vec<crate::domain::PackageStatus>> {
        self.state.loading_stage = crate::ui::state::LoadingStage::LoadingInstalled;
        let installed = PackageInventoryService::load_installed_packages().await?;

        self.state.loading_stage = crate::ui::state::LoadingStage::LoadingRemote;
        let smart_aur = SmartAurService::new(self.cache.clone());

        // Run repo and AUR queries in parallel for speed
        let (repo_info, aur_info, orphan_ids) = tokio::join!(
            RepoMetadataService::get_repo_latest_versions(&installed),
            smart_aur.get_aur_packages_smart(&installed),
            PackageInventoryService::get_orphan_packages(&installed)
        );

        let repo_info = repo_info?;
        let aur_info = aur_info?;
        let orphan_ids = orphan_ids.unwrap_or_default();

        self.state.loading_stage = crate::ui::state::LoadingStage::Merging;
        let statuses = StatusResolver::resolve(&installed, &repo_info, &aur_info, &orphan_ids);

        Ok(statuses)
    }

    pub fn cycle_filter(&mut self) {
        let next_filter = match self.state.filter {
            FilterType::All => FilterType::Upgradable,
            FilterType::Upgradable => FilterType::RepoOnly,
            FilterType::RepoOnly => FilterType::AurOnly,
            FilterType::AurOnly => FilterType::Orphans,
            FilterType::Orphans => FilterType::VcsOnly,
            FilterType::VcsOnly => FilterType::All,
        };
        self.state.set_filter(next_filter);
    }

    pub fn toggle_upgradable_filter(&mut self) {
        // Toggle between Upgradable and All filters
        let next_filter = match self.state.filter {
            FilterType::Upgradable => FilterType::All,
            _ => FilterType::Upgradable,
        };
        self.state.set_filter(next_filter);
    }

    /// Force a fresh reload, bypassing cache. Use after package upgrades.
    /// Non-blocking: spawns a background task so the UI keeps drawing.
    pub async fn force_reload_packages(&mut self) -> Result<()> {
        // Invalidate cache so stale data is never served
        let _ = self.cache.clear().await;

        self.state.loading = true;
        self.state.refreshing_in_background = true;
        self.state.error_message = None;

        let cache = self.cache.clone();
        let pending = self.pending_refresh.clone();
        tokio::spawn(async move {
            if let Ok(fresh_packages) = Self::perform_fresh_load().await {
                let _ = cache.set_full_packages(fresh_packages.clone()).await;
                if let Ok(mut slot) = pending.lock() {
                    *slot = Some(fresh_packages);
                }
            }
        });

        Ok(())
    }

    /// Check if a background refresh has delivered fresh data and apply it.
    /// Call this once per frame in the main loop.
    pub fn check_background_refresh(&mut self) {
        if let Ok(mut slot) = self.pending_refresh.try_lock() {
            if let Some(packages) = slot.take() {
                self.state.set_packages(packages);
                self.state.loading = false;
                self.state.loading_stage = crate::ui::state::LoadingStage::NotLoading;
                self.state.refreshing_in_background = false;
            }
        }
    }

    pub fn toggle_sort_reverse(&mut self) {
        self.state.reverse_sort = !self.state.reverse_sort;
        self.state.apply_filters();
    }

    pub async fn clear_cache(&mut self) -> Result<()> {
        self.cache.clear().await
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new().unwrap_or_else(|_| Self {
            state: AppState::new(),
            cache: CacheService::default(),
            pending_refresh: Arc::new(Mutex::new(None)),
        })
    }
}
