//! The content of one tab: a tree of panes separated by movable dividers.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use super::context::Context;
use super::file_panel::FilePanel;
use super::pane::{Pane, Target};
use super::window::Window;
use crate::ssh::Connection;

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::Tab)]
    pub struct Tab {
        pub context: OnceCell<Rc<Context>>,
        /// Absent for local shells. The same for every terminal in the tab.
        pub target: OnceCell<Target>,
        /// Holds the tree of panes.
        pub terminals: adw::Bin,
        pub files: OnceCell<FilePanel>,
        pub active: glib::WeakRef<Pane>,
        /// Follows the title if other tabs have the same connection, and is 0 if not.
        pub number: Cell<usize>,
        /// Left out while the same is typed in several terminals.
        pub is_locked: Cell<bool>,
        #[property(get, set)]
        pub title: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tab {
        const NAME: &'static str = "MXtermTab";
        type Type = super::Tab;
        type ParentType = adw::Bin;
    }

    #[glib::derived_properties]
    impl ObjectImpl for Tab {}
    impl WidgetImpl for Tab {
        fn grab_focus(&self) -> bool {
            self.active.upgrade().is_some_and(|pane| pane.grab_focus())
        }
    }
    impl BinImpl for Tab {}
}

glib::wrapper! {
    pub struct Tab(ObjectSubclass<imp::Tab>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Tab {
    pub fn local(context: &Rc<Context>, beside: Option<&Pane>) -> Self {
        Self::new(context, &Pane::local(context, beside))
    }

    pub fn connected(context: &Rc<Context>, target: Target) -> Self {
        let tab = Self::new(context, &Pane::connected(context, target.clone()));
        assert!(tab.imp().target.set(target).is_ok(), "set once");
        tab
    }

    fn new(context: &Rc<Context>, pane: &Pane) -> Self {
        let tab: Self = glib::Object::new();
        assert!(tab.imp().context.set(context.clone()).is_ok(), "set once");
        tab.imp().terminals.set_child(Some(pane));
        tab.set_child(Some(&tab.imp().terminals));
        tab.set_active_pane(pane);
        tab
    }

    /// Set for a tab with a shell on a server, which has files to show.
    pub fn server(&self) -> Option<&Rc<Connection>> {
        match self.target() {
            Some(Target::Server(connection)) => Some(connection),
            _ => None,
        }
    }

    pub fn target(&self) -> Option<&Target> {
        self.imp().target.get()
    }

    pub fn active_pane(&self) -> Option<Pane> {
        self.imp().active.upgrade()
    }

    pub fn set_active_pane(&self, pane: &Pane) {
        self.imp().active.set(Some(pane));
        self.refresh_title();
    }

    pub fn refresh_title(&self) {
        if let Some(pane) = self.active_pane() {
            self.set_title(match self.number() {
                0 => pane.title(),
                number => format!("{} ({number})", pane.title()),
            });
        }
    }

    /// Whether multi-execution leaves this tab out.
    pub fn is_locked(&self) -> bool {
        self.imp().is_locked.get()
    }

    pub fn set_locked(&self, is_locked: bool) {
        self.imp().is_locked.set(is_locked);
    }

    pub fn number(&self) -> usize {
        self.imp().number.get()
    }

    pub fn set_number(&self, number: usize) {
        if self.imp().number.replace(number) != number {
            self.refresh_title();
        }
    }

    pub fn panes(&self) -> Vec<Pane> {
        fn collect(widget: Option<gtk::Widget>, panes: &mut Vec<Pane>) {
            let Some(widget) = widget else { return };
            match widget.downcast::<gtk::Paned>() {
                Ok(paned) => {
                    collect(paned.start_child(), panes);
                    collect(paned.end_child(), panes);
                }
                Err(widget) => panes.extend(widget.downcast::<Pane>()),
            }
        }
        let mut panes = Vec::new();
        collect(self.imp().terminals.child(), &mut panes);
        panes
    }

    /// Splits the active pane in two; the new one gets the focus.
    pub fn split(&self, orientation: gtk::Orientation) {
        let Some(old) = self.active_pane() else { return };
        let context = self.imp().context.get().expect("set at creation");
        let new = match self.target() {
            Some(target) => Pane::connected(context, target.clone()),
            None => Pane::local(context, Some(&old)),
        };
        let size = match orientation {
            gtk::Orientation::Horizontal => old.width(),
            _ => old.height(),
        };
        let paned = gtk::Paned::builder()
            .orientation(orientation)
            .position(size / 2)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .build();
        self.replace(old.upcast_ref(), Some(paned.upcast_ref()));
        paned.set_start_child(Some(&old));
        paned.set_end_child(Some(&new));
        new.grab_focus();
    }

    /// Removes a pane whose process ended or that the user closed, giving its
    /// space to its neighbour. Closes the tab with its last pane.
    pub fn remove_pane(&self, pane: &Pane) {
        let Some(paned) = pane.parent().and_downcast::<gtk::Paned>() else {
            if let Some(window) = self.root().and_downcast::<Window>() {
                window.close_tab(self);
            }
            return;
        };
        let sibling = if paned.start_child().as_ref() == Some(pane.upcast_ref()) {
            paned.end_child()
        } else {
            paned.start_child()
        };
        let had_focus = self.active_pane().as_ref() == Some(pane);
        paned.set_start_child(gtk::Widget::NONE);
        paned.set_end_child(gtk::Widget::NONE);
        self.replace(paned.upcast_ref(), sibling.as_ref());
        if had_focus && let Some(next) = self.panes().first() {
            self.set_active_pane(next);
            next.grab_focus();
        }
    }

    /// Moves the focus to the pane after the active one.
    pub fn focus_next_pane(&self) {
        let panes = self.panes();
        let active = self.active_pane();
        let index = panes.iter().position(|pane| Some(pane) == active.as_ref()).unwrap_or(0);
        if let Some(next) = panes.get((index + 1) % panes.len().max(1)) {
            next.grab_focus();
        }
    }

    pub fn is_busy(&self) -> bool {
        let transferring = self.imp().files.get().is_some_and(FilePanel::is_transferring);
        transferring || self.panes().iter().any(Pane::is_busy)
    }

    /// Shows or hides the file panel, creating it the first time.
    pub fn toggle_files(&self) {
        let imp = self.imp();
        let Some(connection) = self.server() else { return };
        if let Some(files) = imp.files.get() {
            files.set_visible(!files.is_visible());
            return;
        }
        let context = imp.context.get().expect("set at creation");
        let files = FilePanel::new(context, connection);
        self.set_child(gtk::Widget::NONE);
        let paned = gtk::Paned::builder()
            .start_child(&imp.terminals)
            .end_child(&files)
            .resize_end_child(false)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .position((self.width() - 420).max(300))
            .build();
        self.set_child(Some(&paned));
        imp.files.set(files).expect("created once");
        self.grab_focus();
    }

    #[cfg(feature = "dev-hooks")]
    pub fn files(&self) -> &FilePanel {
        self.imp().files.get().expect("the file panel is open")
    }

    fn replace(&self, old: &gtk::Widget, new: Option<&gtk::Widget>) {
        match old.parent().and_downcast::<gtk::Paned>() {
            Some(parent) if parent.start_child().as_ref() == Some(old) => {
                parent.set_start_child(new);
            }
            Some(parent) => parent.set_end_child(new),
            None => self.imp().terminals.set_child(new),
        }
    }
}
