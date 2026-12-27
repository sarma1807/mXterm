use adw::prelude::*;
use gtk::glib::{self, clone};
use vte::prelude::*;

// PCRE2 option bits; VTE requires MULTILINE for searching.
const PCRE2_CASELESS: u32 = 0x0000_0008;
const PCRE2_MULTILINE: u32 = 0x0000_0400;

/// Search box for one terminal, hidden until opened.
pub fn build(terminal: &vte::Terminal) -> gtk::SearchBar {
    let entry = gtk::SearchEntry::builder().placeholder_text("Find").hexpand(true).build();
    let button = |icon: &str, tooltip: &str| {
        gtk::Button::builder().icon_name(icon).tooltip_text(tooltip).build()
    };
    let previous = button("go-up-symbolic", "Previous match (Enter)");
    let next = button("go-down-symbolic", "Next match (Shift+Enter)");
    let row = gtk::Box::builder().spacing(6).build();
    row.append(&entry);
    row.append(&previous);
    row.append(&next);
    let bar = gtk::SearchBar::builder().child(&row).show_close_button(true).build();
    bar.connect_entry(&entry);
    terminal.search_set_wrap_around(true);

    entry.connect_search_changed(clone!(
        #[weak]
        terminal,
        move |entry| {
            let text = entry.text();
            let regex = (!text.is_empty())
                .then(|| {
                    let pattern = glib::Regex::escape_string(text.as_str());
                    vte::Regex::for_search(&pattern, PCRE2_CASELESS | PCRE2_MULTILINE).ok()
                })
                .flatten();
            terminal.search_set_regex(regex.as_ref(), 0);
            let missing = regex.is_some() && !terminal.search_find_previous();
            if missing {
                terminal.unselect_all();
                entry.add_css_class("error");
            } else {
                entry.remove_css_class("error");
            }
        }
    ));
    let find = |backwards: bool| {
        clone!(
            #[weak]
            terminal,
            move || {
                if backwards {
                    terminal.search_find_previous();
                } else {
                    terminal.search_find_next();
                }
            }
        )
    };
    // Searching starts at the newest output, so Enter goes up to older matches.
    let (up, down) = (find(true), find(false));
    entry.connect_activate({
        let up = up.clone();
        move |_| up()
    });
    entry.connect_next_match({
        let down = down.clone();
        move |_| down()
    });
    entry.connect_previous_match({
        let up = up.clone();
        move |_| up()
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed({
        let down = down.clone();
        move |_, key, _, modifiers| {
            let enter = matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter);
            if enter && modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                down();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    });
    entry.add_controller(keys);
    previous.connect_clicked(move |_| up());
    next.connect_clicked(move |_| down());
    bar.connect_search_mode_enabled_notify(clone!(
        #[weak]
        terminal,
        move |bar| {
            if !bar.is_search_mode() {
                terminal.search_set_regex(None, 0);
                // Its parent has the keyboard while the terminal is locked.
                if !terminal.grab_focus()
                    && let Some(parent) = terminal.parent()
                {
                    parent.grab_focus();
                }
            }
        }
    ));
    bar
}
