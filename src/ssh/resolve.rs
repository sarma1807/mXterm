//! Asks `ssh -G` what a session really connects to.

use super::arguments::destination;
use crate::command;
use crate::session::Session;

const MAX_JUMPS: usize = 16;

#[derive(Debug, PartialEq)]
pub struct Resolved {
    /// The `user@host` that OpenSSH shows in this session's password prompts.
    pub login: String,
    /// Whether a saved password can be matched to its prompt with certainty.
    /// It cannot if a jump host asks with the same `user@host`.
    pub password_is_unambiguous: bool,
    /// The user's configuration already keeps connections alive.
    pub has_keep_alive: bool,
}

pub async fn resolve(session: &Session) -> Result<Resolved, String> {
    let target = query(&destination(session)).await?;
    let login = target.login();
    let mut unambiguous = true;
    let mut pending = target.jumps();
    let mut checked = 0;
    while let Some(jump) = pending.pop() {
        checked += 1;
        if checked > MAX_JUMPS {
            unambiguous = false;
            break;
        }
        // The jump host's own settings can rename it or add further jumps.
        let Ok(settings) = query(&["--".to_owned(), jump.clone()]).await else {
            unambiguous = false;
            break;
        };
        unambiguous &= settings.login_as(jump_user(&jump)) != login;
        pending.extend(settings.jumps());
    }
    Ok(Resolved {
        login,
        password_is_unambiguous: unambiguous,
        has_keep_alive: target.get("serveraliveinterval").is_some_and(|value| value != "0"),
    })
}

async fn query(arguments: &[String]) -> Result<Settings, String> {
    let mut command = vec!["ssh", "-G"];
    command.extend(arguments.iter().map(String::as_str));
    let outcome = command::run(&command, &[]).await.map_err(|error| error.to_string())?;
    if outcome.is_successful { Ok(Settings(outcome.output)) } else { Err(outcome.errors) }
}

/// Output of `ssh -G`: one `keyword value` per line.
struct Settings(String);

impl Settings {
    fn get(&self, keyword: &str) -> Option<&str> {
        self.0.lines().find_map(|line| line.strip_prefix(keyword)?.strip_prefix(' '))
    }

    fn login(&self) -> String {
        self.login_as(None)
    }

    fn login_as(&self, user: Option<&str>) -> String {
        let user = user.or_else(|| self.get("user")).unwrap_or_default();
        let host = self.get("hostkeyalias").or_else(|| self.get("hostname")).unwrap_or_default();
        format!("{user}@{host}")
    }

    fn jumps(&self) -> Vec<String> {
        match self.get("proxyjump") {
            None | Some("none") => Vec::new(),
            // Only the URI form accepts every way `ssh -G` writes these: with a
            // port, and with brackets around any plain address.
            Some(list) => list.split(',').map(|jump| format!("ssh://{jump}")).collect(),
        }
    }
}

fn jump_user(jump: &str) -> Option<&str> {
    let address = jump.trim_start_matches("ssh://");
    address.rsplit_once('@').map(|(user, _)| user)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::glib;

    fn resolved(session: Session) -> Result<Resolved, String> {
        let context = glib::MainContext::new();
        context.with_thread_default(|| context.block_on(resolve(&session))).unwrap()
    }

    #[test]
    fn reads_settings() {
        let settings = Settings(
            "user me\nhostname real\nproxyjump a@b:2222,c,d@[::1]:5\nserveraliveinterval 0\n"
                .into(),
        );
        assert_eq!(settings.login(), "me@real");
        assert_eq!(settings.jumps(), ["ssh://a@b:2222", "ssh://c", "ssh://d@[::1]:5"]);
        assert_eq!(jump_user("ssh://a@b:2222"), Some("a"));
        assert_eq!(settings.get("host"), None);
        let alias = Settings("user me\nhostname real\nhostkeyalias shown\n".into());
        assert_eq!(alias.login(), "me@shown");
    }

    #[test]
    fn refuses_to_guess_when_a_jump_host_looks_the_same() {
        let session = |jump: &str| Session {
            host: "192.0.2.7".into(),
            user: "me".into(),
            port: Some(2022),
            jump_host: jump.into(),
            ..Session::default()
        };
        let plain = resolved(session("")).unwrap();
        assert_eq!(plain.login, "me@192.0.2.7");
        assert!(plain.password_is_unambiguous);
        assert!(resolved(session("other@192.0.2.7:22")).unwrap().password_is_unambiguous);
        assert!(!resolved(session("me@192.0.2.7:22")).unwrap().password_is_unambiguous);
        assert!(!resolved(session("x@192.0.2.8,me@192.0.2.7")).unwrap().password_is_unambiguous);
    }
}
