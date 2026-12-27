//! Files on the server, beside the terminals of an SSH tab.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib::{self, BoxedAnyObject, clone};
use gtk::{gdk, gio};

use super::context::Context;
use super::window::Window;
use crate::sftp::{Client, Entry, Error, Kind, Progress, Source};
use crate::ssh::{self, Connection};

/// A transfer waiting for its turn. They run one after another: in parallel
/// they would only share the same bandwidth.
pub struct Transfer {
    what: Direction,
    progress: Arc<Progress>,
}

pub enum Direction {
    Download { sources: Vec<Source>, folder: PathBuf },
    Upload { sources: Vec<PathBuf>, folder: PathBuf },
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct FilePanel {
        pub context: OnceCell<Rc<Context>>,
        pub connection: OnceCell<Rc<Connection>>,
        pub client: RefCell<Option<Client>>,
        /// The folder shown.
        pub folder: RefCell<PathBuf>,
        /// Increases with every listing, so that a slow one is dropped when the
        /// user has already moved on.
        pub generation: Cell<u64>,
        pub files: OnceCell<gio::ListStore>,
        pub selection: OnceCell<gtk::MultiSelection>,
        pub list: OnceCell<gtk::ColumnView>,
        pub path: gtk::Entry,
        pub pages: gtk::Stack,
        pub status: adw::StatusPage,
        pub message: adw::Banner,
        pub waiting: RefCell<VecDeque<Transfer>>,
        pub running: RefCell<Option<Arc<Progress>>>,
        pub transfer_box: gtk::Box,
        pub transfer_label: gtk::Label,
        pub transfer_bar: gtk::ProgressBar,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FilePanel {
        const NAME: &'static str = "MXtermFilePanel";
        type Type = super::FilePanel;
        type ParentType = adw::Bin;
    }

    #[cfg(feature = "dev-hooks")]
    impl Drop for FilePanel {
        fn drop(&mut self) {
            crate::dev_hooks::LIVE_FILE_PANELS.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    impl ObjectImpl for FilePanel {
        #[cfg(feature = "dev-hooks")]
        fn constructed(&self) {
            self.parent_constructed();
            crate::dev_hooks::LIVE_FILE_PANELS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }

        fn dispose(&self) {
            // The tab is closing: nothing may keep the connection busy.
            self.waiting.borrow_mut().clear();
            if let Some(progress) = self.running.take() {
                progress.cancel();
            }
        }
    }
    impl WidgetImpl for FilePanel {}
    impl BinImpl for FilePanel {}
}

glib::wrapper! {
    pub struct FilePanel(ObjectSubclass<imp::FilePanel>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl FilePanel {
    pub fn new(context: &Rc<Context>, connection: &Rc<Connection>) -> Self {
        let panel: Self = glib::Object::new();
        let imp = panel.imp();
        assert!(imp.context.set(context.clone()).is_ok(), "set once");
        assert!(imp.connection.set(connection.clone()).is_ok(), "set once");
        panel.build_layout();
        panel.install_actions();
        panel.accept_drops();
        panel.connect_client();
        panel
    }

    pub fn is_transferring(&self) -> bool {
        self.imp().running.borrow().is_some()
    }

    fn build_layout(&self) {
        let imp = self.imp();
        self.set_size_request(280, -1);
        let button = |icon: &str, tooltip: &str, action: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .action_name(action)
                .css_classes(["flat"])
                .build()
        };
        let bar = gtk::Box::builder().spacing(3).css_classes(["toolbar"]).build();
        bar.append(&button("go-up-symbolic", "Parent Folder", "files.up"));
        bar.append(&button("go-home-symbolic", "Home Folder", "files.home"));
        imp.path.set_hexpand(true);
        imp.path.set_width_chars(5);
        imp.path.set_tooltip_text(Some("Folder on the server"));
        imp.path.connect_activate(clone!(
            #[weak(rename_to = panel)]
            self,
            move |entry| panel.open_folder(PathBuf::from(entry.text()))
        ));
        bar.append(&imp.path);
        bar.append(&button("view-refresh-symbolic", "Refresh", "files.refresh"));
        bar.append(&button("folder-new-symbolic", "New Folder", "files.new-folder"));
        bar.append(&button("document-send-symbolic", "Upload Files", "files.upload"));

        let files = gio::ListStore::new::<BoxedAnyObject>();
        let selection = gtk::MultiSelection::new(Some(files.clone()));
        let list = gtk::ColumnView::builder()
            .model(&selection)
            .css_classes(["data-table"])
            .show_column_separators(false)
            .build();
        list.append_column(&name_column());
        list.append_column(&text_column("Size", 1.0, |entry| match entry.kind {
            Kind::File => glib::format_size(entry.size).into(),
            _ => String::new(),
        }));
        list.append_column(&text_column("Modified", 0.0, |entry| {
            entry.modified.and_then(format_time).unwrap_or_default()
        }));
        list.connect_activate(clone!(
            #[weak(rename_to = panel)]
            self,
            move |_, index| {
                let Some(entry) = panel.entry(index) else { return };
                if entry.kind.is_folder() {
                    let folder = panel.imp().folder.borrow().join(&entry.name);
                    panel.open_folder(folder);
                } else {
                    panel.download_selected();
                }
            }
        ));
        self.add_context_menu(&list);
        let scroller = gtk::ScrolledWindow::builder().vexpand(true).child(&list).build();

        let retry = gtk::Button::builder()
            .label("Reconnect")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .action_name("files.reconnect")
            .build();
        imp.status.set_child(Some(&retry));
        imp.status.set_icon_name(Some("network-offline-symbolic"));
        imp.status.set_title("Files Are Not Available");
        imp.status.add_css_class("compact");
        let spinner = adw::Spinner::builder()
            .width_request(32)
            .height_request(32)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        imp.pages.add_named(&spinner, Some("wait"));
        imp.pages.add_named(&scroller, Some("list"));
        imp.pages.add_named(&imp.status, Some("offline"));
        imp.pages.set_vexpand(true);

        imp.message.set_button_label(Some("Dismiss"));
        imp.message.connect_button_clicked(|message| message.set_revealed(false));

        imp.transfer_label.set_xalign(0.0);
        imp.transfer_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        imp.transfer_label.add_css_class("caption");
        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(3)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        text.append(&imp.transfer_label);
        text.append(&imp.transfer_bar);
        imp.transfer_box.append(&text);
        imp.transfer_box.append(&button("process-stop-symbolic", "Cancel", "files.cancel"));
        imp.transfer_box.add_css_class("toolbar");
        imp.transfer_box.set_visible(false);

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        layout.append(&bar);
        layout.append(&imp.message);
        layout.append(&imp.pages);
        layout.append(&imp.transfer_box);
        self.set_child(Some(&layout));
        imp.files.set(files).expect("built once");
        imp.selection.set(selection).expect("built once");
        imp.list.set(list).expect("built once");
    }

    fn add_context_menu(&self, list: &gtk::ColumnView) {
        let menu = gio::Menu::new();
        for (label, action) in [
            ("Download…", "files.download"),
            ("Rename…", "files.rename"),
            ("Copy Path", "files.copy-path"),
            ("Delete…", "files.delete"),
        ] {
            menu.append(Some(label), Some(action));
        }
        let popover = gtk::PopoverMenu::builder()
            .menu_model(&menu)
            .has_arrow(false)
            .halign(gtk::Align::Start)
            .build();
        popover.set_parent(self);
        self.connect_destroy(clone!(
            #[weak]
            popover,
            move |_| popover.unparent()
        ));
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        click.connect_pressed(clone!(
            #[weak(rename_to = panel)]
            self,
            #[weak]
            list,
            #[weak]
            popover,
            move |_, _, x, y| {
                if panel.selected().is_empty() {
                    return;
                }
                let origin = gtk::graphene::Point::new(x as f32, y as f32);
                let Some(point) = list.compute_point(&panel, &origin) else { return };
                let (x, y) = (point.x() as i32, point.y() as i32);
                popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
                popover.popup();
            }
        ));
        list.add_controller(click);
    }

    fn install_actions(&self) {
        let actions = gio::SimpleActionGroup::new();
        let add = |name: &str, run: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(clone!(
                #[weak(rename_to = panel)]
                self,
                move |_, _| run(&panel)
            ));
            actions.add_action(&action);
        };
        add("up", |panel| {
            let parent = panel.imp().folder.borrow().parent().map(Path::to_owned);
            if let Some(parent) = parent {
                panel.open_folder(parent);
            }
        });
        add("home", |panel| panel.open_folder(PathBuf::from(".")));
        add("refresh", Self::refresh);
        add("new-folder", Self::create_folder);
        add("upload", Self::choose_uploads);
        add("download", Self::download_selected);
        add("rename", Self::rename_selected);
        add("delete", Self::delete_selected);
        add("copy-path", |panel| {
            let folder = panel.imp().folder.borrow();
            let paths: Vec<_> = panel
                .selected()
                .iter()
                .map(|entry| folder.join(&entry.name).to_string_lossy().into_owned())
                .collect();
            panel.clipboard().set_text(&paths.join("\n"));
        });
        add("reconnect", Self::connect_client);
        add("cancel", |panel| {
            panel.imp().waiting.borrow_mut().clear();
            if let Some(progress) = &*panel.imp().running.borrow() {
                progress.cancel();
            }
        });
        self.insert_action_group("files", Some(&actions));
    }

    fn accept_drops(&self) {
        let drops = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drops.connect_drop(clone!(
            #[weak(rename_to = panel)]
            self,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let Ok(files) = value.get::<gdk::FileList>() else { return false };
                let paths = files.files().iter().filter_map(gio::prelude::FileExt::path).collect();
                panel.upload(paths);
                true
            }
        ));
        self.add_controller(drops);
    }

    fn connect_client(&self) {
        let imp = self.imp();
        imp.pages.set_visible_child_name("wait");
        imp.message.set_revealed(false);
        let context = imp.context.get().expect("set in new()").clone();
        let connection = imp.connection.get().expect("set in new()").clone();
        let panel = self.downgrade();
        glib::spawn_future_local(async move {
            let session = &connection.session;
            let result = match session.validate() {
                Err(invalid) => Err(invalid.to_string()),
                Ok(()) => match ssh::resolve(session).await {
                    Err(why) => Err(why),
                    Ok(resolved) => {
                        // Normally unused: the terminal's login is shared. The
                        // ticket is held until the connection has been made.
                        let login = context.background_login(session, &resolved);
                        let (_ticket, environment) = login.unzip();
                        let arguments = ssh::sftp_arguments(session, connection.control_path());
                        let mut command = Command::new(&arguments[0]);
                        command.args(&arguments[1..]).envs(environment.unwrap_or_default());
                        Client::connect(command).await.map_err(|error| error.to_string())
                    }
                },
            };
            let Some(panel) = panel.upgrade() else { return };
            match result {
                Ok(client) => {
                    panel.imp().client.replace(Some(client));
                    let folder = panel.imp().folder.borrow().clone();
                    // After reconnecting, stay in the folder shown before.
                    let is_first = folder.as_os_str().is_empty();
                    panel.open_folder(if is_first { PathBuf::from(".") } else { folder });
                }
                Err(why) => panel.show_offline(&why),
            }
        });
    }

    fn client(&self) -> Option<Client> {
        self.imp().client.borrow().clone()
    }

    fn show_offline(&self, why: &str) {
        let imp = self.imp();
        imp.client.replace(None);
        imp.status.set_description(Some(&glib::markup_escape_text(why)));
        imp.pages.set_visible_child_name("offline");
    }

    fn show_error(&self, what: &str, error: &Error) {
        match error {
            Error::Cancelled => {}
            Error::Disconnected(why) => self.show_offline(why),
            _ => self.show_notice(&format!("{what}: {error}")),
        }
    }

    fn show_notice(&self, text: &str) {
        self.imp().message.set_title(&glib::markup_escape_text(text));
        self.imp().message.set_revealed(true);
    }

    fn refresh(&self) {
        let folder = self.imp().folder.borrow().clone();
        self.open_folder(folder);
    }

    fn open_folder(&self, folder: PathBuf) {
        let Some(client) = self.client() else { return };
        let imp = self.imp();
        let generation = imp.generation.get() + 1;
        imp.generation.set(generation);
        let panel = self.downgrade();
        glib::spawn_future_local(async move {
            let result = match client.resolve(folder.clone()).await {
                Ok(path) => client.list(path.clone()).await.map(|entries| (path, entries)),
                Err(error) => Err(error),
            };
            let Some(panel) = panel.upgrade() else { return };
            let imp = panel.imp();
            if imp.generation.get() != generation {
                return;
            }
            match result {
                Ok((path, entries)) => {
                    imp.path.set_text(&path.to_string_lossy());
                    imp.folder.replace(path);
                    let items: Vec<_> = entries.into_iter().map(BoxedAnyObject::new).collect();
                    let files = imp.files.get().expect("set in new()");
                    // In one step, so the view updates once however long it is.
                    files.splice(0, files.n_items(), &items);
                }
                Err(error) => {
                    imp.path.set_text(&imp.folder.borrow().to_string_lossy());
                    panel.show_error(&format!("Could not open {}", folder.display()), &error);
                }
            }
            if panel.client().is_some() {
                imp.pages.set_visible_child_name("list");
            }
        });
    }

    fn entry(&self, index: u32) -> Option<Entry> {
        let item = self.imp().files.get()?.item(index)?.downcast::<BoxedAnyObject>().ok()?;
        Some(item.borrow::<Entry>().clone())
    }

    fn selected(&self) -> Vec<Entry> {
        let selection = self.imp().selection.get().expect("set in new()").selection();
        (0..selection.size() as u32).filter_map(|n| self.entry(selection.nth(n))).collect()
    }

    fn window(&self) -> Option<Window> {
        self.root().and_downcast()
    }

    /// Runs a change on the server, then shows the folder as it is now.
    fn change(&self, what: &'static str, work: impl Future<Output = Result<(), Error>> + 'static) {
        let panel = self.downgrade();
        glib::spawn_future_local(async move {
            let result = work.await;
            let Some(panel) = panel.upgrade() else { return };
            if let Err(error) = result {
                panel.show_error(what, &error);
            }
            panel.refresh();
        });
    }

    fn create_folder(&self) {
        self.ask_name("New Folder", "Create", "", |panel, client, name| {
            let path = panel.imp().folder.borrow().join(name);
            let work = async move { client.create_folder(path).await };
            panel.change("Could not create the folder", work);
        });
    }

    fn rename_selected(&self) {
        let selected = self.selected();
        let [entry] = selected.as_slice() else { return };
        let old = self.imp().folder.borrow().join(&entry.name);
        self.ask_name("Rename", "Rename", &entry.name.to_string_lossy(), |panel, client, name| {
            let new = old.with_file_name(name);
            if new != old {
                let work = async move { client.rename(old, new).await };
                panel.change("Could not rename", work);
            }
        });
    }

    fn ask_name(
        &self,
        heading: &str,
        action: &str,
        name: &str,
        done: impl FnOnce(&Self, Client, String) + 'static,
    ) {
        let Some(window) = self.window() else { return };
        let is_valid = |name: &str| !matches!(name, "" | "." | "..") && !name.contains('/');
        window.ask_text(
            (heading, None),
            action,
            name,
            is_valid,
            clone!(
                #[weak(rename_to = panel)]
                self,
                move |name| {
                    if let Some(client) = panel.client() {
                        done(&panel, client, name);
                    }
                }
            ),
        );
    }

    fn delete_selected(&self) {
        let (Some(window), selected) = (self.window(), self.selected()) else { return };
        let body = match selected.as_slice() {
            [] => return,
            [one] => format!("“{}” will be deleted from the server.", one.name.to_string_lossy()),
            many => format!("{} items will be deleted from the server.", many.len()),
        };
        let folder = self.imp().folder.borrow().clone();
        let paths = selected.iter().map(|e| (folder.join(&e.name), e.kind)).collect();
        window.confirm(
            "Delete Permanently?",
            &body,
            "Delete",
            clone!(
                #[weak(rename_to = panel)]
                self,
                move |confirmed| {
                    if confirmed && let Some(client) = panel.client() {
                        let work = async move { client.delete(paths).await };
                        panel.change("Could not delete everything", work);
                    }
                }
            ),
        );
    }

    fn download_selected(&self) {
        let selected = self.selected();
        if selected.is_empty() {
            return;
        }
        let dialog = gtk::FileDialog::builder().title("Download To").modal(false).build();
        if let Some(downloads) = glib::user_special_dir(glib::UserDirectory::Downloads) {
            dialog.set_initial_folder(Some(&gio::File::for_path(downloads)));
        }
        let window = self.window();
        dialog.select_folder(
            window.as_ref(),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = panel)]
                self,
                move |chosen| {
                    if let Some(folder) = chosen.ok().and_then(|folder| folder.path()) {
                        panel.download(selected, folder);
                    }
                }
            ),
        );
    }

    pub fn download(&self, entries: Vec<Entry>, folder: PathBuf) {
        let existing: Vec<OsString> = entries
            .iter()
            .map(|entry| entry.name.clone())
            .filter(|name| folder.join(name).symlink_metadata().is_ok())
            .collect();
        let from = self.imp().folder.borrow().clone();
        let sources = entries
            .into_iter()
            .map(|entry| Source {
                folder: from.clone(),
                name: entry.name,
                kind: entry.kind,
                size: entry.size,
            })
            .collect();
        self.confirm_replacing(&existing, move |panel| {
            panel.enqueue(Direction::Download { sources, folder });
        });
    }

    fn choose_uploads(&self) {
        let dialog = gtk::FileDialog::builder().title("Upload Files").modal(false).build();
        let window = self.window();
        dialog.open_multiple(
            window.as_ref(),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = panel)]
                self,
                move |chosen| {
                    let Ok(files) = chosen else { return };
                    let files = files.iter::<gio::File>().flatten();
                    panel.upload(files.filter_map(|file| file.path()).collect());
                }
            ),
        );
    }

    /// Uploads into the folder shown, asking before anything is replaced.
    pub fn upload(&self, sources: Vec<PathBuf>) {
        let Some(client) = self.client() else { return };
        let folder = self.imp().folder.borrow().clone();
        let names = sources.iter().filter_map(|p| Some(p.file_name()?.to_owned())).collect();
        let panel = self.downgrade();
        glib::spawn_future_local(async move {
            let existing = client.existing(folder.clone(), names).await;
            let Some(panel) = panel.upgrade() else { return };
            match existing {
                Ok(existing) => panel.confirm_replacing(&existing, move |panel| {
                    panel.enqueue(Direction::Upload { sources, folder });
                }),
                Err(error) => panel.show_error("Could not upload", &error),
            }
        });
    }

    fn confirm_replacing(&self, existing: &[OsString], go: impl FnOnce(&Self) + 'static) {
        let what = match existing {
            [] => return go(self),
            [one] => format!("“{}” already exists.", one.to_string_lossy()),
            many => format!("{} items already exist.", many.len()),
        };
        let Some(window) = self.window() else { return };
        let body = format!("{what} Files are replaced; folders are merged.");
        window.confirm(
            "Replace Existing Files?",
            &body,
            "Replace",
            clone!(
                #[weak(rename_to = panel)]
                self,
                move |confirmed| {
                    if confirmed {
                        go(&panel);
                    }
                }
            ),
        );
    }

    fn enqueue(&self, what: Direction) {
        let transfer = Transfer { what, progress: Arc::new(Progress::new()) };
        self.imp().waiting.borrow_mut().push_back(transfer);
        if !self.is_transferring() {
            self.start_next_transfer();
        }
    }

    fn start_next_transfer(&self) {
        let imp = self.imp();
        let next = imp.waiting.borrow_mut().pop_front();
        let (Some(transfer), Some(client)) = (next, self.client()) else {
            imp.waiting.borrow_mut().clear();
            imp.transfer_box.set_visible(false);
            return;
        };
        let Transfer { what, progress } = transfer;
        imp.running.replace(Some(progress.clone()));
        imp.transfer_box.set_visible(true);
        let is_upload = matches!(what, Direction::Upload { .. });
        self.show_progress(&progress, is_upload);

        let panel = self.downgrade();
        glib::spawn_future_local(async move {
            let result = match what {
                Direction::Download { sources, folder } => {
                    client.download(sources, folder, progress.clone()).await
                }
                Direction::Upload { sources, folder } => {
                    client.upload(sources, folder, progress.clone()).await
                }
            };
            let Some(panel) = panel.upgrade() else { return };
            panel.imp().running.replace(None);
            match result {
                Err(error) => {
                    let what = format!("Transfer of {} stopped", progress.current());
                    panel.show_error(&what, &error);
                }
                Ok(()) if progress.skipped() > 0 => panel.show_notice(&format!(
                    "Finished, leaving out {} special files or links",
                    progress.skipped()
                )),
                Ok(()) => {}
            }
            if is_upload {
                panel.refresh();
            }
            panel.start_next_transfer();
        });
    }

    /// Updates the bar a few times a second until this transfer has ended.
    fn show_progress(&self, progress: &Arc<Progress>, is_upload: bool) {
        let update = clone!(
            #[weak(rename_to = panel)]
            self,
            #[strong]
            progress,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let imp = panel.imp();
                let current = imp.running.borrow();
                if !current.as_ref().is_some_and(|running| Arc::ptr_eq(running, &progress)) {
                    return glib::ControlFlow::Break;
                }
                let (done, total) = progress.bytes();
                let verb = if is_upload { "Uploading" } else { "Downloading" };
                let mut text = format!(
                    "{verb} {} ({} of {})",
                    progress.current(),
                    glib::format_size(done),
                    glib::format_size(total)
                );
                let waiting = imp.waiting.borrow().len();
                if waiting > 0 {
                    text += &format!(", {waiting} waiting");
                }
                imp.transfer_label.set_text(&text);
                imp.transfer_bar.set_fraction((done as f64 / total.max(1) as f64).min(1.0));
                glib::ControlFlow::Continue
            }
        );
        update();
        glib::timeout_add_local(Duration::from_millis(200), update);
    }

    #[cfg(feature = "dev-hooks")]
    pub fn names(&self) -> Vec<String> {
        let count = self.imp().files.get().unwrap().n_items();
        (0..count).map(|i| self.entry(i).unwrap().name.to_string_lossy().into_owned()).collect()
    }

    #[cfg(feature = "dev-hooks")]
    pub fn is_offline(&self) -> bool {
        self.imp().pages.visible_child_name().as_deref() == Some("offline")
    }

    #[cfg(feature = "dev-hooks")]
    pub fn download_for_test(&self, name: &str, folder: &str) {
        let count = self.imp().files.get().unwrap().n_items();
        let entry = (0..count).filter_map(|i| self.entry(i)).find(|e| e.name == *name);
        self.download(vec![entry.expect("the file is listed")], folder.into());
    }
}

fn name_column() -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let row = gtk::Box::builder().spacing(6).build();
        row.append(&gtk::Image::new());
        row.append(&cell_label(0.0));
        item.downcast_ref::<gtk::ListItem>().expect("a list item").set_child(Some(&row));
    });
    factory.connect_bind(|_, item| {
        with_entry(item, |cell, entry| {
            let icon = cell.first_child().and_downcast::<gtk::Image>().expect("built in setup");
            let label = cell.last_child().and_downcast::<gtk::Label>().expect("built in setup");
            icon.set_icon_name(Some(match entry.kind {
                Kind::Folder => "folder-symbolic",
                Kind::FolderLink => "folder-remote-symbolic",
                Kind::File => "text-x-generic-symbolic",
                Kind::Special => "application-x-executable-symbolic",
            }));
            label.set_text(&entry.name.to_string_lossy());
        });
    });
    gtk::ColumnViewColumn::builder().title("Name").factory(&factory).expand(true).build()
}

fn text_column(
    title: &str,
    xalign: f32,
    text: impl Fn(&Entry) -> String + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let label = cell_label(xalign);
        label.add_css_class("dim-label");
        item.downcast_ref::<gtk::ListItem>().expect("a list item").set_child(Some(&label));
    });
    factory.connect_bind(move |_, item| {
        with_entry(item, |cell, entry| {
            let label = cell.downcast_ref::<gtk::Label>().expect("built in setup");
            label.set_text(&text(entry));
        });
    });
    gtk::ColumnViewColumn::builder().title(title).factory(&factory).build()
}

fn cell_label(xalign: f32) -> gtk::Label {
    gtk::Label::builder()
        .xalign(xalign)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .single_line_mode(true)
        .build()
}

fn with_entry(item: &glib::Object, run: impl FnOnce(&gtk::Widget, &Entry)) {
    let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
    let cell = item.child().expect("built in setup");
    let entry = item.item().and_downcast::<BoxedAnyObject>().expect("an entry");
    run(&cell, &entry.borrow::<Entry>());
}

fn format_time(seconds: i64) -> Option<String> {
    let time = glib::DateTime::from_unix_local(seconds).ok()?;
    time.format("%Y-%m-%d %H:%M").ok().map(Into::into)
}
