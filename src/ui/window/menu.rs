//! The main menu, which has every option of the app that is not about one entry of the
//! side panel or one file.

use super::*;

/// (title, action, shortcut). The shortcut is only given where [`shortcuts`] does not know
/// it: the tab view and the terminal handle these keys themselves.
type Item = (&'static str, &'static str, &'static str);

/// Each inner list is a section.
const SESSIONS: &[&[Item]] = &[
    &[
        ("New SSH Session…", "win.new-session", ""),
        ("New Incus Connection…", "win.new-incus-host", ""),
        ("New Folder…", "win.new-folder", ""),
    ],
    &[
        ("Import from SSH Config", "app.import-sessions", ""),
        ("Delete Saved Passwords…", "app.delete-passwords", ""),
    ],
];
const TABS: &[&[Item]] = &[
    &[
        ("Next Tab", "win.next-tab", "<Ctrl>Page_Down"),
        ("Previous Tab", "win.previous-tab", "<Ctrl>Page_Up"),
    ],
    &[
        ("Show Several Tabs at Once", "win.split-view", ""),
        ("Type in All Visible Terminals", "win.multi-exec", ""),
        ("Lock or Unlock This Terminal", "win.lock-view", ""),
    ],
];
const TERMINAL: &[&[Item]] = &[
    &[
        ("Split Right", "win.split-right", ""),
        ("Split Down", "win.split-down", ""),
        ("Next Terminal in Tab", "win.next-pane", ""),
    ],
    &[("Reconnect", "win.reconnect", ""), ("Close Terminal", "win.close-pane", "")],
];
const EDIT: &[&[Item]] = &[
    &[
        ("Copy", "win.copy", shortcuts::COPY_SELECTED),
        ("Paste", "win.paste", shortcuts::PASTE[0]),
        ("Select All", "win.select-all", ""),
    ],
    &[("Find…", "win.find", ""), ("Save Text to File…", "win.save-text", "")],
];
const VIEW: &[&[Item]] = &[
    &[
        ("Show or Hide Sessions", "win.toggle-sidebar", ""),
        ("Show or Hide Files on the Server", "win.toggle-files", ""),
    ],
    &[
        ("Larger Text", "win.zoom-in", ""),
        ("Smaller Text", "win.zoom-out", ""),
        ("Normal Text Size", "win.zoom-reset", ""),
    ],
];

/// What needs an open terminal.
const NEEDS_TERMINAL: &[&str] = &[
    "split-right",
    "split-down",
    "next-pane",
    "close-pane",
    "copy",
    "paste",
    "select-all",
    "find",
    "save-text",
    "clear-scrollback",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
];

fn sections(sections: &[&[Item]]) -> gio::Menu {
    let menu = gio::Menu::new();
    for items in sections {
        let section = gio::Menu::new();
        for (title, action, shortcut) in *items {
            let item = gio::MenuItem::new(Some(title), Some(action));
            if !shortcut.is_empty() {
                item.set_attribute_value("accel", Some(&shortcut.to_variant()));
            }
            section.append_item(&item);
        }
        menu.append_section(None, &section);
    }
    menu
}

pub(super) fn model() -> gio::Menu {
    let theme = gio::Menu::new();
    theme.append(Some("Follow System"), Some("app.theme::system"));
    theme.append(Some("Light"), Some("app.theme::light"));
    theme.append(Some("Dark"), Some("app.theme::dark"));
    let view = sections(VIEW);
    view.append_section(Some("Theme"), &theme);

    let new = gio::Menu::new();
    new.append(Some("New Tab"), Some("win.new-tab"));
    new.append(Some("New Window"), Some("app.new-window"));
    let topics = gio::Menu::new();
    topics.append_submenu(Some("Sessions"), &sections(SESSIONS));
    topics.append_submenu(Some("Tabs"), &sections(TABS));
    topics.append_submenu(Some("Terminal"), &sections(TERMINAL));
    topics.append_submenu(Some("Edit"), &sections(EDIT));
    topics.append_submenu(Some("View"), &view);
    let app = gio::Menu::new();
    app.append(Some("Preferences"), Some("win.preferences"));
    app.append(Some("Show in App Menu"), Some("app.app-menu"));
    app.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
    app.append(Some(&format!("About {}", app_info::DISPLAY_NAME)), Some("win.about"));
    let close = gio::Menu::new();
    close.append(Some("Close Window"), Some("window.close"));

    let menu = gio::Menu::new();
    for section in [&new, &topics, &app, &close] {
        menu.append_section(None, section);
    }
    menu
}

impl Window {
    pub(super) fn main_menu_button(&self) -> gtk::MenuButton {
        // Its sub-menus open next to it.
        let menu = gtk::PopoverMenu::from_model_full(&model(), gtk::PopoverMenuFlags::NESTED);
        let button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .popover(&menu)
            .primary(true)
            .build();
        button.connect_active_notify(clone!(
            #[weak(rename_to = window)]
            self,
            move |button| window.grey_out_options(button.is_active())
        ));
        button
    }

    /// Shows which options have no use right now, only while the menu is open: the keys of
    /// a disabled action would go to the program in the terminal.
    fn grey_out_options(&self, is_open: bool) {
        let enable = |name: &str, is_useful: bool| {
            let action = self.lookup_action(name).and_downcast::<gio::SimpleAction>();
            action.expect("added in install_actions").set_enabled(!is_open || is_useful);
        };
        let pane = self.active_pane();
        NEEDS_TERMINAL.iter().for_each(|name| enable(name, pane.is_some()));
        enable("reconnect", pane.is_some_and(|pane| pane.is_disconnected()));
        enable("toggle-files", self.active_tab().as_ref().and_then(Tab::server).is_some());
        let has_others = self.imp().tabs.n_pages() > 1;
        enable("next-tab", has_others);
        enable("previous-tab", has_others);
    }

    /// Every option of the menu with its action, and whether that exists and is enabled.
    #[cfg(feature = "dev-hooks")]
    pub fn describe_main_menu(&self) -> String {
        fn collect(menu: &gio::MenuModel, window: &Window, lines: &mut Vec<String>) {
            for index in 0..menu.n_items() {
                let text = |name| {
                    menu.item_attribute_value(index, name, None).and_then(|v| v.get::<String>())
                };
                if let Some(action) = text("action") {
                    let state = match action.split_once('.').expect("it has a group") {
                        ("win", name) => window.lookup_action(name).map(|a| a.is_enabled()),
                        ("app", name) => {
                            let app = window.application().expect("the window belongs to it");
                            app.lookup_action(name).map(|a| a.is_enabled())
                        }
                        // Part of GTK.
                        _ => (action == "window.close").then_some(true),
                    };
                    let state = match state {
                        Some(true) => "on",
                        Some(false) => "off",
                        None => "missing",
                    };
                    lines.push(format!("{state} {action} {}", text("label").unwrap_or_default()));
                }
                for link in ["section", "submenu"] {
                    if let Some(menu) = menu.item_link(index, link) {
                        collect(&menu, window, lines);
                    }
                }
            }
        }
        let mut lines = Vec::new();
        collect(model().upcast_ref(), self, &mut lines);
        lines.join("\n")
    }
}
