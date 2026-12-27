//! Saved SSH sessions.

pub mod folders;
pub mod groups;
mod import;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use import::from_ssh_config;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Session {
    /// Links the session to its saved password; never shown.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// A host name, address, or alias from `~/.ssh/config`.
    pub host: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key_file: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub jump_host: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x11: bool,
    /// A password is in the vault. Known here so that opening a session without
    /// one never has to unlock the keyring.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub password_saved: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forwards: Vec<Forward>,
}

/// A place whose Incus containers are shown.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct IncusHost {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// ID of the SSH session that leads to the server; absent for this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<groups::Group>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Forward {
    pub kind: ForwardKind,
    /// `port` or `address:port`.
    pub listen: String,
    /// `host:port`; unused for a SOCKS proxy.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ForwardKind {
    Local,
    Remote,
    Socks,
}

/// The part of a session that is not acceptable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Name,
    Host,
    User,
    Port,
    KeyFile,
    JumpHost,
    Forward(usize),
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => f.write_str("The session needs a name."),
            Self::Host => f.write_str("The host is not valid."),
            Self::User => f.write_str("The user name is not valid."),
            Self::Port => f.write_str("The port must be between 1 and 65535."),
            Self::KeyFile => f.write_str("The key file is not valid."),
            Self::JumpHost => f.write_str("The jump host is not valid."),
            Self::Forward(index) => write!(f, "Port forward {} is not valid.", index + 1),
        }
    }
}

impl Session {
    pub fn new_id() -> String {
        crate::random::hex::<16>()
    }

    /// Checked on every connection as well as in the editor, because the file
    /// can be edited by hand and these values become `ssh` arguments.
    pub fn validate(&self) -> Result<(), Invalid> {
        let optional = |value: &str| value.is_empty() || is_argument(value);
        if self.name.trim().is_empty() || self.name.chars().any(char::is_control) {
            return Err(Invalid::Name);
        }
        // `user@host` belongs in two fields: saved passwords are tied to both.
        if !is_argument(&self.host) || self.host.contains(['@', '/']) {
            return Err(Invalid::Host);
        }
        if !optional(&self.user) {
            return Err(Invalid::User);
        }
        if self.port == Some(0) {
            return Err(Invalid::Port);
        }
        if self.key_file.chars().any(char::is_control) {
            return Err(Invalid::KeyFile);
        }
        if !optional(&self.jump_host) || self.jump_host.split(',').any(|hop| hop.starts_with('-')) {
            return Err(Invalid::JumpHost);
        }
        match self.forwards.iter().position(|forward| !forward.is_valid()) {
            Some(index) => Err(Invalid::Forward(index)),
            None => Ok(()),
        }
    }

    /// Where a saved password may be sent. Stored next to the password, so
    /// pointing the session at another server makes the password unusable.
    pub fn password_binding(&self) -> String {
        let port = self.port.map(|port| port.to_string()).unwrap_or_default();
        format!("{}@{}:{port}", self.user, self.host)
    }

    /// Whether it leads to this computer's own SSH server.
    pub fn is_local(&self) -> bool {
        matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "::1")
            && matches!(self.port, None | Some(22))
            && self.jump_host.is_empty()
    }

    /// `user@host:port`, leaving out what is not set.
    pub fn address(&self) -> String {
        let mut address = String::new();
        if !self.user.is_empty() {
            address = format!("{}@", self.user);
        }
        address += &self.host;
        if let Some(port) = self.port {
            address += &format!(":{port}");
        }
        address
    }
}

impl Forward {
    fn is_valid(&self) -> bool {
        let port = |text: &str| text.parse::<u16>().is_ok_and(|port| port > 0);
        let address_and_port = |text: &str| {
            is_argument(text)
                && text.rsplit_once(':').is_some_and(|(host, p)| is_forward_host(host) && port(p))
        };
        let listen = port(&self.listen) || address_and_port(&self.listen);
        listen && (self.kind == ForwardKind::Socks || address_and_port(&self.target))
    }
}

/// IPv6 addresses need brackets, or their colons would be read as separators.
fn is_forward_host(host: &str) -> bool {
    let bracketed = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']'));
    match bracketed {
        Some(address) => !address.is_empty() && !address.contains(['[', ']']),
        None => !host.is_empty() && !host.contains([':', '[', ']']),
    }
}

/// Safe to hand to `ssh`: not mistakable for an option, and one word.
fn is_argument(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session { name: "n".into(), host: "h".into(), ..Session::default() }
    }

    fn forward(kind: ForwardKind, listen: &str, target: &str) -> Forward {
        Forward { kind, listen: listen.into(), target: target.into() }
    }

    #[test]
    fn accepts_ordinary_sessions() {
        session().validate().unwrap();
        Session {
            host: "2001:db8::1".into(),
            user: "DOMAIN\\someone".into(),
            port: Some(2222),
            key_file: "~/keys/my key".into(),
            jump_host: "a@one:22,two".into(),
            forwards: vec![
                forward(ForwardKind::Local, "8080", "localhost:80"),
                forward(ForwardKind::Remote, "[::1]:9000", "[2001:db8::2]:90"),
                forward(ForwardKind::Socks, "127.0.0.1:1080", ""),
            ],
            ..session()
        }
        .validate()
        .unwrap();
    }

    #[test]
    fn rejects_values_ssh_could_misread() {
        for host in ["", "-oProxyCommand=evil", "a b", "a\nb", "user@host", "ssh://x"] {
            assert_eq!(Session { host: host.into(), ..session() }.validate(), Err(Invalid::Host));
        }
        let user = Session { user: "-l".into(), ..session() };
        assert_eq!(user.validate(), Err(Invalid::User));
        let port = Session { port: Some(0), ..session() };
        assert_eq!(port.validate(), Err(Invalid::Port));
        let jump = Session { jump_host: "ok,-oProxyCommand=evil".into(), ..session() };
        assert_eq!(jump.validate(), Err(Invalid::JumpHost));
        for (listen, target) in [
            ("0", "a:1"),
            ("70000", "a:1"),
            ("80", "a"),
            ("80", ""),
            ("::1:80", "a:1"),
            ("80", "-x:1 2"),
        ] {
            let forwards = vec![forward(ForwardKind::Local, listen, target)];
            let bad = Session { forwards, ..session() };
            assert_eq!(bad.validate(), Err(Invalid::Forward(0)), "{listen} {target}");
        }
    }

    #[test]
    fn a_new_destination_changes_the_password_binding() {
        let original = session();
        for changed in [
            Session { host: "other".into(), ..session() },
            Session { user: "root".into(), ..session() },
            Session { port: Some(23), ..session() },
        ] {
            assert_ne!(changed.password_binding(), original.password_binding());
        }
    }
}
