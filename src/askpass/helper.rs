//! The askpass side: runs as a short-lived child of `ssh`, without GTK.

use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::Duration;

use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
use zeroize::Zeroizing;

use super::{CANCELLED, PASSWORD, SOCKET_VARIABLE, TOKEN_VARIABLE};

/// Unlocking the keyring may need the user, so this is generous.
const REPLY_TIMEOUT: Duration = Duration::from_secs(120);

pub fn is_requested() -> bool {
    std::env::var_os(SOCKET_VARIABLE).is_some() && std::env::var_os(TOKEN_VARIABLE).is_some()
}

pub fn run() -> ExitCode {
    let prompt = std::env::args().nth(1).unwrap_or_default();
    match std::env::var("SSH_ASKPASS_PROMPT").as_deref() {
        // A notice such as "touch your security key"; `ssh` ends this process
        // when it no longer applies.
        Ok("none") => {
            let shown = terminal().and_then(|mut tty| writeln!(tty, "{prompt}"));
            if shown.is_err() {
                return ExitCode::FAILURE;
            }
            loop {
                std::thread::park();
            }
        }
        // A question answered through the exit status.
        Ok("confirm") => match ask(&format!("{prompt} [Y/n] "), true) {
            Ok(answer) if matches!(answer.to_lowercase().as_str(), "" | "y" | "yes") => {
                ExitCode::SUCCESS
            }
            _ => ExitCode::FAILURE,
        },
        _ => {
            let answer = match request(&prompt) {
                Some(Reply::Answer(answer)) => Ok(answer),
                Some(Reply::Cancelled) => return ExitCode::FAILURE,
                None => ask(&prompt, prompt.contains("(yes/no")),
            };
            let printed = answer.and_then(|answer| {
                let mut output = io::stdout().lock();
                output.write_all(answer.as_bytes())?;
                output.write_all(b"\n")?;
                output.flush()
            });
            if printed.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
    }
}

enum Reply {
    Answer(Zeroizing<String>),
    Cancelled,
}

/// Asks the app; `None` means the user has to answer in the terminal.
fn request(prompt: &str) -> Option<Reply> {
    let mut socket = UnixStream::connect(std::env::var_os(SOCKET_VARIABLE)?).ok()?;
    socket.set_read_timeout(Some(REPLY_TIMEOUT)).ok()?;
    let token = std::env::var(TOKEN_VARIABLE).ok()?;
    socket.write_all(format!("{token}\n{prompt}").as_bytes()).ok()?;
    socket.shutdown(Shutdown::Write).ok()?;
    let mut status = [0];
    socket.read_exact(&mut status).ok()?;
    match status[0] {
        PASSWORD => {}
        CANCELLED => return Some(Reply::Cancelled),
        _ => return None,
    }
    let mut password = Zeroizing::new(String::with_capacity(4096));
    socket.read_to_string(&mut password).ok()?;
    Some(Reply::Answer(password))
}

fn terminal() -> io::Result<std::fs::File> {
    OpenOptions::new().read(true).write(true).open("/dev/tty")
}

fn ask(prompt: &str, echo: bool) -> io::Result<Zeroizing<String>> {
    let mut tty = terminal()?;
    let original = tcgetattr(&tty)?;
    if !echo {
        let mut hidden = original.clone();
        hidden.local_modes.remove(LocalModes::ECHO);
        tcsetattr(&tty, OptionalActions::Flush, &hidden)?;
    }
    let answer = tty.write_all(prompt.as_bytes()).and_then(|()| {
        let mut line = Zeroizing::new(String::with_capacity(4096));
        match BufReader::new(&tty).read_line(&mut line)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Ok(line),
        }
    });
    if !echo {
        tcsetattr(&tty, OptionalActions::Flush, &original)?;
        // The user's Enter was not echoed either.
        tty.write_all(b"\n")?;
    }
    let mut answer = answer?;
    let length = answer.trim_end_matches(['\r', '\n']).len();
    answer.truncate(length);
    Ok(answer)
}
