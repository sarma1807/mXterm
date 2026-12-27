//! Builds `ssh` command lines. Sessions must have been validated.

use std::path::Path;

use crate::session::{ForwardKind, Session};

/// Seconds a shared connection outlives its last user. Long enough to open the
/// file panel, short enough that nothing lingers after a crash.
const PERSIST_SECONDS: &str = "10";

/// An interactive shell. The first one logs in and shares its connection; the
/// others in the same tab reuse it. `keep_alive` is off when the user's own
/// configuration already sets an interval.
pub fn shell_arguments(session: &Session, control: &Path, keep_alive: bool) -> Vec<String> {
    let mut arguments = vec![
        "ssh".to_owned(),
        "-oControlMaster=auto".to_owned(),
        // Without this, `exit` would hang until the file panel is closed.
        format!("-oControlPersist={PERSIST_SECONDS}"),
        control_path(control),
        // Explicit either way: x11 is opt-in here, whatever the config says.
        format!("-oForwardX11={}", if session.x11 { "yes" } else { "no" }),
    ];
    if keep_alive {
        arguments.push("-oServerAliveInterval=30".to_owned());
    }
    for forward in &session.forwards {
        let (option, value) = match forward.kind {
            ForwardKind::Local => ("-L", format!("{}:{}", forward.listen, forward.target)),
            ForwardKind::Remote => ("-R", format!("{}:{}", forward.listen, forward.target)),
            ForwardKind::Socks => ("-D", forward.listen.clone()),
        };
        arguments.extend([option.to_owned(), value]);
    }
    arguments.extend(destination(session));
    arguments
}

/// A command on the server, sharing one login between all of them. That login is
/// kept for a while, because the user picks the next command by hand.
pub fn command_arguments(
    session: &Session,
    control: &Path,
    keep_alive: bool,
    needs_terminal: bool,
    command: &[&str],
) -> Vec<String> {
    let mut arguments = vec![
        "ssh".to_owned(),
        "-oControlMaster=auto".to_owned(),
        "-oControlPersist=300".to_owned(),
        control_path(control),
        "-oForwardX11=no".to_owned(),
        // They belong to the session's own tab, which may be open as well.
        "-oClearAllForwardings=yes".to_owned(),
        if needs_terminal { "-t" } else { "-T" }.to_owned(),
    ];
    if keep_alive {
        arguments.push("-oServerAliveInterval=30".to_owned());
    }
    arguments.extend(destination(session));
    arguments.push(command.join(" "));
    arguments
}

/// The SFTP subsystem over the tab's connection. If that connection cannot be
/// shared, `ssh` falls back to logging in separately.
pub fn sftp_arguments(session: &Session, control: &Path) -> Vec<String> {
    let mut arguments = vec![
        "ssh".to_owned(),
        "-oControlMaster=no".to_owned(),
        control_path(control),
        "-oForwardX11=no".to_owned(),
        "-oClearAllForwardings=yes".to_owned(),
        "-s".to_owned(),
    ];
    arguments.extend(destination(session));
    arguments.push("sftp".to_owned());
    arguments
}

pub(super) fn control_path(path: &Path) -> String {
    // `%` introduces a token in this option.
    format!("-oControlPath={}", path.display().to_string().replace('%', "%%"))
}

/// Everything that decides which server is meant, ending with the host.
pub(super) fn destination(session: &Session) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut option = |flag: &str, value: String| arguments.extend([flag.to_owned(), value]);
    if !session.user.is_empty() {
        option("-l", session.user.clone());
    }
    if let Some(port) = session.port {
        option("-p", port.to_string());
    }
    if !session.key_file.is_empty() {
        option("-i", session.key_file.replace('%', "%%"));
    }
    if !session.jump_host.is_empty() {
        option("-J", session.jump_host.clone());
    }
    arguments.extend(["--".to_owned(), session.host.clone()]);
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Forward;

    #[test]
    fn passes_every_setting_as_its_own_argument() {
        let session = Session {
            name: "x".into(),
            host: "web".into(),
            user: "me".into(),
            port: Some(2222),
            key_file: "~/my key%1".into(),
            jump_host: "gate".into(),
            x11: true,
            forwards: vec![
                Forward { kind: ForwardKind::Local, listen: "80".into(), target: "a:81".into() },
                Forward { kind: ForwardKind::Socks, listen: "1080".into(), target: "".into() },
            ],
            ..Session::default()
        };
        let shell = shell_arguments(&session, Path::new("/run/a%b"), true);
        let expected = "ssh|-oControlMaster=auto|-oControlPersist=10|-oControlPath=/run/a%%b|\
            -oForwardX11=yes|-oServerAliveInterval=30|-L|80:a:81|-D|1080|\
            -l|me|-p|2222|-i|~/my key%%1|-J|gate|--|web";
        assert_eq!(shell.join("|"), expected);

        let sftp = sftp_arguments(&session, Path::new("/run/c")).join("|");
        assert!(sftp.ends_with("-J|gate|--|web|sftp"), "{sftp}");
        assert!(sftp.contains("ForwardX11=no") && !sftp.contains("-L"), "{sftp}");
    }

    #[test]
    fn commands_do_not_open_the_port_forwards() {
        let forwards =
            vec![Forward { kind: ForwardKind::Socks, listen: "1080".into(), target: "".into() }];
        let session = Session { host: "web".into(), x11: true, forwards, ..Session::default() };
        let command = ["incus", "exec", "c1", "--", "bash"];
        let arguments = command_arguments(&session, Path::new("/c"), false, true, &command);
        assert!(!arguments.iter().any(|a| a == "-D" || a == "-oForwardX11=yes"));
        assert_eq!(arguments[arguments.len() - 4..], ["-t", "--", "web", "incus exec c1 -- bash"]);
    }

    #[test]
    fn x11_is_refused_unless_enabled() {
        let session = Session { host: "web".into(), ..Session::default() };
        let shell = shell_arguments(&session, Path::new("/c"), false);
        assert!(shell.contains(&"-oForwardX11=no".to_owned()));
        assert!(!shell.iter().any(|argument| argument.contains("Alive")));
    }
}
