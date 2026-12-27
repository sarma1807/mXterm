use adw::prelude::*;

use super::window::Window;
use crate::config::Theme;

pub fn apply(theme: Theme) {
    adw::StyleManager::default().set_color_scheme(match theme {
        Theme::System => adw::ColorScheme::Default,
        Theme::Light => adw::ColorScheme::ForceLight,
        Theme::Dark => adw::ColorScheme::ForceDark,
    });
}

/// VTE keeps its own colours, so terminals are recoloured whenever the
/// interface changes between light and dark. One handler serves every pane;
/// a handler per pane on this global object would outlive the pane.
pub fn follow_changes(app: &adw::Application) {
    let app = app.downgrade();
    adw::StyleManager::default().connect_dark_notify(move |_| {
        if let Some(app) = app.upgrade() {
            refresh_panes(&app);
        }
    });
}

pub fn refresh_panes(app: &adw::Application) {
    for window in Window::all(app) {
        for pane in window.tabs().iter().flat_map(|tab| tab.panes()) {
            pane.apply_settings();
        }
    }
}
