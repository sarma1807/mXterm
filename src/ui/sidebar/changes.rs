//! Starting, stopping and deleting containers. However many are selected, `incus`
//! gets one command for each, one after the other.

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Duration;

use super::*;

/// Between two commands of a queue, so that the host is not overloaded.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Start,
    Stop,
    Delete,
}

struct Job {
    change: Change,
    /// As it was when the user decided.
    container: Container,
    connection: Option<Rc<Connection>>,
}

/// What is still to be done on a host. Replaced when the host is forgotten, which
/// cancels the rest.
#[derive(Default)]
pub struct Queue {
    jobs: RefCell<VecDeque<Job>>,
    is_running: Cell<bool>,
}

/// The containers a command is meant for, without those that are busy already.
struct Chosen {
    host: String,
    containers: Vec<Container>,
    connection: Option<Rc<Connection>>,
}

impl Sidebar {
    /// `id` is "HOST NAME", and stands for the whole selection if it is part of it.
    fn chosen(&self, id: &str) -> Option<Chosen> {
        let (host, name) = id.rsplit_once(' ')?;
        self.choose(host, &self.chosen_with(host, name))
    }

    /// Everything in a group, also what a search or a closed group hides. `id` is
    /// "HOST GROUP".
    fn chosen_group(&self, id: &str) -> Option<Chosen> {
        let (host, name) = id.split_once(' ')?;
        let group = self.groups(host).into_iter().find(|group| group.name == name)?;
        self.choose(host, &group.containers)
    }

    fn choose(&self, host: &str, names: &[String]) -> Option<Chosen> {
        let hosts = self.imp().hosts.borrow();
        let state = hosts.get(host)?;
        let is_chosen = |c: &&Container| names.contains(&c.name) && !state.busy.contains(&c.name);
        Some(Chosen {
            host: host.to_owned(),
            containers: state.containers.iter().filter(is_chosen).cloned().collect(),
            connection: state.connection.clone(),
        })
    }

    /// How many of the chosen containers can be started, and how many stopped.
    pub(super) fn count_chosen(&self, id: &str) -> (usize, usize) {
        self.chosen(id).map_or((0, 0), |chosen| chosen.count())
    }

    /// The same for a group.
    pub(super) fn count_group(&self, id: &str) -> (usize, usize) {
        self.chosen_group(id).map_or((0, 0), |chosen| chosen.count())
    }

    /// Does to all chosen containers what the one in `id` needs: if that one is
    /// running, the running ones are stopped, otherwise the others are started.
    pub fn toggle_container(&self, id: &str) {
        let Some(chosen) = self.chosen(id) else { return };
        let own = chosen.containers.iter().find(|c| id.rsplit(' ').next() == Some(&c.name));
        match own.map(|container| container.is_running) {
            Some(true) => self.stop_containers(id),
            Some(false) => self.start_containers(id),
            None => {}
        }
    }

    pub fn start_containers(&self, id: &str) {
        self.start(self.chosen(id));
    }

    pub fn stop_containers(&self, id: &str) {
        self.stop(self.chosen(id));
    }

    pub fn start_group(&self, id: &str) {
        self.start(self.chosen_group(id));
    }

    pub fn stop_group(&self, id: &str) {
        self.stop(self.chosen_group(id));
    }

    /// Starts those that are not running.
    fn start(&self, chosen: Option<Chosen>) {
        if let Some(mut chosen) = chosen {
            chosen.containers.retain(|container| !container.is_running);
            self.change_containers(chosen, Change::Start);
        }
    }

    /// Stops those that are running.
    fn stop(&self, chosen: Option<Chosen>) {
        if let Some(mut chosen) = chosen {
            chosen.containers.retain(|container| container.is_running);
            self.change_containers(chosen, Change::Stop);
        }
    }

    pub fn delete_container(&self, id: &str) {
        let (Some(chosen), Some(window)) = (self.chosen(id), self.window()) else { return };
        let Some((heading, body)) = deletion_warning(&chosen.containers) else { return };
        let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
        dialog.add_responses(&[("cancel", "Cancel"), ("delete", "Delete")]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        // Enter must not be enough to lose a container.
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        window.ask(
            &dialog,
            clone!(
                #[weak(rename_to = sidebar)]
                self,
                move |response| {
                    if response == "delete" {
                        sidebar.change_containers(chosen, Change::Delete);
                    }
                }
            ),
        );
    }

    /// Whether containers are still being changed, or waiting for it.
    pub fn is_changing_containers(&self) -> bool {
        self.imp().hosts.borrow().values().any(|state| !state.busy.is_empty())
    }

    fn change_containers(&self, chosen: Chosen, change: Change) {
        let Chosen { host, containers, connection } = chosen;
        if containers.is_empty() {
            return;
        }
        let queue = match self.imp().hosts.borrow_mut().get_mut(&host) {
            Some(state) => {
                for container in containers {
                    if state.busy.insert(container.name.clone()) {
                        let connection = connection.clone();
                        let job = Job { change, container, connection };
                        state.queue.jobs.borrow_mut().push_back(job);
                    }
                }
                state.queue.clone()
            }
            None => return,
        };
        self.refresh();
        if !queue.is_running.replace(true) {
            let context = self.context().clone();
            glib::spawn_future_local(work_off(self.downgrade(), context, host, queue));
        }
    }

    /// Whether the host is still the one the queue was made for.
    fn has_queue(&self, host: &str, queue: &Rc<Queue>) -> bool {
        self.imp().hosts.borrow().get(host).is_some_and(|state| Rc::ptr_eq(&state.queue, queue))
    }

    /// Shows the outcome of a job without asking the host for its list each time.
    fn job_ended(&self, host: &str, job: &Job, is_done: bool) {
        let name = &job.container.name;
        if let Some(state) = self.imp().hosts.borrow_mut().get_mut(host) {
            state.busy.remove(name);
            state.is_stale = state.is_loading;
            if is_done && job.change == Change::Delete {
                state.containers.retain(|container| container.name != *name);
            } else if let (true, Some(container)) =
                (is_done, state.containers.iter_mut().find(|known| known.name == *name))
            {
                container.is_running = job.change == Change::Start;
                container.status = job.change.result().to_owned();
            }
        }
        if is_done && job.change == Change::Delete {
            self.change_groups(host, |host| host.move_to_group(std::slice::from_ref(name), ""));
        }
        self.refresh();
    }
}

impl Chosen {
    /// How many are not running, and how many are.
    fn count(&self) -> (usize, usize) {
        let running = self.containers.iter().filter(|container| container.is_running).count();
        (self.containers.len() - running, running)
    }
}

impl Change {
    fn verb(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Delete => "Delete",
        }
    }

    /// The status of a container afterwards.
    fn result(self) -> &'static str {
        if self == Self::Start { "running" } else { "stopped" }
    }
}

impl Job {
    fn command(&self) -> Vec<&str> {
        let Container { name, is_running, .. } = &self.container;
        match self.change {
            Change::Start => incus::start_command(name),
            Change::Stop => incus::stop_command(name),
            Change::Delete => incus::delete_command(name, *is_running),
        }
    }
}

/// Runs the commands of a queue, then reads the list again and reports what failed.
/// Ends early when the window is closed or the host is forgotten.
async fn work_off(
    sidebar: glib::WeakRef<Sidebar>,
    context: Rc<Context>,
    host: String,
    queue: Rc<Queue>,
) {
    let mut failures: Vec<(Job, String)> = Vec::new();
    let mut skipped: Vec<Job> = Vec::new();
    loop {
        let Some(job) = queue.jobs.borrow_mut().pop_front() else { break };
        let result = run_incus(&context, job.connection.as_deref(), &job.command()).await;
        let Some(this) = sidebar.upgrade() else { return };
        let is_known = this.has_queue(&host, &queue);
        if is_known {
            this.job_ended(&host, &job, result.is_ok());
        }
        if let Err(failure) = result {
            failures.push((job, failure.why));
            if failure.is_unreachable && is_known {
                // The others would fail as well, perhaps each asking for a password.
                skipped.extend(queue.jobs.take());
                skipped.iter().for_each(|job| this.job_ended(&host, job, false));
            }
        }
        if !is_known || queue.jobs.borrow().is_empty() {
            break;
        }
        // The window can be closed during the pause.
        drop(this);
        glib::timeout_future(PAUSE).await;
        if !sidebar.upgrade().is_some_and(|this| this.has_queue(&host, &queue)) {
            break;
        }
    }
    queue.is_running.set(false);
    let Some(sidebar) = sidebar.upgrade() else { return };
    // Also after a failure, which may be due to an outdated list.
    if sidebar.has_queue(&host, &queue) {
        sidebar.fetch(&host);
    }
    if let (Some((heading, body)), Some(window)) = (report(&failures, &skipped), sidebar.window()) {
        window.show_message(&heading, &body);
    }
}

/// Heading and text of the message about what went wrong, if anything did.
fn report(failures: &[(Job, String)], skipped: &[Job]) -> Option<(String, String)> {
    match (failures, skipped) {
        ([], _) => None,
        ([(job, why)], []) => {
            let heading = format!("Could Not {} “{}”", job.change.verb(), job.container.name);
            Some((heading, why.clone()))
        }
        _ => {
            let mut lines: Vec<String> = failures
                .iter()
                .map(|(job, why)| {
                    let verb = job.change.verb().to_lowercase();
                    format!("Could not {verb} “{}”: {why}", job.container.name)
                })
                .collect();
            if !skipped.is_empty() {
                let names = quoted(skipped.iter().map(|job| &job.container));
                lines.push(format!("Not tried after that: {names}"));
            }
            let count = failures.len() + skipped.len();
            Some((format!("{count} Containers Were Not Changed"), lines.join("\n\n")))
        }
    }
}

/// Heading and text of the question before deleting; none if there is nothing to delete.
fn deletion_warning(containers: &[Container]) -> Option<(String, String)> {
    let running = || containers.iter().filter(|container| container.is_running);
    match containers {
        [] => None,
        [container] => {
            let force = "It is running and will be stopped by force. ";
            let force = if container.is_running { force } else { "" };
            let body = format!(
                "{force}“{}”, all its files and its snapshots will be deleted. \
                 This cannot be undone.",
                container.name
            );
            Some(("Delete Container?".to_owned(), body))
        }
        _ => {
            let force = match running().count() {
                0 => String::new(),
                _ => format!("Running, and will be stopped by force: {}.\n\n", quoted(running())),
            };
            let body = format!(
                "{}, with all their files and snapshots, will be deleted.\n\n\
                 {force}This cannot be undone.",
                quoted(containers.iter())
            );
            Some((format!("Delete {} Containers?", containers.len()), body))
        }
    }
}

fn quoted<'a>(containers: impl Iterator<Item = &'a Container>) -> String {
    containers.map(|container| format!("“{}”", container.name)).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(name: &str, is_running: bool) -> Container {
        Container { name: name.into(), is_running, status: String::new() }
    }

    #[test]
    fn the_question_names_everything_that_will_be_lost() {
        assert_eq!(deletion_warning(&[]), None);
        let (heading, body) =
            deletion_warning(&[container("a", true), container("b", false)]).unwrap();
        assert_eq!(heading, "Delete 2 Containers?");
        assert!(body.starts_with("“a”, “b”, with all"));
        assert!(body.contains("stopped by force: “a”."));
        let (_, body) = deletion_warning(&[container("b", false)]).unwrap();
        assert!(!body.contains("force"));
    }

    #[test]
    fn a_report_covers_what_failed_and_what_was_not_tried() {
        let job =
            |name| Job { change: Change::Stop, container: container(name, true), connection: None };
        assert_eq!(report(&[], &[]), None);
        let failures = [(job("a"), "No.".to_owned())];
        let single = ("Could Not Stop “a”".to_owned(), "No.".to_owned());
        assert_eq!(report(&failures, &[]), Some(single));
        let (heading, body) = report(&failures, &[job("b"), job("c")]).unwrap();
        assert_eq!(heading, "3 Containers Were Not Changed");
        assert_eq!(body, "Could not stop “a”: No.\n\nNot tried after that: “b”, “c”");
    }
}
