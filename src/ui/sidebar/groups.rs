//! Selecting containers and arranging them in groups. Nothing here runs `incus`:
//! groups only exist in this app's settings. Their menu can start and stop what is in
//! them, which `changes` does.

use super::*;
use crate::session::groups::Group;
use crate::ui::folders::ask;

/// Containers being dragged. A type of its own, so that folders and terminals
/// do not accept them.
#[derive(Clone, glib::Boxed)]
#[boxed_type(name = "MXtermContainers")]
struct Containers {
    host: String,
    names: Vec<String>,
}

impl Sidebar {
    /// Host and name of each selected container.
    pub(super) fn selected_containers(&self) -> Vec<(String, String)> {
        let rows = self.imp().container_rows.borrow();
        let selected = rows.iter().filter(|(row, _)| row.is_selected());
        selected.map(|(_, container)| container.clone()).collect()
    }

    /// What a command on this container is meant for: every selected one of the
    /// same host if it is among them, otherwise only itself.
    pub(super) fn chosen_with(&self, host: &str, name: &str) -> Vec<String> {
        let selected = self.selected_containers().into_iter().filter(|(of, _)| of == host);
        let names: Vec<String> = selected.map(|(_, name)| name).collect();
        if names.iter().any(|selected| selected == name) { names } else { vec![name.to_owned()] }
    }

    /// The menu of a container's row, for all the selected ones if it is one of them.
    pub(super) fn container_menu(&self, host: &str, name: &str, is_running: bool) -> gio::Menu {
        let id = format!("{host} {name}");
        let names = self.chosen_with(host, name);
        let own = gio::Menu::new();
        if names.len() == 1 {
            let toggle = if is_running { "Stop" } else { "Start" };
            own.append_item(&item(toggle, "win.toggle-container", &id, TOGGLE_CONTAINER_KEY));
            own.append_item(&item("Delete…", "win.delete-container", &id, DELETE_CONTAINER_KEY));
        } else {
            let (startable, stoppable) = self.count_chosen(&id);
            // The key does what this row's container needs.
            let key = |is_meant| if is_meant { TOGGLE_CONTAINER_KEY } else { "" };
            if startable > 0 {
                let title = format!("Start {startable}");
                own.append_item(&item(&title, "win.start-containers", &id, key(!is_running)));
            }
            if stoppable > 0 {
                let title = format!("Stop {stoppable}");
                own.append_item(&item(&title, "win.stop-containers", &id, key(is_running)));
            }
            if startable + stoppable > 0 {
                let title = format!("Delete {}…", startable + stoppable);
                own.append_item(&item(&title, "win.delete-container", &id, DELETE_CONTAINER_KEY));
            }
        }
        let groups = self.groups(host);
        let holds = |group: &Group, name: &String| group.containers.contains(name);
        let existing = gio::Menu::new();
        // Not the one all of them are in already.
        for group in groups.iter().filter(|g| !names.iter().all(|name| holds(g, name))) {
            let title = group.name.replace('_', "__");
            let target = format!("{id} {}", group.name);
            existing.append_item(&item(&title, "win.move-to-group", &target, ""));
        }
        let new = gio::Menu::new();
        new.append_item(&item("New Group…", "win.new-group", &id, GROUP_CONTAINERS_KEY));
        let choices = gio::Menu::new();
        choices.append_section(None, &existing);
        choices.append_section(None, &new);
        let grouping = gio::Menu::new();
        grouping.append_submenu(Some("Move to Group"), &choices);
        if groups.iter().any(|group| names.iter().any(|name| holds(group, name))) {
            let target = format!("{id} ");
            grouping.append_item(&item("Remove from Group", "win.move-to-group", &target, ""));
        }
        let title = (names.len() > 1).then(|| format!("{} containers selected", names.len()));
        let menu = gio::Menu::new();
        menu.append_section(title.as_deref(), &own);
        menu.append_section(None, &grouping);
        menu
    }

    /// Made when it is opened, because containers may have changed since the row was.
    pub(super) fn group_menu(&self, id: &str) -> gio::Menu {
        let (startable, stoppable) = self.count_group(id);
        let changes = gio::Menu::new();
        if startable > 0 {
            let title = format!("Start All ({startable})");
            changes.append_item(&item(&title, "win.start-group", id, ""));
        }
        if stoppable > 0 {
            let title = format!("Stop All ({stoppable})");
            changes.append_item(&item(&title, "win.stop-group", id, ""));
        }
        let own =
            menu(&[("Rename…", "win.rename-group"), ("Remove Group…", "win.remove-group")], id);
        let menu = gio::Menu::new();
        menu.append_section(None, &changes);
        menu.append_section(None, &own);
        menu
    }

    pub(super) fn groups(&self, host: &str) -> Vec<Group> {
        let config = self.context().config();
        let host = config.incus.iter().find(|known| known.id == host);
        host.map(|host| host.groups.clone()).unwrap_or_default()
    }

    pub(super) fn group_row(
        &self,
        host: &str,
        group: &str,
        is_open: bool,
        depth: i32,
    ) -> gtk::ListBoxRow {
        let content = row_content(depth);
        content.append(&arrow(is_open));
        content.append(&title(group, &["heading"]));
        let button = row_menu_button();
        let id = format!("{host} {group}");
        button.set_create_popup_func(clone!(
            #[weak(rename_to = sidebar)]
            self,
            move |button| button.set_menu_model(Some(&sidebar.group_menu(&id)))
        ));
        content.append(&button);
        let row = gtk::ListBoxRow::builder().child(&content).selectable(false).build();
        let key = group_key(host, group);
        on_click(
            &row,
            1,
            clone!(
                #[weak(rename_to = sidebar)]
                self,
                move || sidebar.toggle_collapsed(&key)
            ),
        );
        on_secondary_click(&row, &button);
        row.add_controller(self.group_drop_target(host, group));
        row
    }

    /// `id` is "HOST NAME GROUP", with an empty group for none.
    pub fn move_to_group(&self, id: &str) {
        let mut parts = id.splitn(3, ' ');
        if let (Some(host), Some(name), Some(group)) = (parts.next(), parts.next(), parts.next()) {
            let names = self.chosen_with(host, name);
            self.change_groups(host, |host| host.move_to_group(&names, group));
        }
    }

    /// Asks for a name and moves the chosen containers there. `id` is "HOST NAME".
    pub fn new_group(&self, id: &str) {
        let (Some((host, name)), Some(window)) = (id.split_once(' '), self.window()) else {
            return;
        };
        let names = self.chosen_with(host, name);
        let heading = match names.as_slice() {
            [name] => format!("Move “{name}” to a Group"),
            _ => format!("Move {} Containers to a Group", names.len()),
        };
        let body = "Groups only exist in this app. The containers are not changed.";
        let host = host.to_owned();
        ask(&window, &heading, body, "Move", "", move |context, group| {
            change_groups(context, &host, |host| host.move_to_group(&names, group))
        });
    }

    /// `id` is "HOST GROUP".
    pub fn rename_group(&self, id: &str) {
        let (Some((host, from)), Some(window)) = (id.split_once(' '), self.window()) else {
            return;
        };
        let (host, old) = (host.to_owned(), from.to_owned());
        ask(&window, "Rename Group", "", "Save", from, move |context, to| {
            change_groups(context, &host, |host| host.rename_group(&old, to))
        });
    }

    /// `id` is "HOST GROUP".
    pub fn remove_group(&self, id: &str) {
        let (Some((host, group)), Some(window)) = (id.split_once(' '), self.window()) else {
            return;
        };
        let body = format!("Only the group “{group}” is removed. Its containers are not touched.");
        let (host, group) = (host.to_owned(), group.to_owned());
        window.confirm(
            "Remove Group?",
            &body,
            "Remove",
            clone!(
                #[weak(rename_to = sidebar)]
                self,
                move |confirmed| {
                    if confirmed {
                        sidebar.change_groups(&host, |host| host.remove_group(&group));
                    }
                }
            ),
        );
    }

    /// Removes the groups whose containers were all deleted outside this app. Keeps
    /// everything if there is no container at all, which may well be a passing problem.
    pub(super) fn remove_deserted_groups(&self, host: &str) {
        let existing: Vec<String> = match self.imp().hosts.borrow().get(host) {
            Some(state) => state.containers.iter().map(|known| known.name.clone()).collect(),
            None => return,
        };
        let is_deserted = |group: &Group| IncusHost::is_deserted(group, &existing);
        if !existing.is_empty() && self.groups(host).iter().any(is_deserted) {
            self.change_groups(host, |host| host.groups.retain(|group| !is_deserted(group)));
        }
    }

    pub(super) fn change_groups(&self, host: &str, change: impl FnOnce(&mut IncusHost)) {
        let result = change_groups(self.context(), host, change);
        if let (Err(why), Some(window)) = (result, self.window()) {
            window.show_message("Groups Were Not Saved", &why);
        }
    }

    pub(super) fn container_drag_source(&self, host: &str, name: &str) -> gtk::DragSource {
        let source = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
        source.connect_prepare(clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[to_owned]
            host,
            #[to_owned]
            name,
            #[upgrade_or]
            None,
            move |_, _, _| {
                let names = sidebar.chosen_with(&host, &name);
                let dragged = Containers { host: host.clone(), names };
                Some(gdk::ContentProvider::for_value(&dragged.to_value()))
            }
        ));
        source
    }

    /// Takes containers of the same host into a group, or out of any if it is empty.
    pub(super) fn group_drop_target(&self, host: &str, group: &str) -> gtk::DropTarget {
        let target = gtk::DropTarget::new(Containers::static_type(), gdk::DragAction::MOVE);
        target.connect_drop(clone!(
            #[weak(rename_to = sidebar)]
            self,
            #[to_owned]
            host,
            #[to_owned]
            group,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let Ok(dragged) = value.get::<Containers>() else { return false };
                if dragged.host != host {
                    return false;
                }
                let group = group.clone();
                // Moving rebuilds the list, which is still handling the drop.
                glib::idle_add_local_once(move || {
                    sidebar.change_groups(&dragged.host, |host| {
                        host.move_to_group(&dragged.names, &group);
                    });
                });
                true
            }
        ));
        target
    }
}

/// Identifies a group among the collapsed folders, whose names have no line breaks.
pub(super) fn group_key(host: &str, group: &str) -> String {
    format!("{host}\n{group}")
}

fn change_groups(
    context: &Context,
    host: &str,
    change: impl FnOnce(&mut IncusHost),
) -> Result<(), String> {
    context.change(|config| {
        if let Some(host) = config.incus.iter_mut().find(|known| known.id == host) {
            change(host);
        }
        Ok(())
    })
}

/// `key` is only shown; the row's own controller is what reacts to it.
fn item(title: &str, action: &str, target: &str, key: &str) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(title), None);
    item.set_action_and_target_value(Some(action), Some(&target.to_variant()));
    if !key.is_empty() {
        item.set_attribute_value("accel", Some(&key.to_variant()));
    }
    item
}
