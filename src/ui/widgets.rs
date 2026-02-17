use super::state::{AppState, FilterType};
use crate::domain::*;
use ratatui::{
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph},
    Frame,
};

pub struct SearchWidget;

impl SearchWidget {
    pub fn render(f: &mut Frame, state: &AppState, area: Rect) {
        let search_text = if state.search_active {
            format!("/ {}", state.search_input)
        } else {
            format!("/ {}", state.search_query)
        };

        if state.search_active {
            let border_style = Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD);
            let text_style = Style::default().fg(Color::Cyan);

            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title("Search (editing)")
                .title_alignment(ratatui::layout::Alignment::Left);

            let paragraph = Paragraph::new(search_text.clone())
                .style(text_style)
                .block(block);

            f.render_widget(paragraph, area);

            let cursor_pos = search_text.len();
            f.set_cursor_position(ratatui::layout::Position::new(
                area.x + cursor_pos as u16 + 1,
                area.y + 1,
            ));
        } else {
            let text_style = Style::default().fg(Color::White);
            let paragraph = Paragraph::new(search_text).style(text_style);
            f.render_widget(paragraph, area);
        }
    }
}

pub struct HeaderWidget;

impl HeaderWidget {
    pub fn render(f: &mut Frame, state: &AppState, area: Rect) {
        let filter_label = match state.filter {
            FilterType::All => "All",
            FilterType::Upgradable => "Upgradable",
            FilterType::RepoOnly => "Repo",
            FilterType::AurOnly => "AUR",
            FilterType::Orphans => "Orphans",
            FilterType::VcsOnly => "VCS",
        };

        let header_line = Line::from(vec![
            Span::styled(" Filter: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!("[{}]", filter_label),
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" | ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                "Name                   ",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Source",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("   "),
            Span::styled(
                "Installed",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("            "),
            Span::styled(
                "Latest",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("            "),
            Span::styled(
                "↑",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
        ]);

        let paragraph = Paragraph::new(header_line).style(Style::default().fg(Color::DarkGray));

        f.render_widget(paragraph, area);
    }
}

pub struct PackageListWidget;

impl PackageListWidget {
    pub fn render(f: &mut Frame, state: &AppState, area: Rect) {
        let list_height = area.height.saturating_sub(2) as usize; // Account for borders

        let items: Vec<ListItem> = state
            .filtered_packages
            .iter()
            .enumerate()
            .skip(state.scroll_offset)
            .take(list_height)
            .map(|(idx, &pkg_idx)| {
                let pkg = &state.packages[pkg_idx];
                let is_selected = idx == state.selected_index;

                let source_str = match pkg.installed.package_manager() {
                    crate::domain::PackageManager::Pacman => "pacman",
                    crate::domain::PackageManager::Aur => "aur",
                };

                let content = format!(
                    " {:<25}  {:<8}  {:<16}  {:<16}  {}",
                    truncate(&pkg.installed.name.0, 24),
                    source_str,
                    truncate(&pkg.installed.installed_version, 15),
                    pkg.remote
                        .as_ref()
                        .map(|r| r.latest_version.as_str())
                        .unwrap_or("-"),
                    if pkg.upgradable { "⬆" } else { " " }
                );

                let style = if is_selected {
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Cyan)
                        .add_modifier(Modifier::BOLD)
                } else if pkg.upgradable {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::White)
                };

                ListItem::new(content).style(style)
            })
            .collect();

        let scroll_info = format!(
            "[{}/{}]",
            (state.scroll_offset + 1).min(state.filtered_packages.len()),
            state.filtered_packages.len()
        );

        let list = List::new(items).block(
            Block::default()
                .title(" Packages ")
                .title(
                    Line::from(vec![
                        Span::raw(" "),
                        Span::styled(scroll_info, Style::default().fg(Color::DarkGray)),
                    ])
                    .right_aligned(),
                )
                .borders(Borders::ALL),
        );

        f.render_widget(list, area);
    }
}

pub struct PackageDetailsWidget;

impl PackageDetailsWidget {
    pub fn render(f: &mut Frame, pkg: &PackageStatus, area: Rect) {
        let origin_str = match pkg.installed.origin {
            PackageOrigin::Repo => "Repository",
            PackageOrigin::Foreign => "AUR (Foreign)",
        };

        let reason_str = match pkg.installed.install_reason {
            InstallReason::Explicit => "Explicitly installed",
            InstallReason::Dependency => "As dependency",
        };

        let size_str = pkg
            .installed
            .size
            .map(format_size)
            .unwrap_or_else(|| "Unknown".to_string());

        let repo_str = pkg.installed.repo_name.as_deref().unwrap_or("—");

        let details_lines = vec![
            Line::from(vec![
                Span::styled(
                    "NAME",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(&pkg.installed.name.0),
            ]),
            Line::from(vec![
                Span::styled(
                    "INSTALLED",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(format!(
                    "{} ({})",
                    pkg.installed.installed_version,
                    pkg.installed.install_date.format("%Y-%m-%d")
                )),
            ]),
            Line::from(vec![
                Span::styled(
                    "LATEST",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(
                    pkg.remote
                        .as_ref()
                        .map(|r| r.latest_version.as_str())
                        .unwrap_or("—"),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    "UPGRADABLE",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::styled(
                    if pkg.upgradable { "Yes" } else { "No" },
                    if pkg.upgradable {
                        Style::default().fg(Color::Yellow)
                    } else {
                        Style::default().fg(Color::Green)
                    },
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    "SIZE",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(size_str),
            ]),
            Line::from(vec![
                Span::styled(
                    "ORIGIN",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(origin_str),
            ]),
            Line::from(vec![
                Span::styled(
                    "REPO",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(repo_str),
            ]),
            Line::from(vec![
                Span::styled(
                    "INSTALL REASON",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(": "),
                Span::raw(reason_str),
            ]),
            Line::from(""),
            Line::from(vec![Span::styled(
                "DEPENDENCIES",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )]),
            Line::from(if pkg.installed.depends.is_empty() {
                vec![Span::raw("  (none)")]
            } else {
                vec![Span::raw(format!("  {}", pkg.installed.depends.join(", ")))]
            }),
            Line::from(""),
            Line::from(vec![Span::styled(
                "OPTIONAL DEPENDENCIES",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )]),
            Line::from(if pkg.installed.optdepends.is_empty() {
                vec![Span::raw("  (none)")]
            } else {
                vec![Span::raw(format!(
                    "  {}",
                    pkg.installed.optdepends.join(", ")
                ))]
            }),
            Line::from(""),
            Line::from(vec![Span::styled(
                "PROVIDES",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )]),
            Line::from(if pkg.installed.provides.is_empty() {
                vec![Span::raw("  (none)")]
            } else {
                vec![Span::raw(format!(
                    "  {}",
                    pkg.installed.provides.join(", ")
                ))]
            }),
        ];

        let paragraph = Paragraph::new(details_lines)
            .block(Block::default().title(" Details ").borders(Borders::ALL))
            .style(Style::default().fg(Color::White))
            .scroll((0, 0)); // Can be updated to support scrolling if needed

        f.render_widget(paragraph, area);
    }
}

pub struct LoadingWidget;

impl LoadingWidget {
    pub fn render(f: &mut Frame, state: &AppState, frame: u64, area: Rect) {
        let spinner = state.loading_stage.spinner_frame(frame as usize);
        let message = state.loading_stage.message();

        let text = format!("{} {}", spinner, message);
        let paragraph = Paragraph::new(text)
            .style(Style::default().fg(Color::Cyan))
            .block(Block::default().title(" Loading ").borders(Borders::ALL));

        f.render_widget(paragraph, area);
    }
}

pub struct HelpWidget;

impl HelpWidget {
    pub fn render(f: &mut Frame, state: &AppState, area: Rect) {
        let help_lines = vec![
            Line::from(vec![Span::styled(
                "KEYBINDINGS",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )]),
            Line::from(vec![
                Span::styled(
                    "↑/k ",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("Move up     "),
                Span::styled(
                    "↓/j ",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("Move down     "),
                Span::styled(
                    "f",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Filter"),
            ]),
            Line::from(vec![
                Span::styled(
                    "u",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Toggle upgradable  "),
                Span::styled(
                    "U",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Upgrade package  "),
                Span::styled(
                    "s",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Sort"),
            ]),
            Line::from(vec![
                Span::styled(
                    "d",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Details    "),
                Span::styled(
                    "/",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Search     "),
                Span::styled(
                    "r",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Refresh"),
            ]),
            Line::from(vec![
                Span::styled(
                    "PgUp/PgDn ",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("Page nav  "),
                Span::styled(
                    "g/G ",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("Top/Bottom"),
            ]),
            Line::from(vec![
                Span::styled(
                    "Esc",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Clear      "),
                Span::styled(
                    "q",
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" Quit"),
            ]),
        ];

        let mut block = Block::default().borders(Borders::ALL);
        if state.refreshing_in_background {
            block = block.title(Span::styled(
                " Checking for updates... ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ));
        }

        let paragraph = Paragraph::new(help_lines)
            .block(block)
            .style(Style::default().fg(Color::White));

        f.render_widget(paragraph, area);
    }
}

pub struct MessageWidget;

impl MessageWidget {
    pub fn render(f: &mut Frame, state: &AppState, area: Rect) {
        if let Some(msg) = &state.error_message {
            let is_error = msg.to_lowercase().contains("error");
            let color = if is_error { Color::Red } else { Color::Green };

            let paragraph = Paragraph::new(msg.as_str())
                .style(Style::default().fg(color))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
                );

            f.render_widget(paragraph, area);
        }
    }
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() > max_len {
        let truncated: String = s.chars().take(max_len - 1).collect();
        format!("{}…", truncated)
    } else {
        s.to_string()
    }
}

fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;

    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }

    if unit_idx == 0 {
        format!("{} {}", size as u64, UNITS[unit_idx])
    } else {
        format!("{:.1} {}", size, UNITS[unit_idx])
    }
}
