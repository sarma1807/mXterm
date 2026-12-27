use std::cell::{Ref, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use futures_util::future::LocalBoxFuture;
use gtk::glib;
use zeroize::Zeroizing;

use super::window::Window;
use crate::askpass::server::{Interface, SavedPassword, Server, Ticket};
use crate::config::{Config, Store, directory};
use crate::session::{IncusHost, Session};
use crate::ssh::{self, Resolved};
use crate::vault::Vault;

/// State shared by every window of the process.
pub struct Context {
    app: glib::WeakRef<adw::Application>,
    store: RefCell<Store>,
    vault: Rc<Vault>,
    /// Absent if it could not start; passwords are then asked for as usual.
    askpass: Option<Server>,
}

impl Context {
    pub fn load(app: &adw::Application) -> Rc<Self> {
        let vault = Rc::new(Vault::new(directory().join("vault.bin")));
        let interface = Rc::new(Prompts { app: app.downgrade() });
        let askpass = ssh::runtime_directory()
            .map_err(|error| error.to_string())
            .and_then(|directory| Server::start(directory, vault.clone(), interface))
            .inspect_err(|why| eprintln!("Saved passwords are unavailable: {why}"))
            .ok();
        let mut store = Store::load(directory().join("config.toml"));
        // The window shows the problem, if there is one.
        if store.problem().is_none()
            && let Err(why) = store.update(Config::add_local_session)
        {
            eprintln!("The session for this computer was not saved: {why}");
        }
        Rc::new(Self { app: app.downgrade(), store: RefCell::new(store), vault, askpass })
    }

    pub fn config(&self) -> Ref<'_, Config> {
        Ref::map(self.store.borrow(), Store::config)
    }

    pub fn config_problem(&self) -> Option<String> {
        self.store.borrow().problem().map(str::to_owned)
    }

    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Result<(), String> {
        self.store.borrow_mut().update(change)
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// Prepares an `ssh` that runs in a terminal. It gets the session's saved
    /// password, if there is one and its prompt can be recognised with
    /// certainty. Without one it asks in the terminal, as usual.
    pub fn terminal_login(
        &self,
        session: &Session,
        resolved: &Resolved,
    ) -> Option<(Ticket, Vec<(&'static str, String)>)> {
        let password = saved_password(session, resolved)?;
        Some(self.askpass.as_ref()?.grant(Some(password), false))
    }

    /// Prepares an `ssh` without a terminal, which asks through dialogs.
    pub fn background_login(
        &self,
        session: &Session,
        resolved: &Resolved,
    ) -> Option<(Ticket, Vec<(&'static str, String)>)> {
        Some(self.askpass.as_ref()?.grant(saved_password(session, resolved), true))
    }

    pub fn session(&self, id: &str) -> Option<Session> {
        self.config().sessions.iter().find(|session| session.id == id).cloned()
    }

    /// Adds the session, or replaces the one with the same ID.
    pub fn save_session(&self, session: Session) -> Result<(), String> {
        self.change(|config| {
            match config.sessions.iter_mut().find(|known| known.id == session.id) {
                Some(known) => *known = session,
                None => config.sessions.push(session),
            }
            Ok(())
        })
    }

    pub async fn delete_session(&self, session: &Session) -> Result<(), String> {
        self.change(|config| {
            config.sessions.retain(|known| known.id != session.id);
            Ok(())
        })?;
        if session.password_saved {
            self.vault.remove(&session.id).await.map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub async fn delete_all_passwords(&self) -> Result<(), String> {
        self.vault.remove_all().await.map_err(|error| error.to_string())?;
        self.change(|config| {
            for session in &mut config.sessions {
                session.password_saved = false;
            }
            Ok(())
        })
    }

    /// Adds imported sessions whose host is not known yet; returns how many.
    pub fn import_sessions(&self, found: Vec<Session>) -> Result<usize, String> {
        let mut added = 0;
        self.change(|config| {
            for session in found {
                if !config.sessions.iter().any(|known| known.host == session.host) {
                    config.sessions.push(session);
                    added += 1;
                }
            }
            Ok(())
        })?;
        Ok(added)
    }

    /// Adds the Incus host, or replaces the one with the same ID.
    pub fn save_incus_host(&self, host: IncusHost) -> Result<(), String> {
        let id = host.id.clone();
        let mut has_moved = false;
        self.change(|config| {
            match config.incus.iter_mut().find(|known| known.id == host.id) {
                Some(known) => {
                    has_moved = known.session != host.session;
                    *known = host;
                }
                None => config.incus.push(host),
            }
            Ok(())
        })?;
        if has_moved {
            self.each_window(|window| window.sidebar().forget_host(&id));
        }
        Ok(())
    }

    /// Changes the saved connections or folders and shows the result in every
    /// window. Folders that this empties are removed. `change` may refuse, but must then leave everything as it was.
    pub fn change(
        &self,
        change: impl FnOnce(&mut Config) -> Result<(), &'static str>,
    ) -> Result<(), String> {
        let mut result = Ok(());
        let saved = self.update(|config| {
            let filled = config.filled_folders();
            result = change(config);
            config.tidy_folders();
            config.drop_emptied_folders(&filled);
        });
        self.each_window(|window| window.sidebar().refresh());
        result?;
        saved
    }

    fn each_window(&self, run: impl Fn(&Window)) {
        if let Some(app) = self.app.upgrade() {
            Window::all(&app).iter().for_each(run);
        }
    }
}

fn saved_password(session: &Session, resolved: &Resolved) -> Option<SavedPassword> {
    (session.password_saved && resolved.password_is_unambiguous).then(|| SavedPassword {
        login: resolved.login.clone(),
        id: session.id.clone(),
        binding: session.password_binding(),
    })
}

struct CloseOnDrop(adw::AlertDialog);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        if self.0.is_mapped() {
            self.0.force_close();
        }
    }
}

/// Shows questions and problems from `ssh` in the active window.
struct Prompts {
    app: glib::WeakRef<adw::Application>,
}

impl Prompts {
    fn window(&self) -> Option<Window> {
        Window::active(&self.app.upgrade()?)
    }
}

impl Interface for Prompts {
    fn report(&self, why: &str) {
        if let Some(window) = self.window() {
            window.show_message("Saved Password Could Not Be Used", why);
        }
    }

    fn ask(&self, prompt: &str) -> LocalBoxFuture<'static, Option<Zeroizing<String>>> {
        let window = self.window();
        let prompt = prompt.to_owned();
        Box::pin(async move {
            let entry =
                gtk::PasswordEntry::builder().show_peek_icon(true).activates_default(true).build();
            let dialog = adw::AlertDialog::new(Some("SSH Login"), Some(prompt.trim()));
            dialog.set_extra_child(Some(&entry));
            dialog.add_responses(&[("cancel", "Cancel"), ("ok", "Continue")]);
            dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
            dialog.set_default_response(Some("ok"));
            dialog.set_close_response("cancel");
            entry.connect_map(|entry| {
                entry.grab_focus();
            });
            let (answer, response) = futures_channel::oneshot::channel();
            // Also closes it when `ssh` gives up before there is an answer.
            let _guard = CloseOnDrop(dialog.clone());
            window?.ask(&dialog, move |response| _ = answer.send(response == "ok"));
            response.await.unwrap_or(false).then(|| Zeroizing::new(entry.text().into()))
        })
    }
}
