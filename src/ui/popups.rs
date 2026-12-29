//! Dialogs in windows of their own, so that they can be moved.
//!
//! libadwaita normally draws a dialog inside its parent window. Modal windows are
//! no alternative: GNOME can attach those to their parent, which also pins them.
//! So these are ordinary windows, and what is behind the newest one is disabled.

use std::cell::Cell;

use adw::prelude::*;
use gtk::glib::{self, clone};

use super::window::Window;

/// A dialog with a form, and its button to save it. Without a height, it is as high as `page`.
pub fn form(
    title: &str,
    (width, height): (i32, Option<i32>),
    page: &impl IsA<gtk::Widget>,
) -> (adw::Dialog, gtk::Button) {
    let save = gtk::Button::builder().label("Save").css_classes(["suggested-action"]).build();
    let cancel = gtk::Button::with_label("Cancel");
    let header = adw::HeaderBar::builder().show_end_title_buttons(false).build();
    header.pack_start(&cancel);
    header.pack_end(&save);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(page));
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(width)
        .child(&view)
        .default_widget(&save)
        .build();
    match height {
        Some(height) => dialog.set_content_height(height),
        None => {
            // The dialog then ignores its own width.
            view.set_width_request(width);
            dialog.set_follows_content_size(true);
        }
    }
    cancel.connect_clicked(clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    (dialog, save)
}

pub struct Popup {
    dialog: adw::Dialog,
    /// What had the keyboard before a newer popup opened.
    focus: Option<glib::WeakRef<gtk::Widget>>,
}

impl Popup {
    fn window(&self) -> Option<gtk::Window> {
        self.dialog.root().and_downcast()
    }
}

impl Window {
    /// The window the user is working with, also while one of its popups is active.
    pub fn active(app: &impl IsA<gtk::Application>) -> Option<Self> {
        let mut window = app.active_window();
        while let Some(current) = window {
            match current.downcast::<Self>() {
                Ok(found) => return Some(found),
                Err(popup) => window = popup.transient_for(),
            }
        }
        app.windows().into_iter().find_map(|window| window.downcast().ok())
    }

    pub fn has_popup(&self) -> bool {
        !self.imp_popups().borrow().is_empty()
    }

    pub fn show_popup(&self, dialog: &impl IsA<adw::Dialog>) {
        let dialog = dialog.upcast_ref::<adw::Dialog>();
        dialog.present(None::<&gtk::Widget>);
        let parent = self.track_popup(dialog);
        if let Some(popup) = dialog.root().and_downcast::<gtk::Window>() {
            popup.set_transient_for(Some(&parent));
        }
    }

    /// The same in the middle of the screen, wherever this window is and whatever its size.
    ///
    /// Wayland lets no app choose the position. The desktop puts a window with a parent over
    /// that parent, and one without in the middle, so the parent is only set afterwards.
    pub fn show_popup_centered(&self, dialog: &adw::Dialog) {
        dialog.present(None::<&gtk::Widget>);
        let parent = self.track_popup(dialog).downgrade();
        let Some(popup) = dialog.root().and_downcast::<gtk::Window>() else { return };
        let is_shown = Cell::new(false);
        popup.add_tick_callback(move |popup, _| {
            // The second frame only comes when the first one is on the screen.
            if !is_shown.replace(true) {
                return glib::ControlFlow::Continue;
            }
            popup.set_transient_for(parent.upgrade().as_ref());
            glib::ControlFlow::Break
        });
    }

    /// Shows a question and passes on the answer.
    ///
    /// `choose` would do the same, but libadwaita then never frees the dialog.
    pub fn ask(&self, dialog: &adw::AlertDialog, done: impl FnOnce(&str) + 'static) {
        let done = Cell::new(Some(done));
        dialog.connect_response(
            None,
            clone!(
                #[weak(rename_to = window)]
                self,
                move |dialog, response| {
                    if let Some(done) = done.take() {
                        // First, because the answer may close the window.
                        window.forget_popup(dialog.upcast_ref());
                        done(response);
                    }
                }
            ),
        );
        self.show_popup(dialog);
    }

    /// Asks for a text, given the heading and an explanation. `done` only gets a valid one,
    /// and only if the user does not cancel.
    pub fn ask_text(
        &self,
        (heading, body): (&str, Option<&str>),
        action: &str,
        initial: &str,
        is_valid: fn(&str) -> bool,
        done: impl FnOnce(String) + 'static,
    ) {
        let entry = gtk::Entry::builder().text(initial).activates_default(true).build();
        let dialog = adw::AlertDialog::new(Some(heading), body);
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[("cancel", "Cancel"), ("go", action)]);
        dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("go"));
        dialog.set_close_response("cancel");
        dialog.set_response_enabled("go", is_valid(initial));
        entry.connect_changed(clone!(
            #[weak]
            dialog,
            move |entry| dialog.set_response_enabled("go", is_valid(&entry.text()))
        ));
        dialog.set_focus(Some(&entry));
        self.ask(&dialog, move |response| {
            if response == "go" {
                done(entry.text().into());
            }
        });
    }

    /// Returns the window that was the newest one until now.
    fn track_popup(&self, dialog: &adw::Dialog) -> gtk::Window {
        let parent = self.top_window();
        self.remember_focus();
        self.imp_popups().borrow_mut().push(Popup { dialog: dialog.clone(), focus: None });
        if let Some(popup) = dialog.root().and_downcast::<gtk::Window>() {
            popup.set_modal(false);
        }
        dialog.connect_closed(clone!(
            #[weak(rename_to = window)]
            self,
            move |dialog| window.forget_popup(dialog)
        ));
        self.enable_only_newest();
        parent
    }

    fn forget_popup(&self, dialog: &adw::Dialog) {
        let was_newest = {
            let mut popups = self.imp_popups().borrow_mut();
            let Some(index) = popups.iter().position(|popup| popup.dialog == *dialog) else {
                return;
            };
            popups.remove(index);
            index == popups.len()
        };
        self.enable_only_newest();
        if was_newest {
            self.restore_focus();
        }
    }

    fn top_window(&self) -> gtk::Window {
        let popups = self.imp_popups().borrow();
        popups.iter().rev().find_map(Popup::window).unwrap_or_else(|| self.clone().upcast())
    }

    /// Lets the user continue in the popup after choosing the window behind it.
    pub fn return_to_popup(&self) {
        if self.is_active() && self.has_popup() {
            self.top_window().present();
        }
    }

    fn remember_focus(&self) {
        let focus = GtkWindowExt::focus(&self.top_window()).map(|widget| widget.downgrade());
        match self.imp_popups().borrow_mut().last_mut() {
            Some(popup) => popup.focus = focus,
            None => *self.imp_focus().borrow_mut() = focus,
        };
    }

    fn restore_focus(&self) {
        let focus = match self.imp_popups().borrow_mut().last_mut() {
            Some(popup) => popup.focus.take(),
            None => self.imp_focus().take(),
        };
        let focus = focus.and_then(|widget| widget.upgrade()).filter(|w| w.is_mapped());
        if focus.is_some_and(|widget| widget.grab_focus()) || self.has_popup() {
            return;
        }
        if let Some(tab) = self.active_tab() {
            tab.grab_focus();
        }
    }

    fn enable_only_newest(&self) {
        // Changing a widget can run other code, so the list is not kept borrowed.
        let dialogs: Vec<adw::Dialog> =
            self.imp_popups().borrow().iter().map(|popup| popup.dialog.clone()).collect();
        if let Some(content) = self.content() {
            content.set_sensitive(dialogs.is_empty());
        }
        for (index, dialog) in dialogs.iter().enumerate() {
            dialog.set_sensitive(index + 1 == dialogs.len());
        }
    }

    /// Closes the newest popup as its close button would.
    pub fn close_newest_popup(&self) -> bool {
        let dialog = self.imp_popups().borrow().last().map(|popup| popup.dialog.clone());
        dialog.inspect(|dialog| _ = dialog.close()).is_some()
    }

    pub fn close_all_popups(&self) {
        let popups = self.imp_popups().take();
        for popup in popups.iter().rev() {
            popup.dialog.force_close();
        }
    }

    /// Chooses a button of the newest popup, which must be a question.
    #[cfg(feature = "dev-hooks")]
    pub fn answer_for_test(&self, response: &str) {
        let dialog = self.imp_popups().borrow().last().map(|popup| popup.dialog.clone());
        let dialog = dialog.and_downcast::<adw::AlertDialog>().expect("a question is open");
        assert!(dialog.has_response(response), "no such button");
        dialog.emit_by_name::<()>("response", &[&response]);
        dialog.force_close();
    }

    /// Presses the button that Enter stands for in the newest popup.
    #[cfg(feature = "dev-hooks")]
    pub fn accept_for_test(&self) {
        let dialog = self.imp_popups().borrow().last().map(|popup| popup.dialog.clone());
        let button = dialog.and_then(|dialog| dialog.default_widget());
        button.and_downcast::<gtk::Button>().expect("it has such a button").emit_clicked();
    }

    #[cfg(feature = "dev-hooks")]
    pub fn popup_window(&self) -> Option<gtk::Window> {
        self.imp_popups().borrow().last().and_then(Popup::window)
    }
}
