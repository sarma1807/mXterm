mod about;
mod context;
mod file_panel;
mod find_bar;
mod folders;
mod incus_editor;
mod launcher;
mod pane;
mod popups;
mod preferences;
mod session_editor;
mod shortcuts;
mod sidebar;
mod tab;
mod theme;
mod window;

use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};

use crate::config::Theme;
use crate::{app_info, session, ssh};
use context::Context;
#[cfg(feature = "dev-hooks")]
pub use sidebar::Item;
pub use window::Window;

pub fn run() -> ExitCode {
    // Cairo needs a third of the memory of GTK's GL renderers and starts
    // faster, and VTE draws text through it well. Can still be overridden.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: nothing has started a thread yet.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }

    crate::terminal::disable_core_dumps();

    let app = adw::Application::builder().application_id(app_info::APP_ID).build();
    // Runs in the one primary process, before its first window.
    app.connect_startup(|app| {
        ssh::clean_up_stale();
        let context = Context::load(app);
        theme::apply(context.config().settings.theme);
        theme::follow_changes(app);
        shortcuts::install(app);
        load_styles();
        install_actions(app, &context);
        // Starting the app again activates the running process, which shows its window.
        app.connect_activate(move |app| {
            if let Some(window) = Window::active(app) {
                window.present();
                return;
            }
            let window = open_window(app, &context);
            if context.config().settings.show_about_at_start {
                // The window comes first.
                glib::idle_add_local_once(move || about::show_at_start(&window));
            }
        });
    });
    // Arguments were handled in main(); GTK must not try to parse them again.
    app.run_with_args::<&str>(&[]).into()
}

fn open_window(app: &adw::Application, context: &Rc<Context>) -> Window {
    let window = Window::new(app, context);
    window.new_local_tab();
    #[cfg(feature = "dev-hooks")]
    crate::dev_hooks::attach(&window);
    window.present();
    window
}

fn install_actions(app: &adw::Application, context: &Rc<Context>) {
    let new_window = gio::SimpleAction::new("new-window", None);
    new_window.connect_activate(clone!(
        #[weak]
        app,
        #[strong]
        context,
        move |_, _| _ = open_window(&app, &context)
    ));
    app.add_action(&new_window);

    let import = gio::SimpleAction::new("import-sessions", None);
    import.connect_activate(clone!(
        #[weak]
        app,
        #[strong]
        context,
        move |_, _| {
            let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let found = session::from_ssh_config(&home.join(".ssh/config"));
            let (heading, body) = match context.import_sessions(found) {
                Ok(0) => ("Nothing to Import", "No new hosts were found in ~/.ssh/config.".into()),
                Ok(1) => ("Import Finished", "1 session was added.".into()),
                Ok(count) => ("Import Finished", format!("{count} sessions were added.")),
                Err(why) => ("Import Was Not Saved", why),
            };
            show_message(&app, heading, &body);
        }
    ));
    app.add_action(&import);

    let delete_passwords = gio::SimpleAction::new("delete-passwords", None);
    delete_passwords.connect_activate(clone!(
        #[weak]
        app,
        #[strong]
        context,
        move |_, _| {
            let Some(window) = Window::active(&app) else { return };
            let body = "Every saved password will be removed. Your sessions are kept.";
            let context = context.clone();
            window.confirm("Delete Saved Passwords?", body, "Delete", move |confirmed| {
                if !confirmed {
                    return;
                }
                glib::spawn_future_local(async move {
                    if let Err(why) = context.delete_all_passwords().await {
                        show_message(&app, "Passwords Were Not Fully Deleted", &why);
                    }
                });
            });
        }
    ));
    app.add_action(&delete_passwords);

    let app_menu =
        gio::SimpleAction::new_stateful("app-menu", None, &launcher::exists().to_variant());
    app_menu.connect_activate(clone!(
        #[weak]
        app,
        move |action, _| {
            let result = if launcher::exists() { launcher::remove() } else { launcher::add() };
            if let Err(error) = result {
                show_message(&app, "App Menu Was Not Changed", &error.to_string());
            }
            action.set_state(&launcher::exists().to_variant());
        }
    ));
    app.add_action(&app_menu);

    let current = context.config().settings.theme.name().to_variant();
    let theme = gio::SimpleAction::new_stateful("theme", Some(glib::VariantTy::STRING), &current);
    theme.connect_activate(clone!(
        #[weak]
        app,
        #[strong]
        context,
        move |action, name| {
            let Some(theme) = name.and_then(|name| Theme::from_name(name.str()?)) else { return };
            action.set_state(&theme.name().to_variant());
            theme::apply(theme);
            if let Err(why) = context.update(|config| config.settings.theme = theme) {
                show_message(&app, "Theme Was Not Saved", &why);
            }
        }
    ));
    app.add_action(&theme);
}

fn load_styles() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gtk::gdk::Display::default() {
        let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
        gtk::style_context_add_provider_for_display(&display, &provider, priority);
    }
}

fn show_message(app: &adw::Application, heading: &str, body: &str) {
    if let Some(window) = Window::active(app) {
        window.show_message(heading, body);
    }
}
