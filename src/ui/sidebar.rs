//! The tree of saved connections: SSH sessions, and Incus hosts with their
//! containers, arranged in folders.

mod changes;
mod groups;

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};

use super::context::Context;
use super::pane::Target;
use super::window::Window;
use crate::incus::{self, Container, Failure};
use crate::session::folders::{self, Tree};
use crate::session::{IncusHost, Session};
use crate::ssh::{self, Connection};

const INDENT: i32 = 18;

const FOLDER_MENU: &[(&str, &str)] = &[
    ("New SSH Session…", "win.new-session-in"),
    ("New Incus Connection…", "win.new-incus-host-in"),
    ("New Folder…", "win.new-folder-in"),
    ("Rename or Move…", "win.rename-folder"),
    ("Delete…", "win.delete-folder"),
];

/// Whether pointing at a row of the list shows a tooltip. Off, because they only
/// repeat what the row says. To remove them for good, delete this, `row_tooltip`
/// and its uses.
const SHOW_ROW_TOOLTIPS: bool = false;

fn row_tooltip(widget: &impl IsA<gtk::Widget>, text: &str) {
    widget.set_tooltip_text(SHOW_ROW_TOOLTIPS.then_some(text));
}

/// They work while a container's row has the keyboard.
pub const TOGGLE_CONTAINER_KEY: &str = "<Ctrl>s";
pub const DELETE_CONTAINER_KEY: &str = "Delete";
pub const GROUP_CONTAINERS_KEY: &str = "<Ctrl>g";

/// A row that can be moved into a folder.
#[derive(Clone)]
pub enum Item {
    Session(String),
    IncusHost(String),
    Folder(String),
}

/// What the sidebar knows about an Incus host. Lasts as long as the window.
#[derive(Default)]
pub struct HostState {
    is_open: bool,
    is_loading: bool,
    /// Something changed while loading, so the result may be out of date.
    is_stale: bool,
    /// Names of the containers being started, stopped or deleted, or waiting for it.
    busy: HashSet<String>,
    queue: Rc<changes::Queue>,
    /// The last list received, kept while a new one is fetched.
    containers: Vec<Container>,
    problem: Option<String>,
    /// Shared by the list and every container opened from it.
    connection: Option<Rc<Connection>>,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Sidebar {
        pub context: OnceCell<Rc<Context>>,
        pub list: gtk::ListBox,
        pub search: gtk::SearchEntry,
        pub pages: gtk::Stack,
        /// The rows of containers, with the host and name of each.
        pub container_rows: RefCell<Vec<(gtk::ListBoxRow, (String, String))>>,
        /// Paths of folders, and groups as given by `group_key`.
        pub collapsed: RefCell<HashSet<String>>,
        pub hosts: RefCell<HashMap<String, HostState>>,
        /// Opens the first match of a search.
        pub first: RefCell<Option<Box<dyn Fn()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sidebar {
        const NAME: &'static str = "MXtermSidebar";
        type Type = super::Sidebar;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for Sidebar {}
    impl WidgetImpl for Sidebar {}
    impl BinImpl for Sidebar {}
}

glib::wrapper! {
    pub struct Sidebar(ObjectSubclass<imp::Sidebar>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Sidebar {
    pub fn new(context: &Rc<Context>) -> Self {
        let sidebar: Self = glib::Object::new();
        let imp = sidebar.imp();
        assert!(imp.context.set(context.clone()).is_ok(), "set once");

        let header =
            adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("Sessions", "")).build();
        // The first items are about what is new in it.
        let add = menu(&FOLDER_MENU[..3], "");
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("list-add-symbolic")
                .tooltip_text("Add")
                .menu_model(&add)
                .build(),
        );
        imp.search.set_placeholder_text(Some("Search sessions"));
        imp.search.set_margin_start(9);
        imp.search.set_margin_end(9);
        imp.search.set_margin_bottom(6);
        imp.search.connect_search_changed(clone!(
            #[weak]
            sidebar,
            move |_| sidebar.refresh()
        ));
        // Enter in the search box connects to the first match.
        imp.search.connect_activate(clone!(
            #[weak]
            sidebar,
            move |search| {
                if search.text().is_empty() {
                    return;
                }
                // The list follows the text with a short delay.
                sidebar.refresh();
                let first = sidebar.imp().first.take();
                if let Some(open) = first {
                    open();
                }
            }
        ));

        imp.list.add_css_class("navigation-sidebar");
        // Rows handle clicks and Enter themselves: folders open with one click,
        // sessions with two.
        imp.list.set_activate_on_single_click(false);
        // Several containers can be changed or put in a group together.
        imp.list.set_selection_mode(gtk::SelectionMode::Multiple);
        // Below the last row is the top level.
        imp.list.add_controller(sidebar.drop_target(""));
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&imp.list)
            .build();
        let empty = adw::StatusPage::builder()
            .icon_name("network-server-symbolic")
            .title("No Sessions")
            .css_classes(["compact"])
            .build();
        imp.pages.add_named(&scroller, Some("list"));
        imp.pages.add_named(&empty, Some("empty"));

        let layout = adw::ToolbarView::new();
        layout.add_top_bar(&header);
        layout.add_top_bar(&imp.search);
        layout.set_content(Some(&imp.pages));
        sidebar.set_child(Some(&layout));
        sidebar.refresh();
        sidebar
    }

    fn context(&self) -> &Rc<Context> {
        self.imp().context.get().expect("set in new()")
    }

    fn window(&self) -> Option<Window> {
        self.root().and_downcast()
    }

    /// Rebuilds the list from the configuration and the search text.
    pub fn refresh(&self) {
        let imp = self.imp();
        let query = imp.search.text().to_lowercase();
        let searching = !query.is_empty();
        let tree = {
            let config = self.context().config();
            let mut hosts = imp.hosts.borrow_mut();
            hosts.retain(|id, _| config.incus.iter().any(|host| host.id == *id));
            Tree::new(&config, searching, |id, text| {
                text.to_string().to_lowercase().contains(&query)
                    || hosts.get(id).is_some_and(|state| {
                        state.containers.iter().any(|container| container.name.contains(&query))
                    })
            })
        };
        let selected = self.selected_containers();
        // Rebuilding must not throw the keyboard out of the list.
        let focus = self.root().and_then(|root| root.focus());
        let focused = focus
            .filter(|widget| widget.is_ancestor(&imp.list))
            .and_then(|_| imp.list.focus_child().and_downcast::<gtk::ListBoxRow>())
            .map(|row| {
                let rows = imp.container_rows.borrow();
                let container = rows.iter().find(|(known, _)| *known == row);
                (row.index(), container.map(|(_, container)| container.clone()))
            });
        imp.first.replace(None);
        imp.container_rows.take();
        imp.list.remove_all();
        let page = if tree.is_empty() && !searching { "empty" } else { "list" };
        imp.pages.set_visible_child_name(page);
        self.add_rows(&tree, 0, &query);
        let rows = imp.container_rows.borrow().clone();
        for (row, _) in rows.iter().filter(|(_, container)| selected.contains(container)) {
            imp.list.select_row(Some(row));
        }
        // A container may have moved to another place in the list.
        let row = focused.and_then(|(index, container)| {
            let moved = rows.iter().find(|(_, known)| Some(known) == container.as_ref());
            moved.map(|(row, _)| row.clone()).or_else(|| imp.list.row_at_index(index))
        });
        if let Some(row) = row {
            row.grab_focus();
        }
    }

    fn add_rows(&self, tree: &Tree, depth: i32, query: &str) {
        let list = &self.imp().list;
        for (path, content) in tree.folders.values() {
            let is_open = !query.is_empty() || !self.imp().collapsed.borrow().contains(path);
            list.append(&self.folder_row(path, is_open, depth));
            if is_open {
                self.add_rows(content, depth + 1, query);
            }
        }
        for session in &tree.sessions {
            list.append(&self.session_row(session, depth));
        }
        for host in &tree.hosts {
            self.add_host_rows(host, depth, query);
        }
    }

    fn add_host_rows(&self, host: &IncusHost, depth: i32, query: &str) {
        let list = &self.imp().list;
        let hosts = self.imp().hosts.borrow();
        let unknown = HostState::default();
        let state = hosts.get(&host.id).unwrap_or(&unknown);
        // A search shows the containers it found, or all if it found the host.
        let mut found: Vec<&Container> = Vec::new();
        if !query.is_empty() {
            found.extend(state.containers.iter().filter(|container| {
                container.name.contains(query)
                    || host.group_of(&container.name).to_lowercase().contains(query)
            }));
        }
        let is_open = state.is_open || !found.is_empty();
        list.append(&self.host_row(host, state, is_open, depth));
        if !is_open {
            return;
        }
        if found.is_empty() {
            found.extend(&state.containers);
        }
        let add = |container: &Container, group: &str, depth| {
            let is_busy = state.busy.contains(&container.name);
            let row = self.container_row(&host.id, group, container, is_busy, depth);
            list.append(&row);
            let container = (host.id.clone(), container.name.clone());
            self.imp().container_rows.borrow_mut().push((row, container));
        };
        for group in host.groups.iter().filter(|_| !state.containers.is_empty()) {
            let mut members =
                found.iter().filter(|c| host.group_of(&c.name) == group.name).peekable();
            if !query.is_empty() && members.peek().is_none() {
                continue;
            }
            let key = groups::group_key(&host.id, &group.name);
            let is_open = !query.is_empty() || !self.imp().collapsed.borrow().contains(&key);
            list.append(&self.group_row(&host.id, &group.name, is_open, depth + 1));
            if is_open {
                members.for_each(|container| add(container, &group.name, depth + 2));
            }
        }
        for container in found.iter().filter(|c| host.group_of(&c.name).is_empty()) {
            add(container, "", depth + 1);
        }
        if let Some(problem) = &state.problem {
            list.append(&note_row(problem, depth + 1));
        } else if state.is_loading && found.is_empty() {
            list.append(&note_row("Loading…", depth + 1));
        } else if found.is_empty() {
            list.append(&note_row("No containers", depth + 1));
        }
    }

    fn folder_row(&self, path: &str, is_open: bool, depth: i32) -> gtk::ListBoxRow {
        let content = row_content(depth);
        content.append(&arrow(is_open));
        content.append(&title(folders::name(path), &["heading"]));
        let button = menu_button(FOLDER_MENU, path);
        content.append(&button);
        let row = gtk::ListBoxRow::builder().child(&content).selectable(false).build();
        on_click(
            &row,
            1,
            clone!(
                #[weak(rename_to = sidebar)]
                self,
                #[to_owned]
                path,
                move || sidebar.toggle_collapsed(&path)
            ),
        );
        on_secondary_click(&row, &button);
        row.add_controller(drag_source(Item::Folder(path.to_owned())));
        row.add_controller(self.drop_target(path));
        row
    }

    fn toggle_collapsed(&self, key: &str) {
        {
            let mut collapsed = self.imp().collapsed.borrow_mut();
            if !collapsed.remove(key) {
                collapsed.insert(key.to_owned());
            }
        }
        self.refresh();
    }

    fn session_row(&self, session: &Session, depth: i32) -> gtk::ListBoxRow {
        let content = row_content(depth);
        content.append(&gtk::Image::from_icon_name("network-server-symbolic"));
        // Only the name; a search also finds the address.
        content.append(&title(&session.name, &[]));
        let button = menu_button(
            &[
                ("Connect", "win.open-session"),
                ("Edit…", "win.edit-session"),
                ("Duplicate", "win.duplicate-session"),
                ("Show Incus Containers…", "win.new-incus-host-for"),
                ("Delete…", "win.delete-session"),
            ],
            &session.id,
        );
        content.append(&button);
        let row = gtk::ListBoxRow::builder().child(&content).build();
        let open = clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[strong(rename_to = id)]
            session.id,
            move || {
                if let Some(window) = sidebar.window() {
                    window.open_session(&id);
                }
            }
        );
        self.offer_as_first(open.clone());
        on_click(&row, 2, open);
        on_secondary_click(&row, &button);
        row.add_controller(drag_source(Item::Session(session.id.clone())));
        row
    }

    fn host_row(
        &self,
        host: &IncusHost,
        state: &HostState,
        is_open: bool,
        depth: i32,
    ) -> gtk::ListBoxRow {
        let content = row_content(depth);
        content.append(&arrow(is_open));
        content.append(&gtk::Image::from_icon_name("package-x-generic-symbolic"));
        content.append(&title(&host.name, &[]));
        if state.is_loading {
            content.append(&adw::Spinner::new());
        }
        let button = menu_button(
            &[
                ("Refresh", "win.refresh-incus-host"),
                ("Edit…", "win.edit-incus-host"),
                ("Delete…", "win.delete-incus-host"),
            ],
            &host.id,
        );
        content.append(&button);
        let row = gtk::ListBoxRow::builder().child(&content).selectable(false).build();
        on_click(
            &row,
            1,
            clone!(
                #[weak(rename_to = sidebar)]
                self,
                #[strong(rename_to = id)]
                host.id,
                move || sidebar.toggle_host(&id)
            ),
        );
        on_secondary_click(&row, &button);
        row.add_controller(drag_source(Item::IncusHost(host.id.clone())));
        row.add_controller(self.group_drop_target(&host.id, ""));
        row
    }

    fn container_row(
        &self,
        host: &str,
        group: &str,
        container: &Container,
        is_busy: bool,
        depth: i32,
    ) -> gtk::ListBoxRow {
        let content = row_content(depth);
        let class = if container.is_running { "container-up" } else { "container-down" };
        let dot = gtk::Image::builder()
            .icon_name("media-record-symbolic")
            .pixel_size(10)
            .css_classes([class])
            .build();
        row_tooltip(&dot, &container.status);
        // For screen readers, which cannot tell the colour.
        dot.update_property(&[gtk::accessible::Property::Label(&container.status)]);
        content.append(&dot);
        let name = title(&container.name, &[]);
        content.append(&name);
        if is_busy {
            content.append(&adw::Spinner::new());
        }
        let button = row_menu_button();
        content.append(&button);
        let row = gtk::ListBoxRow::builder().child(&content).build();
        button.set_create_popup_func(clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[weak]
            row,
            #[to_owned]
            host,
            #[strong(rename_to = name)]
            container.name,
            #[strong(rename_to = is_running)]
            container.is_running,
            move |button| {
                // The menu is for the selection only if it was opened on it.
                if !row.is_selected() {
                    sidebar.imp().list.unselect_all();
                    sidebar.imp().list.select_row(Some(&row));
                }
                button.set_menu_model(Some(&sidebar.container_menu(&host, &name, is_running)));
            }
        ));
        let id = format!("{host} {}", container.name).to_variant();
        let shortcuts = gtk::ShortcutController::new();
        for (action, key) in [
            ("win.toggle-container", TOGGLE_CONTAINER_KEY),
            ("win.delete-container", DELETE_CONTAINER_KEY),
            ("win.new-group", GROUP_CONTAINERS_KEY),
        ] {
            let shortcut = gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(key),
                Some(gtk::NamedAction::new(action)),
            );
            shortcut.set_arguments(Some(&id));
            shortcuts.add_shortcut(shortcut);
        }
        row.add_controller(shortcuts);
        row.add_controller(self.container_drag_source(host, &container.name));
        row.add_controller(self.group_drop_target(host, group));
        on_secondary_click(&row, &button);
        let open = clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[to_owned]
            host,
            #[strong(rename_to = name)]
            container.name,
            move || sidebar.open_container(&host, &name)
        );
        if container.is_running {
            self.offer_as_first(open.clone());
        } else {
            name.add_css_class("dim-label");
        }
        on_click(&row, 2, open);
        row
    }

    fn offer_as_first(&self, open: impl Fn() + 'static) {
        self.imp().first.borrow_mut().get_or_insert_with(|| Box::new(open));
    }

    /// Opens a shell in a running container; explains why not in another one.
    pub fn open_container(&self, host: &str, name: &str) {
        let Some(window) = self.window() else { return };
        let target = {
            let hosts = self.imp().hosts.borrow();
            let Some(state) = hosts.get(host) else { return };
            let Some(container) = state.containers.iter().find(|c| c.name == name) else { return };
            container.is_running.then(|| Target::Container {
                name: name.to_owned(),
                server: state.connection.clone(),
            })
        };
        match target {
            Some(target) => window.open_target(target),
            None => window.show_message(
                &format!("“{name}” Is Not Running"),
                "Only running containers can be opened. Start it, then choose Refresh.",
            ),
        }
    }

    fn toggle_host(&self, id: &str) {
        let is_open = {
            let mut hosts = self.imp().hosts.borrow_mut();
            let state = hosts.entry(id.to_owned()).or_default();
            state.is_open = !state.is_open;
            state.is_open
        };
        if is_open {
            self.load_host(id);
        } else {
            self.refresh();
        }
    }

    /// Opens the host and fetches its list of containers.
    pub fn load_host(&self, id: &str) {
        self.imp().hosts.borrow_mut().entry(id.to_owned()).or_default().is_open = true;
        self.fetch(id);
    }

    fn fetch(&self, id: &str) {
        let context = self.context().clone();
        let host = context.config().incus.iter().find(|host| host.id == id).cloned();
        let Some(host) = host else { return };
        {
            let mut hosts = self.imp().hosts.borrow_mut();
            let state = hosts.entry(host.id.clone()).or_default();
            if state.is_loading {
                return;
            }
            state.problem = None;
            let previous = state.connection.clone();
            match connection_for(&context, &host, state.connection.take()) {
                Ok(connection) => {
                    // Containers of another server must not be used on this one.
                    if previous.as_ref().map(Rc::as_ptr) != connection.as_ref().map(Rc::as_ptr) {
                        state.containers.clear();
                    }
                    state.connection = connection;
                    state.is_loading = true;
                }
                Err(why) => {
                    state.containers.clear();
                    state.problem = Some(why);
                }
            }
        }
        self.refresh();
        let connection = match self.imp().hosts.borrow().get(id) {
            Some(state) if state.is_loading => state.connection.clone(),
            _ => return,
        };
        let sidebar = self.downgrade();
        glib::spawn_future_local(async move {
            let result = run_incus(&context, connection.as_deref(), &incus::LIST).await;
            let Some(sidebar) = sidebar.upgrade() else { return };
            let mut is_stale = false;
            // Absent if the host was deleted in the meantime.
            if let Some(state) = sidebar.imp().hosts.borrow_mut().get_mut(&host.id) {
                state.is_loading = false;
                is_stale = std::mem::take(&mut state.is_stale);
                match result {
                    Ok(output) => state.containers = incus::parse_list(&output),
                    Err(failure) => {
                        state.containers.clear();
                        state.problem = Some(failure.why);
                    }
                }
            }
            sidebar.remove_deserted_groups(&host.id);
            sidebar.refresh();
            if is_stale {
                sidebar.fetch(&host.id);
            }
        });
    }

    /// Forgets what was listed, after the host was pointed somewhere else.
    pub fn forget_host(&self, id: &str) {
        self.imp().hosts.borrow_mut().remove(id);
        self.refresh();
    }

    pub fn move_item(&self, item: &Item, folder: &str) {
        let result = self.context().change(|config| {
            match item {
                Item::Session(id) => {
                    if let Some(session) = config.sessions.iter_mut().find(|s| s.id == *id) {
                        session.folder = folder.to_owned();
                    }
                }
                Item::IncusHost(id) => {
                    if let Some(host) = config.incus.iter_mut().find(|h| h.id == *id) {
                        host.folder = folder.to_owned();
                    }
                }
                // Dropped where it was picked up.
                Item::Folder(path) if path == folder => {}
                Item::Folder(path) => {
                    config.move_folder(path, &folders::join(folder, folders::name(path)))?;
                }
            }
            Ok(())
        });
        if let (Err(why), Some(window)) = (result, self.window()) {
            window.show_message("Could Not Move", &why);
        }
    }

    fn drop_target(&self, folder: &str) -> gtk::DropTarget {
        let target =
            gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::MOVE);
        target.connect_drop(clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[to_owned]
            folder,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let Ok(object) = value.get::<glib::BoxedAnyObject>() else { return false };
                let Ok(item) = object.try_borrow::<Item>().map(|item| item.clone()) else {
                    return false;
                };
                let folder = folder.clone();
                // Moving rebuilds the list, which is still handling the drop.
                glib::idle_add_local_once(move || sidebar.move_item(&item, &folder));
                true
            }
        ));
        target
    }

    /// Gives the keyboard to the row with this text.
    #[cfg(feature = "dev-hooks")]
    pub fn focus_row(&self, text: &str) {
        self.row_with(text).grab_focus();
    }

    /// Opens or closes the group.
    #[cfg(feature = "dev-hooks")]
    pub fn toggle_group(&self, host: &str, group: &str) {
        self.toggle_collapsed(&groups::group_key(host, group));
    }

    /// The titles in the menu of the group, in order.
    #[cfg(feature = "dev-hooks")]
    pub fn describe_group_menu(&self, id: &str) -> String {
        let menu = self.group_menu(id);
        let sections = (0..menu.n_items()).filter_map(|i| menu.item_link(i, "section"));
        let titles = sections.flat_map(|section| {
            (0..section.n_items())
                .filter_map(|i| section.item_attribute_value(i, "label", None)?.get::<String>())
                .collect::<Vec<_>>()
        });
        titles.collect::<Vec<_>>().join(" | ")
    }

    #[cfg(feature = "dev-hooks")]
    pub fn select_row(&self, text: &str) {
        self.imp().list.select_row(Some(&self.row_with(text)));
    }

    #[cfg(feature = "dev-hooks")]
    fn row_with(&self, text: &str) -> gtk::ListBoxRow {
        let index = self.describe().lines().position(|line| line.trim() == text);
        let index = index.expect("the row is shown") as i32;
        self.imp().list.row_at_index(index).expect("just found")
    }

    /// The rows as text, indented as shown.
    #[cfg(feature = "dev-hooks")]
    pub fn describe(&self) -> String {
        fn collect(widget: &gtk::Widget, texts: &mut Vec<String>) {
            if widget.is::<gtk::MenuButton>() {
                return;
            }
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                texts.push(label.text().into());
            } else if widget.has_css_class("container-up") {
                texts.push("*".to_owned());
            } else if widget.has_css_class("container-down") {
                texts.push("-".to_owned());
            }
            let mut child = widget.first_child();
            while let Some(widget) = child {
                collect(&widget, texts);
                child = widget.next_sibling();
            }
        }
        let list = &self.imp().list;
        let rows = (0..).map_while(|index| list.row_at_index(index));
        rows.map(|row| {
            let mut texts = Vec::new();
            let content = row.child().expect("every row has content");
            collect(&content, &mut texts);
            let depth = content.margin_start() / INDENT;
            format!("{}{}\n", "  ".repeat(depth as usize), texts.join(" | "))
        })
        .collect()
    }
}

/// The connection to list and open containers with: none for this computer, and
/// the previous one unless the session was changed since.
fn connection_for(
    context: &Context,
    host: &IncusHost,
    previous: Option<Rc<Connection>>,
) -> Result<Option<Rc<Connection>>, String> {
    let Some(id) = &host.session else { return Ok(None) };
    let session = context.session(id).ok_or("The SSH session it uses no longer exists.")?;
    if let Some(connection) = previous.filter(|connection| connection.session == session) {
        return Ok(Some(connection));
    }
    let connection = Connection::new(session).map_err(|error| error.to_string())?;
    Ok(Some(Rc::new(connection)))
}

/// Finds out whether containers can be listed here or on the server of the session.
pub(super) async fn check_incus(context: &Context, session: Option<Session>) -> Result<(), String> {
    let connection = session.map(Connection::new).transpose().map_err(|error| error.to_string())?;
    let result = run_incus(context, connection.as_ref(), &incus::LIST).await;
    result.map(drop).map_err(|failure| failure.why)
}

/// Runs an `incus` command here or on the server, and returns what it printed.
async fn run_incus(
    context: &Context,
    connection: Option<&Connection>,
    command: &[&str],
) -> Result<String, Failure> {
    match connection {
        None => {
            let arguments: Vec<String> = command.iter().map(|&word| word.to_owned()).collect();
            incus::run(&arguments, &[]).await
        }
        Some(connection) => {
            let session = &connection.session;
            session.validate().map_err(|invalid| Failure::unreachable(invalid.to_string()))?;
            let resolved = ssh::resolve(session).await.map_err(Failure::unreachable)?;
            // The ticket is held until the login is over.
            let (_ticket, environment) = context.background_login(session, &resolved).unzip();
            let arguments = ssh::command_arguments(
                session,
                connection.control_path(),
                !resolved.has_keep_alive,
                false,
                command,
            );
            incus::run(&arguments, &environment.unwrap_or_default()).await
        }
    }
}

fn row_content(depth: i32) -> gtk::Box {
    gtk::Box::builder()
        .spacing(9)
        .margin_top(3)
        .margin_bottom(3)
        .margin_start(depth * INDENT)
        .build()
}

fn arrow(is_open: bool) -> gtk::Image {
    gtk::Image::from_icon_name(if is_open { "pan-down-symbolic" } else { "pan-end-symbolic" })
}

/// The name of an entry, which pushes what follows to the end of the row.
fn title(name: &str, classes: &[&str]) -> gtk::Label {
    let title = label(name, classes);
    title.set_hexpand(true);
    title
}

fn note_row(text: &str, depth: i32) -> gtk::ListBoxRow {
    let note = label(text, &["caption", "dim-label"]);
    note.set_wrap(true);
    note.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    note.set_lines(6);
    // Always, because a long problem is cut off in the list.
    note.set_tooltip_text(Some(text));
    let content = row_content(depth);
    content.append(&note);
    gtk::ListBoxRow::builder().child(&content).selectable(false).build()
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .css_classes(classes.to_vec())
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    row_tooltip(&label, text);
    label
}

/// A menu whose actions all get the same `target`.
fn menu(items: &[(&str, &str)], target: &str) -> gio::Menu {
    let menu = gio::Menu::new();
    for (title, action) in items {
        let item = gio::MenuItem::new(Some(title), None);
        item.set_action_and_target_value(Some(action), Some(&target.to_variant()));
        menu.append_item(&item);
    }
    menu
}

/// The menu is only made when it is opened: with hundreds of rows, that would take most of
/// the time and memory of the whole list.
fn menu_button(items: &'static [(&str, &str)], target: &str) -> gtk::MenuButton {
    let button = row_menu_button();
    let target = target.to_owned();
    button.set_create_popup_func(move |button| {
        button.set_menu_model(Some(&menu(items, &target)));
    });
    button
}

fn row_menu_button() -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    row_tooltip(&button, "Menu");
    // Screen readers would otherwise take the name from the tooltip.
    button.update_property(&[gtk::accessible::Property::Label("Menu")]);
    button
}

fn drag_source(item: Item) -> gtk::DragSource {
    let content = gdk::ContentProvider::for_value(&glib::BoxedAnyObject::new(item).to_value());
    gtk::DragSource::builder().actions(gdk::DragAction::MOVE).content(&content).build()
}

/// Runs something on the given number of clicks, and on Enter.
fn on_click(row: &gtk::ListBoxRow, presses: i32, run: impl Fn() + Clone + 'static) {
    // Not while the list is still handling the event: `run` may rebuild it.
    let run = move || {
        glib::idle_add_local_once(run.clone());
    };
    let click = gtk::GestureClick::new();
    // On release, so that a drag does not count as a click.
    click.connect_released({
        let run = run.clone();
        move |_, count, _, _| {
            if count == presses {
                run();
            }
        }
    });
    row.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
            run();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    row.add_controller(keys);
}

fn on_secondary_click(row: &gtk::ListBoxRow, button: &gtk::MenuButton) {
    let secondary = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    secondary.connect_pressed(clone!(
        #[weak]
        button,
        move |_, _, _, _| button.popup()
    ));
    row.add_controller(secondary);
}
