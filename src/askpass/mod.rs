//! Hands a saved password to `ssh` through its askpass mechanism.
//!
//! `ssh` runs this same executable as its askpass helper (see [`helper`]). The
//! helper sends the prompt and a token over a private socket to the running app
//! (see [`server`]), which answers with the password or declines. When it
//! declines, the helper asks in the terminal, just as `ssh` would have.

pub mod helper;
pub mod server;

pub const SOCKET_VARIABLE: &str = "MXTERM_ASKPASS_SOCKET";
pub const TOKEN_VARIABLE: &str = "MXTERM_ASKPASS_TOKEN";

/// First byte of a reply that carries a password.
const PASSWORD: u8 = b'P';
/// The user was asked and declined, so the helper must fail.
const CANCELLED: u8 = b'C';

/// Whether `prompt` is OpenSSH asking for the password of exactly `login`
/// (`user@host`). Anything unfamiliar is not, and goes to the user instead.
fn asks_for_password(prompt: &str, login: &str) -> bool {
    // "password" authentication: `user@host's password: `
    if prompt.strip_prefix(login) == Some("'s password: ") {
        return true;
    }
    // "keyboard-interactive": OpenSSH puts `(user@host) ` before the server's
    // own text, which could also be asking for a one-time code.
    prompt
        .strip_prefix('(')
        .and_then(|rest| rest.strip_prefix(login))
        .and_then(|rest| rest.strip_prefix(") "))
        .is_some_and(|question| question.trim().eq_ignore_ascii_case("password:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_password_prompts_for_the_same_login() {
        let login = "me@10.0.0.1";
        for prompt in
            ["me@10.0.0.1's password: ", "(me@10.0.0.1) Password: ", "(me@10.0.0.1) password:"]
        {
            assert!(asks_for_password(prompt, login), "{prompt}");
        }
        for prompt in [
            "me@10.0.0.11's password: ",
            "me@10.0.0.2's password: ",
            "root@10.0.0.1's password: ",
            "xme@10.0.0.1's password: ",
            "(me@10.0.0.2) Password: ",
            "(me@10.0.0.1) Verification code: ",
            "(me@10.0.0.1) New password: ",
            "Enter passphrase for key '/home/me/.ssh/id_ed25519': ",
            "Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
            "Password: ",
            "",
        ] {
            assert!(!asks_for_password(prompt, login), "{prompt}");
        }
    }
}
