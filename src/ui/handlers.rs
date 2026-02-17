use crossterm::event::KeyEvent;

pub enum InputEvent {
    Quit,
    MoveUp,
    MoveDown,
    PageUp,
    PageDown,
    GoToTop,
    GoToBottom,
    CycleFilter,
    ToggleSortReverse,
    ToggleDetails,
    Search,
    Refresh,
    ClearSearch,
    ToggleUpgradable,
    UpgradeSelected,
    UpgradeAll,
    SearchChar(char),
    SearchBackspace,
    SearchEnter,
    Other,
}

pub struct InputHandler;

impl InputHandler {
    pub fn handle_key_normal(key_event: KeyEvent) -> InputEvent {
        use crossterm::event::KeyCode;

        match key_event.code {
            KeyCode::Char('q') => InputEvent::Quit,
            KeyCode::Up | KeyCode::Char('k') => InputEvent::MoveUp,
            KeyCode::Down | KeyCode::Char('j') => InputEvent::MoveDown,
            KeyCode::PageUp => InputEvent::PageUp,
            KeyCode::PageDown => InputEvent::PageDown,
            KeyCode::Home | KeyCode::Char('g') => InputEvent::GoToTop,
            KeyCode::End | KeyCode::Char('G') => InputEvent::GoToBottom,
            KeyCode::Char('f') => InputEvent::CycleFilter,
            KeyCode::Char('u') => InputEvent::ToggleUpgradable,
            KeyCode::Char('U') => InputEvent::UpgradeSelected,
            KeyCode::Char('s') => InputEvent::ToggleSortReverse,
            KeyCode::Char('d') => InputEvent::ToggleDetails,
            KeyCode::Char('/') => InputEvent::Search,
            KeyCode::Char('r') => InputEvent::Refresh,
            KeyCode::Esc => InputEvent::ClearSearch,
            _ => InputEvent::Other,
        }
    }

    pub fn handle_key_search(key_event: KeyEvent) -> InputEvent {
        use crossterm::event::KeyCode;

        match key_event.code {
            KeyCode::Backspace => InputEvent::SearchBackspace,
            KeyCode::Enter => InputEvent::SearchEnter,
            KeyCode::Esc => InputEvent::ClearSearch,
            KeyCode::Char(c) => InputEvent::SearchChar(c),
            _ => InputEvent::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    #[test]
    fn normal_mode_quit() {
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('q'))),
            InputEvent::Quit
        ));
    }

    #[test]
    fn normal_mode_navigation() {
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('j'))),
            InputEvent::MoveDown
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('k'))),
            InputEvent::MoveUp
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Up)),
            InputEvent::MoveUp
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Down)),
            InputEvent::MoveDown
        ));
    }

    #[test]
    fn normal_mode_actions() {
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('/'))),
            InputEvent::Search
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('f'))),
            InputEvent::CycleFilter
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('d'))),
            InputEvent::ToggleDetails
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('r'))),
            InputEvent::Refresh
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('s'))),
            InputEvent::ToggleSortReverse
        ));
    }

    #[test]
    fn normal_mode_upgrade_keys() {
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('U'))),
            InputEvent::UpgradeSelected
        ));
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::Char('u'))),
            InputEvent::ToggleUpgradable
        ));
    }

    #[test]
    fn search_mode_chars() {
        assert!(matches!(
            InputHandler::handle_key_search(key(KeyCode::Char('a'))),
            InputEvent::SearchChar('a')
        ));
        assert!(matches!(
            InputHandler::handle_key_search(key(KeyCode::Backspace)),
            InputEvent::SearchBackspace
        ));
        assert!(matches!(
            InputHandler::handle_key_search(key(KeyCode::Enter)),
            InputEvent::SearchEnter
        ));
        assert!(matches!(
            InputHandler::handle_key_search(key(KeyCode::Esc)),
            InputEvent::ClearSearch
        ));
    }

    #[test]
    fn unknown_keys_return_other() {
        assert!(matches!(
            InputHandler::handle_key_normal(key(KeyCode::F(1))),
            InputEvent::Other
        ));
        assert!(matches!(
            InputHandler::handle_key_search(key(KeyCode::F(1))),
            InputEvent::Other
        ));
    }
}
