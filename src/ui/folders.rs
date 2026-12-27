//! Asking for a folder of the sidebar.

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};

use super::context::Context;
use super::window::Window;
use crate::session::folders;

/// A field for the folder, with a menu of the existing ones.
pub fn entry_row(context: &Context, folder: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title("Folder (optional), such as Work/Web").build();
    row.set_text(folder);
    let known = &context.config().folders;
    if known.is_empty() {
        return row;
    }
    let choose = gio::SimpleAction::new("choose", Some(glib::VariantTy::STRING));
    choose.connect_activate(clone!(
        #[weak]
        row,
        move |_, folder| row.set_text(folder.and_then(glib::Variant::str).unwrap_or_default())
    ));
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&choose);
    row.insert_action_group("folder", Some(&actions));
    let menu = gio::Menu::new();
    for folder in known {
        let item = gio::MenuItem::new(Some(&folder.replace('_', "__")), None);
        item.set_action_and_target_value(Some("folder.choose"), Some(&folder.to_variant()));
        menu.append_item(&item);
    }
    row.add_suffix(
        &gtk::MenuButton::builder()
            .icon_name("folder-symbolic")
            .tooltip_text("Choose a Folder")
            .css_classes(["flat"])
            .valign(gtk::Align::Center)
            .menu_model(&menu)
            .build(),
    );
    row
}

/// Creates an empty folder inside `parent`, or at the top.
pub fn create(window: &Window, parent: &str) {
    let heading = match parent {
        "" => "New Folder".to_owned(),
        _ => format!("New Folder in “{parent}”"),
    };
    let parent = parent.to_owned();
    ask(window, &heading, "Use / for a sub-folder, as in Work/Web.", "Create", "", {
        move |context, name| {
            let path = folders::join(&parent, name);
            context.change(|config| {
                config.folders.push(path);
                Ok(())
            })
        }
    });
}

/// Renames a folder, or moves it by changing its path.
pub fn rename(window: &Window, folder: &str) {
    let from = folder.to_owned();
    let body = "To move the folder, change its path, as in Work/Web.";
    ask(window, "Rename or Move Folder", body, "Save", folder, move |context, to| {
        context.change(|config| config.move_folder(&from, to))
    });
}

/// Asks for the name or path of a folder or group.
pub fn ask(
    window: &Window,
    heading: &str,
    body: &str,
    action: &str,
    initial: &str,
    done: impl FnOnce(&Context, &str) -> Result<(), String> + 'static,
) {
    let is_usable = |text: &str| !folders::normalize(text).is_empty();
    window.ask_text(
        (heading, Some(body)),
        action,
        initial,
        is_usable,
        clone!(
            #[weak]
            window,
            move |text| {
                if let Err(why) = done(window.context(), &folders::normalize(&text)) {
                    window.show_message("Could Not Save", &why);
                }
            }
        ),
    );
}
