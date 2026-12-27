//! Dialog for creating and changing an Incus connection.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};

use super::context::Context;
use super::sidebar::check_incus;
use super::window::Window;
use super::{folders, popups};
use crate::session::folders::normalize;
use crate::session::{IncusHost, Session};

pub fn open(window: &Window, context: &Rc<Context>, host: IncusHost) {
    let is_new = !context.config().incus.iter().any(|known| known.id == host.id);
    let mut sessions: Vec<Session> = context.config().sessions.clone();
    sessions.sort_by_cached_key(|session| session.name.to_lowercase());
    let places: Vec<String> = std::iter::once("This computer".to_owned())
        .chain(sessions.iter().map(|session| match session.address() {
            address if address == session.name => address,
            address => format!("{} ({address})", session.name),
        }))
        .collect();
    let places: Vec<&str> = places.iter().map(String::as_str).collect();
    let selected = sessions.iter().position(|session| Some(&session.id) == host.session.as_ref());

    let place = adw::ComboRow::builder()
        .title("Incus Runs On")
        .subtitle("For a server, save an SSH session for it first")
        .model(&gtk::StringList::new(&places))
        .selected(selected.map_or(0, |index| index as u32 + 1))
        .build();
    let name = adw::EntryRow::builder().title("Name (optional)").text(&host.name).build();
    let folder = folders::entry_row(context, &host.folder);
    let group = adw::PreferencesGroup::builder()
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    group.add(&place);
    group.add(&name);
    group.add(&folder);
    // Unlike `adw::PreferencesPage`, it tells the dialog how high its content is.
    let page = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&group)
        .build();

    let title = if is_new { "New Incus Connection" } else { "Edit Incus Connection" };
    let (dialog, save) = popups::form(title, (480, None), &page);
    let is_closed = Rc::new(Cell::new(false));
    dialog.connect_closed(clone!(
        #[strong]
        is_closed,
        move |_| is_closed.set(true)
    ));
    save.connect_clicked(clone!(
        #[weak]
        window,
        #[weak]
        dialog,
        #[weak]
        context,
        #[weak]
        group,
        move |save| {
            let session =
                (place.selected() as usize).checked_sub(1).and_then(|index| sessions.get(index));
            let session = session.cloned();
            let name = match name.text().trim() {
                "" => session.as_ref().map_or("Incus", |session| &session.name).to_owned(),
                name => name.to_owned(),
            };
            let changed = IncusHost {
                id: host.id.clone(),
                name,
                folder: normalize(&folder.text()),
                session: session.as_ref().map(|session| session.id.clone()),
                groups: host.groups.clone(),
            };
            // A new name or folder can also be saved while the server is off.
            let needs_check = is_new || changed.session != host.session;
            let (save, is_closed) = (save.clone(), is_closed.clone());
            glib::spawn_future_local(async move {
                if needs_check {
                    group.set_sensitive(false);
                    save.set_sensitive(false);
                    save.set_label("Checking…");
                    let place = session.as_ref().map_or("this computer", |s| &s.name).to_owned();
                    let result = check_incus(&context, session).await;
                    // Cancelled in the meantime.
                    if is_closed.get() {
                        return;
                    }
                    group.set_sensitive(true);
                    save.set_sensitive(true);
                    save.set_label("Save");
                    save.grab_focus();
                    if let Err(why) = result {
                        let body = format!(
                            "“incus list” did not work on {place}, so the connection was \
                             not saved.\n\n{why}"
                        );
                        window.show_message("Incus Is Not Available", &body);
                        return;
                    }
                }
                match context.save_incus_host(changed) {
                    Ok(()) => {
                        dialog.close();
                    }
                    Err(why) => window.show_message("Incus Connection Was Not Saved", &why),
                }
            });
        }
    ));
    window.show_popup(&dialog);
}
