use crate::domain::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Origin,
    Installed,
    Latest,
    Upgradable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    All,
    Upgradable,
    RepoOnly,
    AurOnly,
    Orphans,
    VcsOnly,
}

#[derive(Debug)]
pub struct AppState {
    pub packages: Vec<PackageStatus>,
    pub filtered_packages: Vec<usize>,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub visible_height: usize,
    pub filter: FilterType,
    pub sort_column: SortColumn,
    pub reverse_sort: bool,
    pub loading: bool,
    pub loading_stage: LoadingStage,
    pub search_query: String,
    pub details_pane_open: bool,
    pub error_message: Option<String>,
    pub packages_loading_count: usize, // For progressive loading
    pub search_active: bool,
    pub search_input: String,
    pub refreshing_in_background: bool, // Shows "Checking for updates..." indicator
    pub message_frame_counter: usize,   // Frame counter when message was set
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingStage {
    NotLoading,
    LoadingInstalled,
    LoadingRemote,
    Merging,
}

impl LoadingStage {
    pub fn spinner_frame(&self, frame: usize) -> &'static str {
        let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let frame = frames[frame % frames.len()];
        match self {
            LoadingStage::NotLoading => " ",
            LoadingStage::LoadingInstalled => frame,
            LoadingStage::LoadingRemote => frame,
            LoadingStage::Merging => frame,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            LoadingStage::NotLoading => "",
            LoadingStage::LoadingInstalled => "Loading installed packages...",
            LoadingStage::LoadingRemote => "Fetching latest versions from repos & AUR...",
            LoadingStage::Merging => "Merging package data...",
        }
    }
}

impl AppState {
    pub fn new() -> Self {
        Self {
            packages: Vec::new(),
            filtered_packages: Vec::new(),
            selected_index: 0,
            scroll_offset: 0,
            visible_height: 20,
            filter: FilterType::All,
            sort_column: SortColumn::Name,
            reverse_sort: false,
            loading: false,
            loading_stage: LoadingStage::NotLoading,
            search_query: String::new(),
            details_pane_open: false,
            error_message: None,
            packages_loading_count: 0,
            search_active: false,
            search_input: String::new(),
            refreshing_in_background: false,
            message_frame_counter: 0,
        }
    }

    pub fn set_visible_height(&mut self, h: usize) {
        self.visible_height = h;
    }

    pub fn add_package(&mut self, pkg: PackageStatus) {
        self.packages.push(pkg);
        self.packages_loading_count = self.packages.len();
        self.apply_filters();
    }

    pub fn add_packages(&mut self, pkgs: Vec<PackageStatus>) {
        self.packages.extend(pkgs);
        self.packages_loading_count = self.packages.len();
        self.apply_filters();
    }

    pub fn set_packages(&mut self, packages: Vec<PackageStatus>) {
        self.packages = packages;
        self.apply_filters();
    }

    pub fn apply_filters(&mut self) {
        self.filtered_packages = self
            .packages
            .iter()
            .enumerate()
            .filter(|(_, pkg)| self.matches_filter(pkg) && self.matches_search(pkg))
            .map(|(idx, _)| idx)
            .collect();

        self.sort_packages();

        if self.selected_index >= self.filtered_packages.len() {
            self.selected_index = self.filtered_packages.len().saturating_sub(1);
        }

        self.scroll_offset = 0;
    }

    fn matches_filter(&self, pkg: &PackageStatus) -> bool {
        match self.filter {
            FilterType::All => true,
            FilterType::Upgradable => pkg.upgradable,
            FilterType::RepoOnly => pkg.installed.origin == PackageOrigin::Repo,
            FilterType::AurOnly => pkg.installed.origin == PackageOrigin::Foreign,
            FilterType::Orphans => pkg.is_orphan(),
            FilterType::VcsOnly => pkg.is_vcs(),
        }
    }

    fn matches_search(&self, pkg: &PackageStatus) -> bool {
        if self.search_query.is_empty() {
            return true;
        }
        pkg.installed
            .name
            .0
            .to_lowercase()
            .contains(&self.search_query.to_lowercase())
    }

    fn sort_packages(&mut self) {
        let packages = &self.packages;
        self.filtered_packages.sort_by(|&a, &b| {
            let pkg_a = &packages[a];
            let pkg_b = &packages[b];

            let cmp = match self.sort_column {
                SortColumn::Name => pkg_a.installed.name.0.cmp(&pkg_b.installed.name.0),
                SortColumn::Origin => format!("{:?}", pkg_a.installed.origin)
                    .cmp(&format!("{:?}", pkg_b.installed.origin)),
                SortColumn::Installed => pkg_a
                    .installed
                    .installed_version
                    .cmp(&pkg_b.installed.installed_version),
                SortColumn::Latest => {
                    let a_ver = pkg_a.remote.as_ref().map(|r| &r.latest_version);
                    let b_ver = pkg_b.remote.as_ref().map(|r| &r.latest_version);
                    a_ver.cmp(&b_ver)
                }
                SortColumn::Upgradable => pkg_b.upgradable.cmp(&pkg_a.upgradable),
            };

            if self.reverse_sort {
                cmp.reverse()
            } else {
                cmp
            }
        });
    }

    pub fn selected_package(&self) -> Option<&PackageStatus> {
        self.filtered_packages
            .get(self.selected_index)
            .and_then(|&idx| self.packages.get(idx))
    }

    pub fn move_selection_up(&mut self) {
        if self.selected_index > 0 {
            self.selected_index -= 1;
        }
        self.update_scroll_offset();
    }

    pub fn move_selection_down(&mut self) {
        if self.selected_index < self.filtered_packages.len().saturating_sub(1) {
            self.selected_index += 1;
        }
        self.update_scroll_offset();
    }

    pub fn page_up(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(self.visible_height);
        self.update_scroll_offset();
    }

    pub fn page_down(&mut self) {
        let max = self.filtered_packages.len().saturating_sub(1);
        self.selected_index = (self.selected_index + self.visible_height).min(max);
        self.update_scroll_offset();
    }

    pub fn go_to_top(&mut self) {
        self.selected_index = 0;
        self.update_scroll_offset();
    }

    pub fn go_to_bottom(&mut self) {
        self.selected_index = self.filtered_packages.len().saturating_sub(1);
        self.update_scroll_offset();
    }

    fn update_scroll_offset(&mut self) {
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        } else if self.selected_index >= self.scroll_offset + self.visible_height {
            self.scroll_offset = self.selected_index.saturating_sub(self.visible_height - 1);
        }
    }

    pub fn update_search(&mut self, query: String) {
        self.search_query = query;
        // Only refilter and sort if search is being applied/cleared
        // This avoids redundant work during live typing
        self.apply_filters();
    }

    pub fn update_search_live(&mut self, query: String) {
        self.search_query = query;
        let query_lower = self.search_query.to_lowercase();

        if self.search_query.is_empty() {
            self.filtered_packages = self
                .packages
                .iter()
                .enumerate()
                .filter(|(_, pkg)| self.matches_filter(pkg))
                .map(|(idx, _)| idx)
                .collect();
        } else {
            self.filtered_packages = self
                .packages
                .iter()
                .enumerate()
                .filter(|(_, pkg)| {
                    self.matches_filter(pkg)
                        && pkg.installed.name.0.to_lowercase().contains(&query_lower)
                })
                .map(|(idx, _)| idx)
                .collect();
        }
        if self.selected_index >= self.filtered_packages.len() {
            self.selected_index = self.filtered_packages.len().saturating_sub(1);
        }
        self.scroll_offset = 0;
    }

    pub fn set_filter(&mut self, filter: FilterType) {
        self.filter = filter;
        self.selected_index = 0;
        self.apply_filters();
    }

    pub fn set_message(&mut self, msg: String, frame: u64) {
        self.error_message = Some(msg);
        self.message_frame_counter = frame as usize;
    }

    pub fn maybe_clear_message(&mut self, current_frame: u64) {
        if self.error_message.is_some() {
            // Clear message after 5 seconds (assuming ~10 FPS = 50 frames)
            if current_frame as usize > self.message_frame_counter + 50 {
                self.error_message = None;
            }
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_status(name: &str, origin: PackageOrigin, upgradable: bool) -> PackageStatus {
        PackageStatus {
            installed: InstalledPackage {
                name: PackageId(name.to_string()),
                installed_version: "1.0".to_string(),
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
            },
            remote: None,
            upgradable,
            version_delta: None,
            notes: vec![],
        }
    }

    fn sample_state() -> AppState {
        let mut state = AppState::new();
        state.set_packages(vec![
            make_status("alpha", PackageOrigin::Repo, false),
            make_status("beta", PackageOrigin::Foreign, true),
            make_status("gamma", PackageOrigin::Repo, true),
            make_status("delta", PackageOrigin::Foreign, false),
        ]);
        state
    }

    #[test]
    fn filter_all_returns_everything() {
        let state = sample_state();
        assert_eq!(state.filtered_packages.len(), 4);
    }

    #[test]
    fn filter_upgradable() {
        let mut state = sample_state();
        state.set_filter(FilterType::Upgradable);
        assert_eq!(state.filtered_packages.len(), 2);
    }

    #[test]
    fn filter_repo_only() {
        let mut state = sample_state();
        state.set_filter(FilterType::RepoOnly);
        assert_eq!(state.filtered_packages.len(), 2);
    }

    #[test]
    fn filter_aur_only() {
        let mut state = sample_state();
        state.set_filter(FilterType::AurOnly);
        assert_eq!(state.filtered_packages.len(), 2);
    }

    #[test]
    fn search_filters_by_name() {
        let mut state = sample_state();
        state.update_search("alph".to_string());
        assert_eq!(state.filtered_packages.len(), 1);
    }

    #[test]
    fn search_case_insensitive() {
        let mut state = sample_state();
        state.update_search("BETA".to_string());
        assert_eq!(state.filtered_packages.len(), 1);
    }

    #[test]
    fn clear_search_shows_all() {
        let mut state = sample_state();
        state.update_search("alpha".to_string());
        assert_eq!(state.filtered_packages.len(), 1);
        state.update_search(String::new());
        assert_eq!(state.filtered_packages.len(), 4);
    }

    #[test]
    fn navigation_up_down() {
        let mut state = sample_state();
        assert_eq!(state.selected_index, 0);
        state.move_selection_down();
        assert_eq!(state.selected_index, 1);
        state.move_selection_down();
        assert_eq!(state.selected_index, 2);
        state.move_selection_up();
        assert_eq!(state.selected_index, 1);
    }

    #[test]
    fn navigation_does_not_underflow() {
        let mut state = sample_state();
        state.move_selection_up();
        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn navigation_does_not_overflow() {
        let mut state = sample_state();
        for _ in 0..10 {
            state.move_selection_down();
        }
        assert_eq!(state.selected_index, 3);
    }

    #[test]
    fn go_to_top_and_bottom() {
        let mut state = sample_state();
        state.go_to_bottom();
        assert_eq!(state.selected_index, 3);
        state.go_to_top();
        assert_eq!(state.selected_index, 0);
    }

    #[test]
    fn selected_package_returns_correct() {
        let mut state = sample_state();
        state.move_selection_down();
        let pkg = state.selected_package().unwrap();
        // After sorting by name: alpha, beta, delta, gamma
        assert_eq!(pkg.installed.name.0, "beta");
    }

    #[test]
    fn reverse_sort() {
        let mut state = sample_state();
        state.reverse_sort = true;
        state.apply_filters();
        let first = state.selected_package().unwrap();
        assert_eq!(first.installed.name.0, "gamma");
    }

    #[test]
    fn message_auto_clears() {
        let mut state = AppState::new();
        state.set_message("hello".to_string(), 0);
        assert!(state.error_message.is_some());
        state.maybe_clear_message(100);
        assert!(state.error_message.is_none());
    }

    #[test]
    fn loading_stage_messages() {
        assert_eq!(LoadingStage::NotLoading.message(), "");
        assert!(LoadingStage::LoadingInstalled
            .message()
            .contains("installed"));
        assert!(LoadingStage::LoadingRemote.message().contains("latest"));
        assert!(LoadingStage::Merging.message().contains("Merging"));
    }
}
