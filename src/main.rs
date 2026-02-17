use cherry_tui::domain::PackageOrigin;
use cherry_tui::ui::handlers::InputHandler;
use cherry_tui::ui::widgets::*;
use cherry_tui::ui::App;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    Terminal,
};
use std::error::Error;
use std::io;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // Initialize tracing to a log file so TUI output isn't corrupted
    let log_dir = dirs::cache_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("cherry-tui");
    std::fs::create_dir_all(&log_dir).ok();
    let log_file = std::fs::File::create(log_dir.join("cherry-tui.log"))?;
    tracing_subscriber::fmt()
        .with_writer(log_file)
        .with_ansi(false)
        .init();

    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    enable_raw_mode()?;

    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let app = App::new()?;
    let res = run_app(&mut terminal, app).await;

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("Error: {}", err);
        Err(err)
    } else {
        Ok(())
    }
}

async fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    mut app: App,
) -> Result<(), Box<dyn Error>> {
    app.load_packages().await?;

    let mut frame_counter = 0u64;

    loop {
        terminal.draw(|f| {
            let has_message = app.state.error_message.is_some();
            let constraints = if app.state.search_active {
                let mut base = vec![
                    Constraint::Length(3), // Search widget with border
                    Constraint::Length(1), // Header
                    Constraint::Min(5),    // Package list
                    Constraint::Length(8), // Help
                ];
                if has_message {
                    base.insert(3, Constraint::Length(3)); // Message widget
                }
                base
            } else {
                let mut base = vec![
                    Constraint::Length(1), // Search widget (compact)
                    Constraint::Length(1), // Header
                    Constraint::Min(5),    // Package list
                    Constraint::Length(8), // Help
                ];
                if has_message {
                    base.insert(3, Constraint::Length(3)); // Message widget
                }
                base
            };

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints(constraints)
                .split(f.area());

            SearchWidget::render(f, &app.state, chunks[0]);
            HeaderWidget::render(f, &app.state, chunks[1]);

            let list_chunk_idx = 2;
            let help_chunk_idx = if has_message { 4 } else { 3 };

            if app.state.loading {
                LoadingWidget::render(f, &app.state, frame_counter, chunks[list_chunk_idx]);
            } else if app.state.details_pane_open && app.state.selected_package().is_some() {
                let inner_chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
                    .split(chunks[list_chunk_idx]);

                PackageListWidget::render(f, &app.state, inner_chunks[0]);
                if let Some(pkg) = app.state.selected_package() {
                    PackageDetailsWidget::render(f, pkg, inner_chunks[1]);
                }
            } else {
                PackageListWidget::render(f, &app.state, chunks[list_chunk_idx]);
            }

            if has_message {
                MessageWidget::render(f, &app.state, chunks[3]);
            }

            HelpWidget::render(f, &app.state, chunks[help_chunk_idx]);
        })?;

        // Update visible height from actual terminal area
        let term_size = terminal.size()?;
        let list_area_height = term_size.height.saturating_sub(12) as usize; // Approximate: subtract header/footer/search/help
        app.state.set_visible_height(list_area_height.max(5));

        frame_counter = frame_counter.wrapping_add(1);
        app.state.maybe_clear_message(frame_counter);

        // Apply any background-refreshed package data
        app.check_background_refresh();

        if crossterm::event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if app.state.search_active {
                    match InputHandler::handle_key_search(key) {
                        cherry_tui::ui::handlers::InputEvent::SearchChar(c) => {
                            app.state.search_input.push(c);
                            // Live search as user types
                            app.state.update_search_live(app.state.search_input.clone());
                        }
                        cherry_tui::ui::handlers::InputEvent::SearchBackspace => {
                            app.state.search_input.pop();
                            // Live search on backspace
                            app.state.update_search_live(app.state.search_input.clone());
                        }
                        cherry_tui::ui::handlers::InputEvent::SearchEnter => {
                            // Confirm search and exit search mode
                            app.state.search_query = app.state.search_input.clone();
                            app.state.search_active = false;
                        }
                        cherry_tui::ui::handlers::InputEvent::ClearSearch => {
                            app.state.search_active = false;
                            app.state.search_input.clear();
                            app.state.update_search_live(String::new());
                        }
                        _ => {}
                    }
                } else {
                    match InputHandler::handle_key_normal(key) {
                        cherry_tui::ui::handlers::InputEvent::Quit => return Ok(()),
                        cherry_tui::ui::handlers::InputEvent::MoveUp => {
                            app.state.move_selection_up();
                        }
                        cherry_tui::ui::handlers::InputEvent::MoveDown => {
                            app.state.move_selection_down();
                        }
                        cherry_tui::ui::handlers::InputEvent::PageUp => {
                            app.state.page_up();
                        }
                        cherry_tui::ui::handlers::InputEvent::PageDown => {
                            app.state.page_down();
                        }
                        cherry_tui::ui::handlers::InputEvent::GoToTop => {
                            app.state.go_to_top();
                        }
                        cherry_tui::ui::handlers::InputEvent::GoToBottom => {
                            app.state.go_to_bottom();
                        }
                        cherry_tui::ui::handlers::InputEvent::CycleFilter => {
                            app.cycle_filter();
                        }
                        cherry_tui::ui::handlers::InputEvent::ToggleUpgradable => {
                            app.toggle_upgradable_filter();
                        }
                        cherry_tui::ui::handlers::InputEvent::UpgradeSelected => {
                            if let Some(pkg) = app.state.selected_package().cloned() {
                                if pkg.upgradable {
                                    let pkg_name = pkg.installed.name.0.clone();
                                    let origin = pkg.installed.origin;

                                    // Suspend TUI for interactive upgrade
                                    disable_raw_mode()?;
                                    execute!(
                                        io::stdout(),
                                        LeaveAlternateScreen,
                                        DisableMouseCapture
                                    )?;

                                    // Run upgrade interactively (inherits stdin/stdout)
                                    let cmd = match origin {
                                        PackageOrigin::Repo => {
                                            format!("sudo pacman -S {}", pkg_name)
                                        }
                                        PackageOrigin::Foreign => {
                                            format!("paru -S {} || yay -S {}", pkg_name, pkg_name)
                                        }
                                    };

                                    let status = std::process::Command::new("bash")
                                        .arg("-c")
                                        .arg(&cmd)
                                        .status()?;

                                    // Resume TUI
                                    execute!(
                                        io::stdout(),
                                        EnterAlternateScreen,
                                        EnableMouseCapture
                                    )?;
                                    enable_raw_mode()?;
                                    terminal.clear()?;

                                    if status.success() {
                                        // Update in-memory state for the upgraded package
                                        if let Some(pkg) = app
                                            .state
                                            .packages
                                            .iter_mut()
                                            .find(|p| p.installed.name.0 == pkg_name)
                                        {
                                            if let Some(remote) = &pkg.remote {
                                                pkg.installed.installed_version =
                                                    remote.latest_version.clone();
                                            }
                                            pkg.upgradable = false;
                                            pkg.version_delta = None;
                                        }
                                        app.state.apply_filters();
                                        app.state.set_message(
                                            "Package upgraded successfully!".to_string(),
                                            frame_counter,
                                        );
                                    } else {
                                        app.state.set_message(
                                            "Upgrade failed or cancelled.".to_string(),
                                            frame_counter,
                                        );
                                    }
                                }
                            }
                        }
                        cherry_tui::ui::handlers::InputEvent::UpgradeAll => {
                            let upgradable_count =
                                app.state.packages.iter().filter(|p| p.upgradable).count();
                            if upgradable_count > 0 {
                                // Collect commands before suspending TUI
                                let repo_upgrades: Vec<String> = app
                                    .state
                                    .packages
                                    .iter()
                                    .filter(|p| {
                                        p.upgradable && p.installed.origin == PackageOrigin::Repo
                                    })
                                    .map(|p| p.installed.name.0.clone())
                                    .collect();

                                let aur_upgrades: Vec<String> = app
                                    .state
                                    .packages
                                    .iter()
                                    .filter(|p| {
                                        p.upgradable && p.installed.origin == PackageOrigin::Foreign
                                    })
                                    .map(|p| p.installed.name.0.clone())
                                    .collect();

                                // Suspend TUI for interactive upgrade
                                disable_raw_mode()?;
                                execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;

                                // Run upgrades interactively
                                let mut all_succeeded = true;
                                if !repo_upgrades.is_empty() {
                                    let cmd = format!("sudo pacman -S {}", repo_upgrades.join(" "));
                                    let status = std::process::Command::new("bash")
                                        .arg("-c")
                                        .arg(&cmd)
                                        .status()?;
                                    if !status.success() {
                                        all_succeeded = false;
                                    }
                                }
                                if !aur_upgrades.is_empty() {
                                    let cmd = format!(
                                        "paru -S {} || yay -S {}",
                                        aur_upgrades.join(" "),
                                        aur_upgrades.join(" ")
                                    );
                                    let status = std::process::Command::new("bash")
                                        .arg("-c")
                                        .arg(&cmd)
                                        .status()?;
                                    if !status.success() {
                                        all_succeeded = false;
                                    }
                                }

                                // Resume TUI
                                execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
                                enable_raw_mode()?;
                                terminal.clear()?;

                                if all_succeeded {
                                    // Update in-memory state for all upgraded packages
                                    let upgraded_names: std::collections::HashSet<&str> =
                                        repo_upgrades
                                            .iter()
                                            .chain(aur_upgrades.iter())
                                            .map(|s| s.as_str())
                                            .collect();
                                    for pkg in app.state.packages.iter_mut() {
                                        if upgraded_names.contains(pkg.installed.name.0.as_str()) {
                                            if let Some(remote) = &pkg.remote {
                                                pkg.installed.installed_version =
                                                    remote.latest_version.clone();
                                            }
                                            pkg.upgradable = false;
                                            pkg.version_delta = None;
                                        }
                                    }
                                    app.state.apply_filters();
                                    app.state.set_message(
                                        "All upgrades complete!".to_string(),
                                        frame_counter,
                                    );
                                } else {
                                    app.state.set_message(
                                        "Upgrade failed or cancelled.".to_string(),
                                        frame_counter,
                                    );
                                }
                            }
                        }
                        cherry_tui::ui::handlers::InputEvent::ToggleSortReverse => {
                            app.toggle_sort_reverse();
                        }
                        cherry_tui::ui::handlers::InputEvent::ToggleDetails => {
                            app.state.details_pane_open = !app.state.details_pane_open;
                        }
                        cherry_tui::ui::handlers::InputEvent::Refresh => {
                            app.load_packages().await?;
                        }
                        cherry_tui::ui::handlers::InputEvent::Search => {
                            app.state.search_active = true;
                            app.state.search_input.clear();
                        }
                        cherry_tui::ui::handlers::InputEvent::ClearSearch => {
                            app.state.update_search(String::new());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
