//! The app side of askpass.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use futures_util::future::LocalBoxFuture;
use gtk::glib::{self, clone};
use gtk::{gio, prelude::*};
use zeroize::Zeroizing;

use super::{CANCELLED, PASSWORD, SOCKET_VARIABLE, TOKEN_VARIABLE, asks_for_password};
use crate::vault::Vault;

const MAX_REQUEST: usize = 16 * 1024;

/// A saved password and the only prompt it may answer.
pub struct SavedPassword {
    /// `user@host` as it appears in the prompt.
    pub login: String,
    pub id: String,
    pub binding: String,
}

/// What one `ssh` process may be told.
struct Grant {
    /// Taken when it is sent: a rejected password is not offered again, because
    /// repeating it could lock the account.
    password: Option<SavedPassword>,
    /// Other prompts are shown in a dialog, for an `ssh` without a terminal.
    use_dialogs: bool,
}

/// How the app side interacts with the user.
pub trait Interface {
    /// Shows why a saved password could not be used.
    fn report(&self, why: &str);
    /// Asks a question from `ssh`; `None` if the user cancels.
    fn ask(&self, prompt: &str) -> LocalBoxFuture<'static, Option<Zeroizing<String>>>;
}

enum Reply {
    Answer(Zeroizing<String>),
    Cancelled,
    AskInTerminal,
}

type Grants = Rc<RefCell<HashMap<String, Grant>>>;

pub struct Server {
    path: PathBuf,
    grants: Grants,
}

impl Server {
    /// Listens on a socket in `directory`, which only the user can enter.
    pub fn start(
        directory: PathBuf,
        vault: Rc<Vault>,
        interface: Rc<dyn Interface>,
    ) -> Result<Self, String> {
        let path = directory.join("askpass");
        // Left by a crash: this is the only process using the folder.
        let _ = fs::remove_file(&path);
        let listener = gio::SocketListener::new();
        listener
            .add_address(
                &gio::UnixSocketAddress::new(&path),
                gio::SocketType::Stream,
                gio::SocketProtocol::Default,
                glib::Object::NONE,
            )
            .map_err(|error| error.to_string())?;
        let grants = Grants::default();
        glib::spawn_future_local(clone!(
            #[strong]
            grants,
            async move {
                while let Ok((connection, _)) = listener.accept_future().await {
                    let (grants, vault) = (grants.clone(), vault.clone());
                    let interface = interface.clone();
                    glib::spawn_future_local(async move {
                        let reply = match read_request(&connection).await {
                            Some(request) => answer(&request, &grants, &vault, &*interface).await,
                            None => Reply::AskInTerminal,
                        };
                        send_reply(&connection, reply).await;
                    });
                }
            }
        ));
        Ok(Self { path, grants })
    }

    /// Lets one `ssh` process fetch one saved password. Returns the environment
    /// for that process; drop the ticket when it has ended.
    pub fn grant(
        &self,
        password: Option<SavedPassword>,
        use_dialogs: bool,
    ) -> (Ticket, Vec<(&'static str, String)>) {
        let token = crate::random::hex::<16>();
        self.grants.borrow_mut().insert(token.clone(), Grant { password, use_dialogs });
        // The link always names the running file, even after it was replaced.
        let program = format!("/proc/{}/exe", std::process::id());
        let environment = vec![
            ("SSH_ASKPASS", program),
            ("SSH_ASKPASS_REQUIRE", "force".to_owned()),
            (SOCKET_VARIABLE, self.path.display().to_string()),
            (TOKEN_VARIABLE, token.clone()),
        ];
        (Ticket { token, grants: self.grants.clone() }, environment)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Withdraws its grant when dropped.
pub struct Ticket {
    token: String,
    grants: Grants,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.grants.borrow_mut().remove(&self.token);
    }
}

async fn read_request(connection: &gio::SocketConnection) -> Option<String> {
    let input = connection.input_stream();
    let mut request = Vec::new();
    loop {
        let chunk = input.read_bytes_future(4096, glib::Priority::DEFAULT).await.ok()?;
        if chunk.is_empty() {
            return String::from_utf8(request).ok();
        }
        request.extend_from_slice(&chunk);
        if request.len() > MAX_REQUEST {
            return None;
        }
    }
}

async fn answer(request: &str, grants: &Grants, vault: &Vault, interface: &dyn Interface) -> Reply {
    let Some((token, prompt)) = request.split_once('\n') else { return Reply::AskInTerminal };
    let (password, use_dialogs) = {
        let mut grants = grants.borrow_mut();
        let Some(grant) = grants.get_mut(token) else { return Reply::AskInTerminal };
        let matching = grant.password.take_if(|saved| asks_for_password(prompt, &saved.login));
        (matching, grant.use_dialogs)
    };
    if let Some(saved) = password {
        match vault.password(&saved.id, &saved.binding).await {
            Ok(Some(password)) => return Reply::Answer(password),
            Ok(None) => {}
            Err(error) => interface.report(&error.to_string()),
        }
    }
    if !use_dialogs {
        return Reply::AskInTerminal;
    }
    match interface.ask(prompt).await {
        Some(answer) => Reply::Answer(answer),
        None => Reply::Cancelled,
    }
}

async fn send_reply(connection: &gio::SocketConnection, reply: Reply) {
    let reply = match reply {
        Reply::Answer(password) => {
            let mut reply = Vec::with_capacity(1 + password.len());
            reply.push(PASSWORD);
            reply.extend_from_slice(password.as_bytes());
            Zeroizing::new(reply)
        }
        Reply::Cancelled => Zeroizing::new(vec![CANCELLED]),
        Reply::AskInTerminal => Zeroizing::new(vec![b'-']),
    };
    // If the helper is gone, there is nobody left to tell.
    let _ = connection.output_stream().write_all_future(reply, glib::Priority::DEFAULT).await;
    let _ = connection.close_future(glib::Priority::DEFAULT).await;
}
