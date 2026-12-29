mod menu;
mod multi_exec;
mod sidebar_width;
mod split_view;
mod tab_numbers;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};
use vte::prelude::*;

use split_view::{Slot, tab_of};

use super::context::Context;
use super::pane::{Pane, Target, Zoom};
use super::popups::Popup;
use super::tab::Tab;
use super::{about, incus_editor, preferences, session_editor, shortcuts, sidebar::Sidebar};
use crate::app_info;
use crate::session::{IncusHost, Session, folders};
use crate::ssh::Connection;

/// The size at which `adw::StatusPage` shows its icon.
const EMPTY_PAGE_ICON_SIZE: i32 = 128;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Window {
        pub context: OnceCell<Rc<Context>>,
        pub tabs: adw::TabView,
        pub tab_bar: adw::TabBar,
        /// The selected tab, several of them, or a note when there are none.
        pub pages: gtk::Stack,
        /// Holds the cells while several tabs are shown.
        pub split_view: adw::Bin,
        pub is_split: Cell<bool>,
        /// The tabs in the cells, in that order.
        pub shown: RefCell<Vec<adw::TabPage>>,
        pub cells: RefCell<Vec<split_view::Cell>>,
        /// Tabs are being moved between cells.
        pub is_arranging: Cell<bool>,
        /// What is entered in one terminal goes to all in the cells.
        pub is_multi_exec: Cell<bool>,
        /// That is happening right now.
        pub is_copying: Cell<bool>,
        /// The side panel as it was last seen; see `watch_sidebar`.
        pub known_sidebar: Cell<(bool, bool)>,
        /// It is changing, which must not take the keyboard from the terminals.
        pub holds_keyboard_until: Cell<Option<std::time::Instant>>,
        /// Selecting a tab must not move the keyboard to its terminal.
        pub keeps_focus: Cell<bool>,
        pub empty: adw::StatusPage,
        /// The button in that note.
        pub first_tab: gtk::Button,
        pub sidebar: OnceCell<Sidebar>,
        pub split: adw::OverlaySplitView,
        /// Shown while an SSH tab is selected.
        pub files_button: gtk::Button,
        /// Shown in the split view; small windows have no space to spare.
        pub multi_exec_button: gtk::ToggleButton,
        /// The user already agreed to close everything.
        pub close_confirmed: Cell<bool>,
        /// Open dialogs, the newest last.
        pub popups: RefCell<Vec<Popup>>,
        /// What had the keyboard before the first of them opened.
        pub focus: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "MXtermWindow";
        type Type = super::Window;
        type ParentType = adw::ApplicationWindow;
    }

    impl ObjectImpl for Window {}
    impl WidgetImpl for Window {}
    impl WindowImpl for Window {
        fn close_request(&self) -> glib::Propagation {
            let window = self.obj();
            if self.close_confirmed.get() {
                window.close_all_popups();
                return self.parent_close_request();
            }
            if window.close_newest_popup() {
                return glib::Propagation::Stop;
            }
            let busy = window.tabs().iter().filter(|tab| tab.is_busy()).count();
            let body = match busy {
                _ if window.sidebar().is_changing_containers() => {
                    "Containers are still being changed. Those that are waiting will be left as \
                     they are."
                }
                0 => return self.parent_close_request(),
                1 => "A tab is still running something.",
                _ => "Several tabs are still running something.",
            };
            window.confirm_close("Close Window?", body, {
                let window = window.clone();
                move |confirmed| {
                    if confirmed {
                        window.imp().close_confirmed.set(true);
                        window.close();
                    }
                }
            });
            glib::Propagation::Stop
        }
    }
    impl ApplicationWindowImpl for Window {}
    impl AdwApplicationWindowImpl for Window {}
}

glib::wrapper! {
    pub struct Window(ObjectSubclass<imp::Window>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Window {
    pub fn new(app: &adw::Application, context: &Rc<Context>) -> Self {
        let window: Self = glib::Object::builder()
            .property("application", app)
            .property("title", app_info::DISPLAY_NAME)
            .property("default-width", 1100)
            .property("default-height", 700)
            .build();
        assert!(window.imp().context.set(context.clone()).is_ok(), "set once");
        window.build_layout();
        window.connect_tabs();
        window.install_actions();
        window.connect_is_active_notify(Self::return_to_popup);
        if let Some(problem) = context.config_problem() {
            window.show_message("Settings Could Not Be Read", &problem);
        }
        window
    }

    pub fn context(&self) -> &Rc<Context> {
        self.imp().context.get().expect("set in new()")
    }

    pub(super) fn imp_popups(&self) -> &RefCell<Vec<Popup>> {
        &self.imp().popups
    }

    pub(super) fn imp_focus(&self) -> &RefCell<Option<glib::WeakRef<gtk::Widget>>> {
        &self.imp().focus
    }

    fn build_layout(&self) {
        let imp = self.imp();
        let header = adw::HeaderBar::new();
        header.pack_start(
            &gtk::Button::builder()
                .icon_name("sidebar-show-symbolic")
                .tooltip_text("Show or Hide Sessions (F9)")
                .action_name("win.toggle-sidebar")
                .build(),
        );
        header.pack_start(
            &gtk::Button::builder()
                .icon_name("tab-new-symbolic")
                .tooltip_text("New Tab")
                .action_name("win.new-tab")
                .build(),
        );
        header.pack_end(&self.main_menu_button());
        header.pack_end(
            &gtk::ToggleButton::builder()
                .icon_name("view-grid-symbolic")
                .tooltip_text("Show Several Tabs at Once (Ctrl+Shift+G)")
                .action_name("win.split-view")
                .build(),
        );
        let multi_exec = &imp.multi_exec_button;
        multi_exec.set_icon_name("input-keyboard-symbolic");
        multi_exec.set_tooltip_text(Some("Type in All Visible Terminals (Ctrl+Shift+M)"));
        multi_exec.set_action_name(Some("win.multi-exec"));
        multi_exec.set_visible(false);
        header.pack_end(multi_exec);
        imp.files_button.set_icon_name("folder-remote-symbolic");
        imp.files_button.set_tooltip_text(Some("Show or Hide Files on the Server (Ctrl+Shift+B)"));
        imp.files_button.set_action_name(Some("win.toggle-files"));
        imp.files_button.set_visible(false);
        header.pack_end(&imp.files_button);
        let layout = adw::ToolbarView::new();
        layout.add_top_bar(&header);
        imp.tab_bar.set_view(Some(&imp.tabs));
        layout.add_top_bar(&imp.tab_bar);
        imp.first_tab.set_label("New Tab");
        imp.first_tab.set_action_name(Some("win.new-tab"));
        imp.first_tab.set_halign(gtk::Align::Center);
        imp.first_tab.add_css_class("pill");
        // The same as in the About window, and below it what to do next.
        imp.empty.set_title(app_info::DISPLAY_NAME);
        let about = format!("{} {}\n{}", about::version(), about::author(), app_info::URL);
        imp.empty.set_description(Some(&glib::markup_escape_text(&about)));
        let next = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(12)
            .build();
        next.append(&about::label("No Open Terminals", "title-4"));
        next.append(&about::label(
            "Double-click a saved session, or open a local shell in a new tab.",
            "body",
        ));
        imp.first_tab.set_margin_top(18);
        next.append(&imp.first_tab);
        imp.empty.set_child(Some(&next));
        imp.pages.add_named(&imp.tabs, Some("tabs"));
        self.add_split_view_shortcuts();
        self.add_lock_clicks();
        imp.pages.add_named(&imp.split_view, Some("split"));
        imp.pages.add_named(&imp.empty, Some("empty"));
        layout.set_content(Some(&imp.pages));
        let sidebar = Sidebar::new(self.context());
        self.add_sidebar(&sidebar);
        imp.split.set_content(Some(&layout));
        imp.sidebar.set(sidebar).expect("built once");
        self.watch_sidebar();
        self.set_content(Some(&imp.split));
        // Narrow windows give the terminal all the space.
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            700.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&imp.split, "collapsed", Some(&true.to_value()));
        self.add_breakpoint(narrow);
    }

    fn connect_tabs(&self) {
        let tabs = &self.imp().tabs;
        // The other tab view shortcuts, such as Ctrl+Home, belong to programs
        // running in the terminal.
        tabs.set_shortcuts(
            adw::TabViewShortcuts::CONTROL_TAB
                | adw::TabViewShortcuts::CONTROL_SHIFT_TAB
                | adw::TabViewShortcuts::CONTROL_PAGE_UP
                | adw::TabViewShortcuts::CONTROL_PAGE_DOWN
                | adw::TabViewShortcuts::ALT_DIGITS
                | adw::TabViewShortcuts::ALT_ZERO,
        );
        tabs.connect_close_page(clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |tabs, page| {
                let busy = tab_of(page).is_some_and(|tab| tab.is_busy());
                if busy {
                    let (tabs, page) = (tabs.clone(), page.clone());
                    window.confirm_close(
                        "Close Tab?",
                        "Something is still running in it.",
                        clone!(
                            #[weak]
                            window,
                            move |confirmed| {
                                if confirmed {
                                    window.tab_leaves(&page);
                                }
                                tabs.close_page_finish(&page, confirmed);
                            }
                        ),
                    );
                } else {
                    window.tab_leaves(page);
                    tabs.close_page_finish(page, true);
                }
                glib::Propagation::Stop
            }
        ));
        tabs.connect_page_attached(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, page, _| {
                // Its number was for the window it came from.
                if let Some(tab) = tab_of(page) {
                    tab.set_number(0);
                }
                window.number_tabs();
                window.tab_arrived();
                // It may have been locked in the window it came from.
                window.shield_locked();
            }
        ));
        tabs.connect_page_reordered(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _| window.tab_moved()
        ));
        tabs.connect_page_detached(clone!(
            #[weak(rename_to = window)]
            self,
            move |tabs, page, _| {
                window.tab_leaves(page);
                window.number_tabs();
                window.tabs_changed();
                // The window stays, for the saved sessions.
                if tabs.n_pages() == 0 {
                    window.show_empty_page();
                }
            }
        ));
        tabs.connect_selected_page_notify(clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                window.follow_selected_tab();
                let tab = window.active_tab();
                window.imp().files_button.set_visible(tab.as_ref().and_then(Tab::server).is_some());
                window.set_title(Some(&title(tab.as_ref().and_then(Tab::target))));
                if let (Some(tab), false) = (tab, window.imp().keeps_focus.get()) {
                    tab.grab_focus();
                }
            }
        ));
    }

    fn show_empty_page(&self) {
        let imp = self.imp();
        // Only drawn now, because most windows never need it.
        match about::icon(EMPTY_PAGE_ICON_SIZE, self.scale_factor()) {
            Ok(icon) => imp.empty.set_paintable(Some(&icon)),
            Err(why) => eprintln!("the icon could not be drawn: {why}"),
        }
        imp.first_tab.grab_focus();
    }

    pub fn tabs(&self) -> Vec<Tab> {
        let tabs = &self.imp().tabs;
        (0..tabs.n_pages()).filter_map(|i| tab_of(&tabs.nth_page(i))).collect()
    }

    pub fn active_tab(&self) -> Option<Tab> {
        tab_of(&self.imp().tabs.selected_page()?)
    }

    pub fn active_pane(&self) -> Option<Pane> {
        self.active_tab()?.active_pane()
    }

    pub fn new_local_tab(&self) {
        let tab = Tab::local(self.context(), self.active_pane().as_ref());
        self.add_tab(&tab);
    }

    pub fn open_session(&self, id: &str) {
        let Some(session) = self.context().session(id) else { return };
        match Connection::new(session) {
            Ok(connection) => self.open_target(Target::Server(Rc::new(connection))),
            Err(error) => self.show_message("Could Not Connect", &error.to_string()),
        }
    }

    pub fn open_target(&self, target: Target) {
        self.add_tab(&Tab::connected(self.context(), target));
        if self.imp().split.is_collapsed() {
            self.imp().split.set_show_sidebar(false);
        }
    }

    fn delete_session(&self, id: &str) {
        let session = self.context().session(id);
        let Some(session) = session else { return };
        let used_by = self.context().config().incus.iter().find_map(|host| {
            (host.session.as_ref() == Some(&session.id)).then(|| host.name.clone())
        });
        if let Some(host) = used_by {
            let body =
                format!("The Incus connection “{host}” uses it. Delete or change that first.");
            self.show_message("Session Is in Use", &body);
            return;
        }
        let body = format!("“{}” and its saved password will be removed.", session.name);
        self.confirm("Delete Session?", &body, "Delete", {
            let window = self.clone();
            move |confirmed| {
                if !confirmed {
                    return;
                }
                glib::spawn_future_local(async move {
                    if let Err(why) = window.context().delete_session(&session).await {
                        window.show_message("Session Was Not Fully Deleted", &why);
                    }
                });
            }
        });
    }

    fn duplicate_session(&self, id: &str) {
        let session = self.context().session(id);
        let Some(mut session) = session else { return };
        session.id = Session::new_id();
        session.name += " (copy)";
        // Passwords belong to one session and are never copied.
        session.password_saved = false;
        if let Err(why) = self.context().save_session(session) {
            self.show_message("Session Was Not Saved", &why);
        }
    }

    fn edit_session(&self, id: &str) {
        let session = self.context().session(id);
        if let Some(session) = session {
            session_editor::open(self, self.context(), session);
        }
    }

    fn new_session(&self, folder: &str) {
        let (id, folder) = (Session::new_id(), folder.to_owned());
        session_editor::open(self, self.context(), Session { id, folder, ..Session::default() });
    }

    fn new_incus_host(&self, folder: &str, session: Option<&str>) {
        let host = IncusHost {
            id: Session::new_id(),
            folder: folder.to_owned(),
            session: session.map(str::to_owned),
            ..IncusHost::default()
        };
        incus_editor::open(self, self.context(), host);
    }

    fn incus_host(&self, id: &str) -> Option<IncusHost> {
        self.context().config().incus.iter().find(|host| host.id == id).cloned()
    }

    fn delete_incus_host(&self, id: &str) {
        let Some(host) = self.incus_host(id) else { return };
        let body = format!("“{}” will be removed. Its containers are not touched.", host.name);
        self.confirm("Delete Incus Connection?", &body, "Delete", {
            let window = self.clone();
            move |confirmed| {
                if !confirmed {
                    return;
                }
                let deleted = window.context().change(|config| {
                    config.incus.retain(|known| known.id != host.id);
                    Ok(())
                });
                if let Err(why) = deleted {
                    window.show_message("Incus Connection Was Not Deleted", &why);
                }
            }
        });
    }

    fn delete_folder(&self, folder: &str) {
        let parent = folders::parent(folder).to_owned();
        let place = if parent.is_empty() { "the top level" } else { parent.as_str() };
        let body = format!("Everything in “{folder}” is kept and moves to {place}.");
        let is_empty = !self.context().config().filled_folders().contains(folder);
        let delete = {
            let (window, folder) = (self.clone(), folder.to_owned());
            move |confirmed: bool| {
                if !confirmed {
                    return;
                }
                let deleted =
                    window.context().change(|config| config.move_folder(&folder, &parent));
                if let Err(why) = deleted {
                    window.show_message("Folder Was Not Deleted", &why);
                }
            }
        };
        if is_empty {
            delete(true);
        } else {
            self.confirm("Delete Folder?", &body, "Delete", delete);
        }
    }

    #[cfg(feature = "dev-hooks")]
    pub fn close_without_asking(&self) {
        self.imp().close_confirmed.set(true);
        self.close();
    }

    #[cfg(feature = "dev-hooks")]
    pub async fn save_password_for_test(&self, id: &str, password: &str) {
        let find = |session: &&Session| session.id == id;
        let mut session = self.context().config().sessions.iter().find(find).unwrap().clone();
        let password = zeroize::Zeroizing::new(password.to_owned());
        let vault = self.context().vault();
        match vault.save(id, &session.password_binding(), password).await {
            Ok(()) => println!("password saved"),
            Err(error) => println!("password not saved: {error}"),
        }
        session.password_saved = true;
        self.context().save_session(session).unwrap();
    }

    pub fn sidebar(&self) -> &Sidebar {
        self.imp().sidebar.get().expect("set in new()")
    }

    pub fn all(app: &impl IsA<gtk::Application>) -> Vec<Self> {
        app.windows().into_iter().filter_map(|window| window.downcast().ok()).collect()
    }

    fn add_tab(&self, tab: &Tab) {
        let tabs = &self.imp().tabs;
        let page = tabs.append(&Slot::new(tab));
        tab.bind_property("title", &page, "title").sync_create().build();
        if let Some(target) = tab.target() {
            let icon = match target {
                Target::Server(_) => "network-server-symbolic",
                Target::Container { .. } => "package-x-generic-symbolic",
            };
            page.set_icon(Some(&gio::ThemedIcon::new(icon)));
        }
        tabs.set_selected_page(&page);
        tab.grab_focus();
    }

    pub fn close_tab(&self, tab: &Tab) {
        let tabs = &self.imp().tabs;
        let mut pages = (0..tabs.n_pages()).map(|index| tabs.nth_page(index));
        if let Some(page) = pages.find(|page| tab_of(page).as_ref() == Some(tab)) {
            tabs.close_page(&page);
        }
    }

    fn close_active_pane(&self) {
        let Some((tab, pane)) = self.active_tab().zip(self.active_pane()) else { return };
        // With a single pane, the tab's own confirmation applies.
        if tab.panes().len() == 1 {
            self.close_tab(&tab);
        } else if pane.is_busy() {
            self.confirm_close("Close Terminal?", "Something is still running in it.", {
                move |confirmed| {
                    if confirmed {
                        tab.remove_pane(&pane);
                    }
                }
            });
        } else {
            tab.remove_pane(&pane);
        }
    }

    fn install_actions(&self) {
        let add = |name: &str, run: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| run(&window)
            ));
            self.add_action(&action);
        };
        add("new-tab", Self::new_local_tab);
        // Only with two tabs or more; see `tabs_changed`.
        let split_view = gio::SimpleAction::new_stateful("split-view", None, &false.to_variant());
        split_view.set_enabled(false);
        split_view.connect_activate(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _| window.toggle_split_view()
        ));
        self.add_action(&split_view);
        // Only in the split view; see `tabs_changed`.
        let multi_exec = gio::SimpleAction::new_stateful("multi-exec", None, &false.to_variant());
        multi_exec.set_enabled(false);
        multi_exec.connect_activate(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _| window.toggle_multi_exec()
        ));
        self.add_action(&multi_exec);
        // Only while multi-execution is on.
        add("lock-view", |w| {
            if let Some(tab) = w.active_tab() {
                w.toggle_lock(&tab);
            }
        });
        self.end_multi_exec();
        add("next-tab", Self::go_to_next_tab);
        add("previous-tab", Self::go_to_previous_tab);
        add("close-pane", Self::close_active_pane);
        // Never while it is connected, which would log in a second time.
        add("reconnect", |w| {
            if let Some(pane) = w.active_pane().filter(Pane::is_disconnected) {
                pane.reconnect();
            }
        });
        add("split-right", |w| w.split(gtk::Orientation::Horizontal));
        add("split-down", |w| w.split(gtk::Orientation::Vertical));
        add("next-pane", |w| {
            if let Some(tab) = w.active_tab() {
                tab.focus_next_pane();
            }
        });
        add("toggle-sidebar", |w| {
            let split = &w.imp().split;
            split.set_show_sidebar(!split.shows_sidebar());
        });
        add("toggle-files", |w| {
            if let Some(tab) = w.active_tab() {
                tab.toggle_files();
            }
        });
        add("new-session", |w| w.new_session(""));
        add("new-incus-host", |w| w.new_incus_host("", None));
        add("new-folder", |w| super::folders::create(w, ""));
        let add_with_text = |name: &str, run: fn(&Self, &str)| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(clone!(
                #[weak(rename_to = window)]
                self,
                move |_, id| {
                    if let Some(id) = id.and_then(glib::Variant::str) {
                        run(&window, id);
                    }
                }
            ));
            self.add_action(&action);
        };
        add_with_text("open-session", Self::open_session);
        add_with_text("edit-session", Self::edit_session);
        add_with_text("duplicate-session", Self::duplicate_session);
        add_with_text("delete-session", Self::delete_session);
        add_with_text("new-session-in", Self::new_session);
        add_with_text("new-incus-host-in", |w, folder| w.new_incus_host(folder, None));
        add_with_text("new-incus-host-for", |w, id| {
            if let Some(session) = w.context().session(id) {
                w.new_incus_host(&session.folder, Some(id));
            }
        });
        add_with_text("refresh-incus-host", |w, id| w.sidebar().load_host(id));
        add_with_text("edit-incus-host", |w, id| {
            if let Some(host) = w.incus_host(id) {
                incus_editor::open(w, w.context(), host);
            }
        });
        add_with_text("delete-incus-host", Self::delete_incus_host);
        add_with_text("toggle-container", |w, id| w.sidebar().toggle_container(id));
        add_with_text("start-containers", |w, id| w.sidebar().start_containers(id));
        add_with_text("stop-containers", |w, id| w.sidebar().stop_containers(id));
        add_with_text("delete-container", |w, id| w.sidebar().delete_container(id));
        add_with_text("move-to-group", |w, id| w.sidebar().move_to_group(id));
        add_with_text("new-group", |w, id| w.sidebar().new_group(id));
        add_with_text("start-group", |w, id| w.sidebar().start_group(id));
        add_with_text("stop-group", |w, id| w.sidebar().stop_group(id));
        add_with_text("rename-group", |w, id| w.sidebar().rename_group(id));
        add_with_text("remove-group", |w, id| w.sidebar().remove_group(id));
        add_with_text("new-folder-in", super::folders::create);
        add_with_text("rename-folder", super::folders::rename);
        add_with_text("delete-folder", Self::delete_folder);
        add("copy", |w| w.with_pane(|p| _ = p.copy_selection()));
        add("paste", |w| {
            if let Some(pane) = w.input_pane() {
                pane.terminal().paste_clipboard();
            }
        });
        add("select-all", |w| w.with_pane(|p| p.terminal().select_all()));
        add("find", |w| w.with_pane(Pane::find));
        add("save-text", |w| w.with_pane(Pane::save_text));
        add("clear-scrollback", |w| w.with_pane(Pane::clear_scrollback));
        add("zoom-in", |w| w.with_pane(|p| p.zoom(Zoom::In)));
        add("zoom-out", |w| w.with_pane(|p| p.zoom(Zoom::Out)));
        add("zoom-reset", |w| w.with_pane(|p| p.zoom(Zoom::Reset)));
        // Pressing its keys again must not stack a second copy.
        add("preferences", |w| {
            if !w.has_popup() {
                preferences::show(w, w.context());
            }
        });
        add("shortcuts", shortcuts::show);
        // The same for F1.
        add("about", |w| {
            if !w.has_popup() {
                _ = about::show(w);
            }
        });
    }

    fn with_pane(&self, run: impl FnOnce(&Pane)) {
        if let Some(pane) = self.active_pane() {
            run(&pane);
        }
    }

    fn split(&self, orientation: gtk::Orientation) {
        if let Some(tab) = self.active_tab() {
            self.end_multi_exec();
            tab.split(orientation);
        }
    }

    pub fn show_message(&self, heading: &str, body: &str) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("ok", "OK");
        self.show_popup(&dialog);
    }

    fn confirm_close(&self, heading: &str, body: &str, done: impl FnOnce(bool) + 'static) {
        self.confirm(heading, body, "Close", done);
    }

    /// Asks before something that cannot be undone.
    pub fn confirm(
        &self,
        heading: &str,
        body: &str,
        action: &str,
        done: impl FnOnce(bool) + 'static,
    ) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_responses(&[("cancel", "Cancel"), ("go", action)]);
        dialog.set_response_appearance("go", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("go"));
        dialog.set_close_response("cancel");
        self.ask(&dialog, move |response| done(response == "go"));
    }
}

/// Shown in the title bar and in the desktop's window overview.
fn title(target: Option<&Target>) -> String {
    let app = app_info::DISPLAY_NAME;
    match target {
        None => app.to_owned(),
        Some(Target::Container { name, server: Some(server) }) => {
            format!("{app} - {name} on {}", server.session.name)
        }
        Some(target) => format!("{app} - {}", target.title()),
    }
}
