//! Groups of containers in the sidebar. They exist only in this app: Incus knows
//! nothing about them, and the containers are not touched.

use serde::{Deserialize, Serialize};

use super::IncusHost;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Group {
    pub name: String,
    /// Names of containers. Some may no longer exist, or not right now.
    #[serde(default)]
    pub containers: Vec<String>,
}

impl IncusHost {
    /// The group a container is in; empty for none.
    pub fn group_of(&self, container: &str) -> &str {
        let holds = |group: &&Group| group.containers.iter().any(|name| name == container);
        self.groups.iter().find(holds).map_or("", |group| &group.name)
    }

    /// Moves containers to a group, which is created if needed. An empty `group`
    /// takes them out of theirs. Groups that this empties are removed.
    pub fn move_to_group(&mut self, containers: &[String], group: &str) {
        for known in &mut self.groups {
            known.containers.retain(|name| !containers.contains(name));
        }
        self.groups.retain(|known| !known.containers.is_empty());
        if group.is_empty() {
            return;
        }
        let index = self.groups.iter().position(|known| known.name == group);
        let index = index.unwrap_or_else(|| {
            self.groups.push(Group { name: group.to_owned(), containers: Vec::new() });
            self.groups.len() - 1
        });
        let members = &mut self.groups[index].containers;
        members.extend_from_slice(containers);
        members.sort();
        members.dedup();
        self.groups.sort_by_cached_key(|group| (group.name.to_lowercase(), group.name.clone()));
    }

    /// Merges the two if `to` already exists.
    pub fn rename_group(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        if let Some(index) = self.groups.iter().position(|group| group.name == from) {
            let group = self.groups.remove(index);
            self.move_to_group(&group.containers, to);
        }
    }

    /// Whether none of the group's containers is among the `existing` ones.
    pub fn is_deserted(group: &Group, existing: &[String]) -> bool {
        !group.containers.iter().any(|name| existing.contains(name))
    }

    pub fn remove_group(&mut self, name: &str) {
        self.groups.retain(|group| group.name != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(host: &IncusHost) -> Vec<String> {
        let groups = host.groups.iter();
        groups.map(|group| format!("{}: {}", group.name, group.containers.join(" "))).collect()
    }

    #[test]
    fn a_container_is_in_one_group_at_most() {
        let names = |names: &str| names.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut host = IncusHost::default();
        host.move_to_group(&names("b a"), "web");
        host.move_to_group(&names("c"), "Data");
        assert_eq!(shown(&host), ["Data: c", "web: a b"]);
        host.move_to_group(&names("a c"), "web");
        assert_eq!(shown(&host), ["web: a b c"]);
        assert_eq!((host.group_of("a"), host.group_of("x")), ("web", ""));
        host.move_to_group(&names("a"), "");
        host.move_to_group(&names("a"), "Data");
        host.rename_group("web", "web");
        host.rename_group("web", "Data");
        host.rename_group("missing", "other");
        assert_eq!(shown(&host), ["Data: a b c"]);
        let existing = names("c d");
        assert!(!IncusHost::is_deserted(&host.groups[0], &existing));
        assert!(IncusHost::is_deserted(&host.groups[0], &existing[1..]));
        host.remove_group("Data");
        assert_eq!(host.group_of("a"), "");
    }
}
