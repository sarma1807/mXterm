//! Multi-execution: what is entered in one terminal of the split view also goes to all
//! others that are visible there. Locked ones are left out and get nothing at all: what is
//! typed while one of them is selected goes to those that are not locked.
//!
//! It ends as soon as a terminal joins them. That one may ask for a password, which
//! would otherwise be typed into the other shells for everyone to see.

use std::time::{Duration, Instant};

use super::*;
use crate::ui::pane::Input;

/// Longer than the side panel takes to appear or go away.
const SIDEBAR_TIME: Duration = Duration::from_millis(600);

impl Window {
    pub fn is_multi_exec(&self) -> bool {
        self.imp().is_multi_exec.get()
    }

    pub(super) fn toggle_multi_exec(&self) {
        let is_on = !self.is_multi_exec() && self.imp().is_split.get();
        // All may still be locked from before. One has to receive what is typed.
        if is_on
            && self.unlocked_tabs().is_empty()
            && let Some(tab) = self.active_tab()
        {
            tab.set_locked(false);
        }
        self.set_multi_exec(is_on);
        // The button took the keyboard.
        if let Some(tab) = self.active_tab() {
            tab.grab_focus();
        }
    }

    pub fn end_multi_exec(&self) {
        self.set_multi_exec(false);
    }

    fn set_multi_exec(&self, is_on: bool) {
        let imp = self.imp();
        imp.is_multi_exec.set(is_on);
        // Clicking or dragging a tab there would take the keyboard from the terminals.
        imp.tab_bar.set_can_focus(!is_on);
        if is_on {
            imp.split_view.add_css_class("multi-exec");
        } else {
            imp.split_view.remove_css_class("multi-exec");
        }
        if let Some(action) = self.lookup_action("multi-exec").and_downcast::<gio::SimpleAction>() {
            action.set_state(&is_on.to_variant());
        }
        if let Some(action) = self.lookup_action("lock-view").and_downcast::<gio::SimpleAction>() {
            action.set_enabled(is_on);
        }
        self.show_locks();
    }

    /// Leaves a tab out, or no longer. It stays like that when the mode ends, so that
    /// turning it on again does not reach a terminal that was locked before. The last one
    /// that is not locked stays like that, or nothing would receive what is typed.
    pub(super) fn toggle_lock(&self, tab: &Tab) {
        if !self.is_multi_exec() {
            return;
        }
        if self.unlocked_tabs() != [tab.clone()] {
            tab.set_locked(!tab.is_locked());
            self.show_locks();
        }
        self.return_keyboard();
    }

    /// Gives the keyboard to the tab whose title says so, if something outside of it has it,
    /// such as the sidebar. What is typed next is meant for the terminals.
    pub(super) fn return_keyboard(&self) {
        let Some(tab) = self.active_tab() else { return };
        let focus = gtk::prelude::GtkWindowExt::focus(self);
        if !focus.is_some_and(|focus| focus.is_ancestor(&tab)) {
            tab.grab_focus();
        }
    }

    /// When the side panel goes away, also because the window became narrow, or comes back
    /// because it became wide, GTK and libadwaita move the keyboard several times in the
    /// next frames: to a button, the search or any of the terminals.
    pub(super) fn watch_sidebar(&self) {
        let imp = self.imp();
        imp.known_sidebar.set(self.sidebar_state());
        let changed = clone!(
            #[weak(rename_to = window)]
            self,
            move |_: &adw::OverlaySplitView| window.sidebar_changed()
        );
        imp.split.connect_collapsed_notify(changed.clone());
        imp.split.connect_show_sidebar_notify(changed);
        self.connect_focus_widget_notify(|window| {
            let until = window.imp().holds_keyboard_until.get();
            if until.is_some_and(|until| Instant::now() < until) {
                window.return_keyboard_soon();
            }
        });
    }

    /// Whether it covers the terminals, and whether it is there at all.
    fn sidebar_state(&self) -> (bool, bool) {
        let split = &self.imp().split;
        (split.is_collapsed(), split.shows_sidebar())
    }

    fn sidebar_changed(&self) {
        let imp = self.imp();
        let now = self.sidebar_state();
        let before = imp.known_sidebar.replace(now);
        // Who opens it by hand wants to use it.
        let is_opened = now.0 == before.0 && now.1 && !before.1;
        if self.is_multi_exec() && !is_opened {
            imp.holds_keyboard_until.set(Some(Instant::now() + SIDEBAR_TIME));
            self.return_keyboard_soon();
        }
    }

    /// After whatever is going on. Dialogs and menus keep the keyboard.
    pub(super) fn return_keyboard_soon(&self) {
        glib::idle_add_local_once(clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                let focus = gtk::prelude::GtkWindowExt::focus(&window);
                let is_menu = focus.and_then(|f| f.ancestor(gtk::Popover::static_type())).is_some();
                if window.is_multi_exec() && !window.has_popup() && !is_menu {
                    window.return_keyboard();
                }
            }
        ));
    }

    /// The tabs in the cells that are not locked.
    pub(super) fn unlocked_tabs(&self) -> Vec<Tab> {
        let shown = self.imp().shown.borrow();
        shown.iter().filter_map(tab_of).filter(|tab| !tab.is_locked()).collect()
    }

    fn unlocked_panes(&self) -> Vec<Pane> {
        self.unlocked_tabs().iter().flat_map(|tab| tab.panes()).collect()
    }

    /// The terminal that what the user enters is for: the active one, or if that is
    /// locked, one that is not and passes it on to the rest.
    pub fn input_pane(&self) -> Option<Pane> {
        let active = self.active_pane()?;
        if !active.is_shielded() {
            return Some(active);
        }
        self.unlocked_panes().into_iter().find(|pane| pane.terminal().is_input_enabled())
    }

    /// Keeps the keyboard out of locked terminals, while the mode is on.
    pub(super) fn shield_locked(&self) {
        let is_on = self.is_multi_exec();
        for tab in self.tabs() {
            let is_shielded = is_on && tab.is_locked();
            tab.panes().iter().for_each(|pane| pane.set_shielded(is_shielded));
        }
    }

    /// Passes on what was entered in `source`.
    pub fn copy_input(&self, source: &Pane, input: Input) {
        let imp = self.imp();
        // The others report what they receive as well.
        if imp.is_copying.get() {
            return;
        }
        let panes = self.unlocked_panes();
        // A program in a locked tab may have sent something by itself.
        if !panes.contains(source) {
            return;
        }
        imp.is_copying.set(true);
        panes.iter().filter(|pane| *pane != source).for_each(|pane| pane.enter(input));
        imp.is_copying.set(false);
    }
}
