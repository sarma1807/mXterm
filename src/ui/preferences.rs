use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::pango::FontDescription;

use super::context::Context;
use super::theme;
use super::window::Window;
use crate::config::{DEFAULT_FONT, Settings};

const MAX_SCROLLBACK: f64 = 1_000_000.0;

/// Every change applies to all open terminals at once.
pub fn show(window: &Window, context: &Rc<Context>) {
    let settings = context.config().settings.clone();
    let change = clone!(
        #[weak]
        window,
        #[strong]
        context,
        move |change: &dyn Fn(&mut Settings)| {
            let saved = context.update(|config| change(&mut config.settings));
            if let Some(app) = window.application().and_downcast::<adw::Application>() {
                theme::refresh_panes(&app);
            }
            if let Err(why) = saved {
                window.show_message("Settings Were Not Saved", &why);
            }
        }
    );

    let font = gtk::FontDialogButton::builder()
        .dialog(&gtk::FontDialog::builder().title("Terminal Font").modal(false).build())
        .font_desc(&FontDescription::from_string(settings.font()))
        .valign(gtk::Align::Center)
        .build();
    let reset = gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Use the Default Font")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .sensitive(settings.font.is_some())
        .build();
    // Set while the button shows a font the user did not choose.
    let handler = Rc::new(font.connect_font_desc_notify(clone!(
        #[strong]
        change,
        #[weak]
        reset,
        move |button| {
            let font = button.font_desc().map(|font| font.to_string());
            change(&|settings| settings.font = font.clone());
            reset.set_sensitive(true);
        }
    )));
    reset.connect_clicked(clone!(
        #[strong]
        change,
        #[weak]
        font,
        move |reset| {
            font.block_signal(&handler);
            font.set_font_desc(&FontDescription::from_string(DEFAULT_FONT));
            font.unblock_signal(&handler);
            change(&|settings| settings.font = None);
            reset.set_sensitive(false);
        }
    ));
    let font_row = adw::ActionRow::builder().title("Font").activatable_widget(&font).build();
    font_row.add_suffix(&reset);
    font_row.add_suffix(&font);

    let scrollback = adw::SpinRow::with_range(100.0, MAX_SCROLLBACK, 1000.0);
    scrollback.set_title("Scrollback");
    scrollback.set_subtitle("Lines kept for each terminal, compressed on disk");
    scrollback.set_value(settings.scrollback_lines.into());
    scrollback.connect_value_notify(clone!(
        #[strong]
        change,
        move |row| {
            let lines = row.value() as u32;
            change(&|settings| settings.scrollback_lines = lines);
        }
    ));

    let about = adw::SwitchRow::builder()
        .title("Show About Window")
        .subtitle("For three seconds, or until you press a key or click")
        .active(settings.show_about_at_start)
        .build();
    about.connect_active_notify(move |row| {
        let is_shown = row.is_active();
        change(&|settings| settings.show_about_at_start = is_shown);
    });

    let group = adw::PreferencesGroup::builder().title("Terminal").build();
    group.add(&font_row);
    group.add(&scrollback);
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let start = adw::PreferencesGroup::builder().title("When the App Starts").build();
    start.add(&about);
    page.add(&start);
    let dialog = adw::PreferencesDialog::builder().title("Preferences").build();
    dialog.add(&page);
    window.show_popup(&dialog);
}
