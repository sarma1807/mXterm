use adw::prelude::*;

use super::sidebar;

/// (group, title, action, accelerator)
const SHORTCUTS: &[(&str, &str, &str, &str)] = &[
    ("Tabs", "New tab", "win.new-tab", "<Ctrl><Shift>t"),
    ("Tabs", "New window", "app.new-window", "<Ctrl><Shift>n"),
    ("Tabs", "Close window", "window.close", "<Ctrl><Shift>q"),
    ("Tabs", "New SSH session", "win.new-session", "<Ctrl><Shift>d"),
    ("Tabs", "Show several tabs at once", "win.split-view", "<Ctrl><Shift>g"),
    ("Tabs", "Type in all visible terminals", "win.multi-exec", "<Ctrl><Shift>m"),
    ("Tabs", "Leave this one out of that, or not", "win.lock-view", "<Ctrl><Shift>l"),
    ("Tabs", "Show or hide sessions", "win.toggle-sidebar", "F9"),
    ("Tabs", "Show or hide files on the server", "win.toggle-files", "<Ctrl><Shift>b"),
    ("Terminal", "Split right", "win.split-right", "<Ctrl><Shift>e"),
    ("Terminal", "Split down", "win.split-down", "<Ctrl><Shift>o"),
    ("Terminal", "Next terminal in tab", "win.next-pane", "<Ctrl><Shift>p"),
    ("Terminal", "Close terminal", "win.close-pane", "<Ctrl><Shift>w"),
    ("Terminal", "Reconnect", "win.reconnect", "<Ctrl><Shift>r"),
    ("Terminal", "Copy", "win.copy", "<Ctrl><Shift>c"),
    ("Terminal", "Paste", "win.paste", "<Ctrl><Shift>v"),
    ("Terminal", "Select all", "win.select-all", "<Ctrl><Shift>a"),
    ("Terminal", "Find", "win.find", "<Ctrl><Shift>f"),
    ("Terminal", "Save text to a file", "win.save-text", "<Ctrl><Shift>s"),
    ("Terminal", "Larger text", "win.zoom-in", "<Ctrl>plus"),
    ("Terminal", "Smaller text", "win.zoom-out", "<Ctrl>minus"),
    ("Terminal", "Normal text size", "win.zoom-reset", "<Ctrl>0"),
    ("Help", "Preferences", "win.preferences", "<Ctrl>comma"),
    ("Help", "Keyboard shortcuts", "win.shortcuts", "<Ctrl><Shift>k"),
    ("Help", "About this app", "win.about", "F1"),
];

/// Copies too, but only while text is selected. Handled by the terminal, because otherwise
/// the program in it gets this key.
pub const COPY_SELECTED: &str = "<Ctrl>c";

/// Paste too. Also handled by the terminal, so that text fields keep these keys. Menus show
/// the first one, and the last one is not listed.
pub const PASTE: &[&str] = &["<Ctrl>v", "<Shift>Insert", "<Shift>KP_Insert"];

const CONTAINER_GROUP: &str = "Selected Incus containers";

/// Handled by the tab view itself, listed only for reference.
const TAB_VIEW: &[(&str, &str)] = &[
    ("Next tab", "<Ctrl>Page_Down <Ctrl>Tab"),
    ("Previous tab", "<Ctrl>Page_Up <Ctrl><Shift>Tab"),
    ("Go to tab 1 to 9", "<Alt>1...9"),
];

/// Handled by the rows of the sidebar, for the selected containers.
const CONTAINER: &[(&str, &str)] = &[
    ("Open a shell", "Return"),
    ("Start or stop", sidebar::TOGGLE_CONTAINER_KEY),
    ("Move to a new group", sidebar::GROUP_CONTAINERS_KEY),
    ("Delete", sidebar::DELETE_CONTAINER_KEY),
];

/// Other keys for the same action, not listed.
fn aliases(action: &str) -> &'static [&'static str] {
    match action {
        // Ctrl+= is Ctrl+Plus without having to press Shift.
        "win.zoom-in" => &["<Ctrl>equal", "<Ctrl>KP_Add"],
        "win.zoom-out" => &["<Ctrl>KP_Subtract"],
        "win.zoom-reset" => &["<Ctrl>KP_0"],
        _ => &[],
    }
}

pub fn install(app: &adw::Application) {
    for (_, _, action, accelerator) in SHORTCUTS {
        // Menus show the first one.
        let mut accelerators = vec![*accelerator];
        accelerators.extend(aliases(action));
        app.set_accels_for_action(action, &accelerators);
    }
}

pub fn show(parent: &impl IsA<gtk::Window>) {
    let open = gtk::Window::list_toplevels().into_iter();
    if let Some(window) = open.filter_map(|w| w.downcast::<gtk::ShortcutsWindow>().ok()).next() {
        window.present();
        return;
    }
    let section = gtk::ShortcutsSection::builder().visible(true).build();
    for name in ["Tabs", "Terminal", CONTAINER_GROUP, "Help"] {
        let group = gtk::ShortcutsGroup::builder().title(name).build();
        let paste = PASTE[..2].join(" ");
        let clipboard = [("Copy selected text", COPY_SELECTED), ("Paste text", &paste)];
        let clipboard = clipboard.into_iter().filter(|_| name == "Terminal");
        let own = SHORTCUTS.iter().filter(|s| s.0 == name).map(|s| (s.1, s.3));
        let tab_view = TAB_VIEW.iter().copied().filter(|_| name == "Tabs");
        let container = CONTAINER.iter().copied().filter(|_| name == CONTAINER_GROUP);
        for (title, accelerator) in clipboard.chain(own).chain(tab_view).chain(container) {
            group.add_shortcut(
                &gtk::ShortcutsShortcut::builder().title(title).accelerator(accelerator).build(),
            );
        }
        section.add_group(&group);
    }
    let window = gtk::ShortcutsWindow::builder().transient_for(parent).modal(false).build();
    window.add_section(&section);
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_has_two_meanings() {
        let own = SHORTCUTS.iter().flat_map(|s| aliases(s.2).iter().copied().chain([s.3]));
        let tab_view = TAB_VIEW.iter().flat_map(|s| s.1.split(' '));
        let mut keys: Vec<String> = own
            .chain(tab_view)
            .chain([COPY_SELECTED])
            .chain(PASTE.iter().copied())
            .map(str::to_lowercase)
            .collect();
        let count = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
