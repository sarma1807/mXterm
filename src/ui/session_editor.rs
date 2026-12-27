//! Dialog for creating and changing a session.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};
use zeroize::Zeroizing;

use super::context::Context;
use super::window::Window;
use super::{folders, popups};
use crate::session::folders::normalize;
use crate::session::{Forward, ForwardKind, Invalid, Session};

const KINDS: [(ForwardKind, &str); 3] =
    [(ForwardKind::Local, "Local"), (ForwardKind::Remote, "Remote"), (ForwardKind::Socks, "SOCKS")];

/// Edits `session`, which may be one that is not saved yet.
pub fn open(window: &Window, context: &Rc<Context>, session: Session) {
    let editor = Rc::new(Editor::new(context, session));
    let save = clone!(
        #[weak]
        window,
        #[strong]
        context,
        #[strong]
        editor,
        move || {
            let (context, editor) = (context.clone(), editor.clone());
            glib::spawn_future_local(async move {
                editor.save.set_sensitive(false);
                match editor.store(&context).await {
                    Ok(()) => {
                        editor.dialog.close();
                    }
                    Err(why) => window.show_message("Session Was Not Saved", &why),
                }
                editor.save.set_sensitive(true);
            });
        }
    );
    // Breaks the cycle between the editor and its button when it closes.
    let handler = RefCell::new(Some(editor.save.connect_clicked(move |_| save())));
    editor.dialog.connect_closed(clone!(
        #[weak(rename_to = button)]
        editor.save,
        move |_| {
            if let Some(handler) = handler.take() {
                button.disconnect(handler);
            }
        }
    ));
    window.show_popup(&editor.dialog);
    editor.host.grab_focus();
}

struct Editor {
    dialog: adw::Dialog,
    save: gtk::Button,
    original: Session,
    name: adw::EntryRow,
    folder: adw::EntryRow,
    host: adw::EntryRow,
    port: adw::EntryRow,
    user: adw::EntryRow,
    key_file: adw::EntryRow,
    password: adw::PasswordEntryRow,
    remove_password: adw::SwitchRow,
    jump_host: adw::EntryRow,
    x11: adw::SwitchRow,
    forwards: Rc<Forwards>,
}

impl Editor {
    fn new(context: &Context, original: Session) -> Self {
        let is_new = context.session(&original.id).is_none();
        let entry = |title: &str, text: &str| {
            let row = adw::EntryRow::builder().title(title).text(text).build();
            row.connect_changed(|row| row.remove_css_class("error"));
            row
        };
        let port = original.port.map(|port| port.to_string()).unwrap_or_default();
        let name = entry("Name (optional)", &original.name);
        let folder = folders::entry_row(context, &original.folder);
        let host = entry("Host, address or SSH config alias", &original.host);
        let user = entry("User (optional)", &original.user);
        let port = entry("Port (default 22)", &port);
        port.set_input_purpose(gtk::InputPurpose::Digits);
        let key_file = entry("Private key file (optional)", &original.key_file);
        key_file.add_suffix(&browse_button(&key_file));
        let password = adw::PasswordEntryRow::builder()
            .title(if original.password_saved {
                "Password (saved; type to replace)"
            } else {
                "Password (optional, saved encrypted)"
            })
            .build();
        let remove_password = adw::SwitchRow::builder()
            .title("Forget Saved Password")
            .visible(original.password_saved)
            .build();
        let jump_host = entry("Jump host (optional), as user@host:port", &original.jump_host);
        let x11 = adw::SwitchRow::builder()
            .title("X11 Forwarding")
            .subtitle(
                "Shows the server's graphical apps here. Only for servers you trust: \
                 their apps can watch and control your other X11 windows.",
            )
            .active(original.x11)
            .build();

        let server = adw::PreferencesGroup::new();
        for row in [&host, &user, &port, &name, &folder] {
            server.add(row);
        }
        let login = adw::PreferencesGroup::builder().title("Login").build();
        login.add(&password);
        login.add(&remove_password);
        login.add(&key_file);
        login.add(&jump_host);
        let display = adw::PreferencesGroup::builder().title("Display").build();
        display.add(&x11);
        let forwards = Forwards::new(&original.forwards);
        let page = adw::PreferencesPage::new();
        for group in [&server, &login, &forwards.group, &display] {
            page.add(group);
        }

        let title = if is_new { "New Session" } else { "Edit Session" };
        let (dialog, save) = popups::form(title, (520, Some(640)), &page);
        Self {
            dialog,
            save,
            original,
            name,
            folder,
            host,
            port,
            user,
            key_file,
            password,
            remove_password,
            jump_host,
            x11,
            forwards,
        }
    }

    /// Reads the form, marking the field that is not valid.
    fn read(&self) -> Result<Session, String> {
        let text = |row: &adw::EntryRow| row.text().trim().to_owned();
        let host = text(&self.host);
        let name = text(&self.name);
        let port = text(&self.port);
        let port = match port.as_str() {
            "" => None,
            // 0 is never valid, so it stands for anything that is no port.
            _ => Some(port.parse().unwrap_or(0)),
        };
        let session = Session {
            id: self.original.id.clone(),
            name: if name.is_empty() { host.clone() } else { name },
            folder: normalize(&self.folder.text()),
            host,
            user: text(&self.user),
            port,
            key_file: text(&self.key_file),
            jump_host: text(&self.jump_host),
            x11: self.x11.is_active(),
            forwards: self.forwards.read(),
            password_saved: self.original.password_saved,
        };
        // The host is checked first, because the name defaults to it.
        let checked = Session { name: "-".into(), ..session.clone() }.validate();
        match checked.and_then(|()| session.validate()) {
            Ok(()) => Ok(session),
            Err(invalid) => {
                let row = match invalid {
                    Invalid::Name => Some(&self.name),
                    Invalid::Host => Some(&self.host),
                    Invalid::User => Some(&self.user),
                    Invalid::Port => Some(&self.port),
                    Invalid::KeyFile => Some(&self.key_file),
                    Invalid::JumpHost => Some(&self.jump_host),
                    Invalid::Forward(_) => None,
                };
                if let Some(row) = row {
                    row.add_css_class("error");
                    row.grab_focus();
                }
                Err(invalid.to_string())
            }
        }
    }

    async fn store(&self, context: &Context) -> Result<(), String> {
        let mut session = self.read()?;
        let password = Zeroizing::new(String::from(self.password.text()));
        let binding = session.password_binding();
        if !password.is_empty() {
            let saved = context.vault().save(&session.id, &binding, password).await;
            saved.map_err(|error| error.to_string())?;
            session.password_saved = true;
        } else if session.password_saved
            && (self.remove_password.is_active() || binding != self.original.password_binding())
        {
            // A saved password is never carried over to a different server.
            let removed = context.vault().remove(&session.id).await;
            removed.map_err(|error| error.to_string())?;
            session.password_saved = false;
        }
        context.save_session(session)
    }
}

fn browse_button(row: &adw::EntryRow) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text("Choose File")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    button.connect_clicked(clone!(
        #[weak]
        row,
        move |_| {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let dialog = gtk::FileDialog::builder()
                .title("Choose Private Key")
                .modal(false)
                .initial_folder(&gio::File::for_path(home.join(".ssh")))
                .build();
            let parent = row.root().and_downcast::<gtk::Window>();
            dialog.open(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[weak]
                    row,
                    move |chosen| {
                        if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                            row.set_text(&path.to_string_lossy());
                        }
                    }
                ),
            );
        }
    ));
    button
}

/// The editable list of port forwards.
struct Forwards {
    group: adw::PreferencesGroup,
    rows: RefCell<Vec<ForwardRow>>,
}

struct ForwardRow {
    row: adw::PreferencesRow,
    kind: gtk::DropDown,
    listen: gtk::Entry,
    target: gtk::Entry,
}

impl Forwards {
    fn new(forwards: &[Forward]) -> Rc<Self> {
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text("Add Port Forward")
            .css_classes(["flat"])
            .build();
        let group = adw::PreferencesGroup::builder()
            .title("Port Forwards")
            .description(
                "Local: a port here leads to the server's side. Remote: a port on the server \
                 leads here. SOCKS: a proxy here through the server.",
            )
            .header_suffix(&add)
            .build();
        let list = Rc::new(Self { group, rows: RefCell::default() });
        add.connect_clicked(clone!(
            #[weak]
            list,
            move |_| list.add(ForwardKind::Local, "", "")
        ));
        for forward in forwards {
            list.add(forward.kind, &forward.listen, &forward.target);
        }
        list
    }

    fn add(self: &Rc<Self>, kind: ForwardKind, listen: &str, target: &str) {
        let index = KINDS.iter().position(|known| known.0 == kind).unwrap_or(0);
        let kind = gtk::DropDown::from_strings(&KINDS.map(|known| known.1));
        kind.set_selected(index as u32);
        let entry = |text: &str, hint: &str, width: i32| {
            gtk::Entry::builder().text(text).placeholder_text(hint).width_chars(width).build()
        };
        let listen = entry(listen, "Port", 8);
        let target = entry(target, "host:port", 12);
        target.set_hexpand(true);
        target.set_sensitive(index != 2);
        kind.connect_selected_notify(clone!(
            #[weak]
            target,
            move |kind| target.set_sensitive(kind.selected() != 2)
        ));
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Remove Port Forward")
            .css_classes(["flat"])
            .build();
        let content = gtk::Box::builder()
            .spacing(6)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(9)
            .margin_end(6)
            .build();
        content.append(&kind);
        content.append(&listen);
        content.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        content.append(&target);
        content.append(&remove);
        let row = adw::PreferencesRow::builder().activatable(false).child(&content).build();
        remove.connect_clicked(clone!(
            #[weak(rename_to = list)]
            self,
            #[weak]
            row,
            move |_| {
                list.group.remove(&row);
                list.rows.borrow_mut().retain(|known| known.row != row);
            }
        ));
        self.group.add(&row);
        self.rows.borrow_mut().push(ForwardRow { row, kind, listen, target });
    }

    fn read(&self) -> Vec<Forward> {
        let rows = self.rows.borrow();
        rows.iter()
            .map(|row| {
                let kind = KINDS[row.kind.selected() as usize].0;
                let target = match kind {
                    ForwardKind::Socks => String::new(),
                    _ => row.target.text().trim().to_owned(),
                };
                Forward { kind, listen: row.listen.text().trim().to_owned(), target }
            })
            .collect()
    }
}
