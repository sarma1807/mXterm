//! Folders of saved connections. A folder is a path such as `Work/Web`.

use std::collections::{BTreeMap, BTreeSet};

use super::{IncusHost, Session};
use crate::config::Config;

/// Drops empty parts, so `/Work// Web/` and `Work/Web` are the same folder.
pub fn normalize(path: &str) -> String {
    let parts = path.split('/').map(str::trim).filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join("/")
}

pub fn join(parent: &str, name: &str) -> String {
    normalize(&format!("{parent}/{name}"))
}

/// The folder a folder is in; empty for one at the top.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

pub fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Whether `path` is `folder` or somewhere below it.
pub fn is_within(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Config {
    /// Brings folder names into one form and lists every folder in use.
    pub fn tidy_folders(&mut self) {
        let mut all: Vec<String> = Vec::new();
        for folder in self.folder_fields() {
            *folder = normalize(folder);
            let mut path = folder.as_str();
            while !path.is_empty() {
                all.push(path.to_owned());
                path = parent(path);
            }
        }
        all.sort();
        all.dedup();
        self.folders = all;
    }

    /// The folders with a connection or another folder in them.
    pub fn filled_folders(&self) -> BTreeSet<String> {
        let sessions = self.sessions.iter().map(|session| session.folder.as_str());
        let hosts = self.incus.iter().map(|host| host.folder.as_str());
        let parents = self.folders.iter().map(|folder| parent(folder));
        sessions.chain(hosts).chain(parents).map(str::to_owned).collect()
    }

    /// Removes the folders that were filled `before` and are empty now, and then those
    /// that this empties. A new folder is not among them: it is still to be filled.
    pub fn drop_emptied_folders(&mut self, before: &BTreeSet<String>) {
        loop {
            let (filled, count) = (self.filled_folders(), self.folders.len());
            self.folders.retain(|folder| filled.contains(folder) || !before.contains(folder));
            if self.folders.len() == count {
                return;
            }
        }
    }

    /// Renames or moves a folder with everything in it. If `to` already exists,
    /// the two are merged. An empty `to` moves the content to the top.
    pub fn move_folder(&mut self, from: &str, to: &str) -> Result<(), &'static str> {
        if from != to && !to.is_empty() && is_within(to, from) {
            return Err("A folder cannot be moved into itself.");
        }
        for folder in self.folder_fields() {
            if is_within(folder, from) {
                *folder = join(to, &folder[from.len()..]);
            }
        }
        self.tidy_folders();
        Ok(())
    }

    fn folder_fields(&mut self) -> impl Iterator<Item = &mut String> {
        let sessions = self.sessions.iter_mut().map(|session| &mut session.folder);
        let hosts = self.incus.iter_mut().map(|host| &mut host.folder);
        self.folders.iter_mut().chain(sessions).chain(hosts)
    }
}

#[derive(Default)]
pub struct Tree {
    /// By lower-case name, for sorting; the value starts with the full path.
    pub folders: BTreeMap<String, (String, Tree)>,
    pub sessions: Vec<Session>,
    pub hosts: Vec<IncusHost>,
}

impl Tree {
    /// Arranges what `is_shown` accepts. Folders without any of it are left out
    /// if `prune` is set, as when searching.
    pub fn new(
        config: &Config,
        prune: bool,
        is_shown: impl Fn(&str, &dyn std::fmt::Display) -> bool,
    ) -> Self {
        let mut tree = Self::default();
        if !prune {
            for folder in &config.folders {
                tree.at(folder);
            }
        }
        for session in &config.sessions {
            if is_shown(
                &session.id,
                &format_args!("{}\n{}\n{}", session.name, session.address(), session.folder),
            ) {
                tree.at(&session.folder).sessions.push(session.clone());
            }
        }
        for host in &config.incus {
            let groups: Vec<_> = host.groups.iter().map(|group| group.name.as_str()).collect();
            let groups = groups.join("\n");
            if is_shown(&host.id, &format_args!("{}\n{}\n{groups}", host.name, host.folder)) {
                tree.at(&host.folder).hosts.push(host.clone());
            }
        }
        tree.sort();
        tree
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.sessions.is_empty() && self.hosts.is_empty()
    }

    fn at(&mut self, path: &str) -> &mut Self {
        let mut tree = self;
        let mut so_far = String::new();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            so_far = join(&so_far, part);
            // The name itself keeps folders apart that differ only in case.
            let key = format!("{}\0{part}", part.to_lowercase());
            let entry = tree.folders.entry(key);
            tree = &mut entry.or_insert_with(|| (so_far.clone(), Self::default())).1;
        }
        tree
    }

    fn sort(&mut self) {
        self.sessions.sort_by_cached_key(|session| session.name.to_lowercase());
        self.hosts.sort_by_cached_key(|host| host.name.to_lowercase());
        for (_, tree) in self.folders.values_mut() {
            tree.sort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(folders: &[&str]) -> Config {
        let sessions = folders
            .iter()
            .enumerate()
            .map(|(index, folder)| Session {
                id: index.to_string(),
                name: format!("s{index}"),
                host: "h".into(),
                folder: (*folder).into(),
                ..Session::default()
            })
            .collect();
        let mut config = Config { sessions, ..Config::default() };
        config.tidy_folders();
        config
    }

    fn folders_of(config: &Config) -> Vec<&str> {
        config.sessions.iter().map(|session| session.folder.as_str()).collect()
    }

    #[test]
    fn folders_in_use_are_listed_with_their_parents() {
        let config = config(&["", " /Work// Web/", "Home"]);
        assert_eq!(folders_of(&config), ["", "Work/Web", "Home"]);
        assert_eq!(config.folders, ["Home", "Work", "Work/Web"]);
    }

    #[test]
    fn moves_folders_with_their_content() {
        let mut config = config(&["A", "A/B", "A/B/C", "AB", ""]);
        config.move_folder("A/B", "X/Y").unwrap();
        assert_eq!(folders_of(&config), ["A", "X/Y", "X/Y/C", "AB", ""]);
        // Removing a folder is moving its content one level up.
        config.move_folder("X/Y", "X").unwrap();
        assert_eq!(folders_of(&config), ["A", "X", "X/C", "AB", ""]);
        config.move_folder("X", "").unwrap();
        assert_eq!(folders_of(&config), ["A", "", "C", "AB", ""]);
        assert_eq!(config.folders, ["A", "AB", "C"]);
        assert!(config.move_folder("A", "A/D").is_err());
        config.move_folder("A", "AC").unwrap();
        assert_eq!(folders_of(&config)[0], "AC");
    }

    #[test]
    fn folders_vanish_when_they_become_empty() {
        let mut config = config(&["A/B/C", "A2", "D"]);
        config.folders.extend(["New".into(), "D/New".into()]);
        let mut change = |change: &dyn Fn(&mut Config)| {
            let before = config.filled_folders();
            change(&mut config);
            config.tidy_folders();
            config.drop_emptied_folders(&before);
            config.folders.join(" ")
        };
        // One that never held anything stays, and so does the folder it is in.
        assert_eq!(
            change(&|config| config.sessions[2].folder.clear()),
            "A A/B A/B/C A2 D D/New New"
        );
        assert_eq!(change(&|config| config.sessions[0].folder = "New".into()), "A2 D D/New New");
        assert_eq!(change(&|config| config.sessions.clear()), "D D/New");
        assert_eq!(change(&|config| config.move_folder("D/New", "New").unwrap()), "New");
    }

    #[test]
    fn builds_a_sorted_tree() {
        let mut config = config(&["b/z", "B", "a", ""]);
        config.folders.push("empty".into());
        let tree = Tree::new(&config, false, |_, _| true);
        let paths: Vec<_> = tree.folders.values().map(|(path, _)| path.as_str()).collect();
        assert_eq!(paths, ["a", "B", "b", "empty"]);
        assert_eq!(tree.sessions.len(), 1);
        assert_eq!(tree.folders.values().next().unwrap().1.sessions[0].name, "s2");

        let found = Tree::new(&config, true, |_, text| text.to_string().contains("s0"));
        assert_eq!(found.folders.len(), 1);
        assert_eq!(found.folders.values().next().unwrap().1.folders.len(), 1);
    }
}
