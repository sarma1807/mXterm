//! Containers managed by Incus, here or on a server reached over SSH.

use crate::command;

/// Lists every container of the default project as `name,STATUS`.
pub const LIST: [&str; 6] = ["incus", "list", "--format", "csv", "-c", "ns"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    pub name: String,
    pub is_running: bool,
    /// In lower case, as Incus reports it: `running`, `stopped`, `frozen`...
    pub status: String,
}

/// The command that opens a shell in a container. Every word is safe to pass
/// through a remote shell, because names are checked by [`parse_list`].
pub fn shell_command(name: &str) -> [&str; 5] {
    ["incus", "exec", name, "--", "bash"]
}

/// Also resumes a frozen container.
pub fn start_command(name: &str) -> Vec<&str> {
    vec!["incus", "start", "--quiet", name]
}

/// Asks the container to shut down. Gives up after a minute, rather than forcing
/// it or waiting forever.
pub fn stop_command(name: &str) -> Vec<&str> {
    vec!["incus", "stop", "--quiet", "--timeout", "60", name]
}

/// Incus refuses to delete a running container unless it `is_running` here too,
/// so one that was started since the list was read is safe.
pub fn delete_command(name: &str, is_running: bool) -> Vec<&str> {
    let mut command = vec!["incus", "delete", "--quiet"];
    if is_running {
        command.push("--force");
    }
    command.push(name);
    command
}

/// Skips lines that are no container, such as a greeting printed by the
/// server's shell start-up files.
pub fn parse_list(output: &str) -> Vec<Container> {
    let mut containers: Vec<Container> = output
        .lines()
        .filter_map(|line| line.trim().split_once(','))
        .filter(|(name, status)| {
            is_name(name)
                && !status.is_empty()
                && status.chars().all(|c| c.is_ascii_uppercase() || c == ' ')
        })
        .map(|(name, status)| Container {
            name: name.to_owned(),
            is_running: status == "RUNNING",
            status: status.to_lowercase(),
        })
        .collect();
    containers.sort_by(|a, b| a.name.cmp(&b.name));
    containers
}

/// Incus only allows host names. Checked again here, because the list can come
/// from another machine and the name ends up in a command.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Why a command failed.
#[derive(Debug)]
pub struct Failure {
    pub why: String,
    /// Incus was not even reached, so that other commands would fail as well.
    pub is_unreachable: bool,
}

impl Failure {
    pub fn unreachable(why: String) -> Self {
        Self { why, is_unreachable: true }
    }
}

/// Runs a command to completion and returns what it printed, or its error.
pub async fn run(
    arguments: &[String],
    environment: &[(&'static str, String)],
) -> Result<String, Failure> {
    let outcome = command::run(arguments, environment)
        .await
        .map_err(|error| Failure::unreachable(error.message().to_owned()))?;
    if outcome.is_successful {
        return Ok(outcome.output);
    }
    let why = match outcome.errors.as_str() {
        "" => "The command failed without giving a reason.".to_owned(),
        why => why.to_owned(),
    };
    // From `ssh` if it could not connect, and from a shell that finds no `incus`.
    let is_unreachable = matches!(outcome.code, Some(255 | 127));
    Err(Failure { why, is_unreachable })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_and_nothing_else() {
        let output = "Welcome, user!\nweb-1,RUNNING\ndb,STOPPED\nslow,FROZEN\n\
                      x;reboot,RUNNING\n$(id),RUNNING\n-flag,RUNNING\nremote:x,RUNNING\n\
                      a b,RUNNING\nhello, world\n,RUNNING\nodd,\n";
        let found: Vec<_> = parse_list(output)
            .into_iter()
            .map(|container| (container.name, container.status, container.is_running))
            .collect();
        let expected =
            [("db", "stopped", false), ("slow", "frozen", false), ("web-1", "running", true)];
        assert_eq!(found, expected.map(|(name, status, up)| (name.into(), status.into(), up)));
    }
}
