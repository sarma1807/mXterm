use std::path::{Path, PathBuf};

use super::Session;

const FOLDER: &str = "SSH config";
/// OpenSSH's own limit on nested `Include` files.
const MAX_DEPTH: u32 = 16;

/// Creates a session for each host alias in an OpenSSH client configuration.
///
/// Only the alias is copied. `ssh` keeps reading the rest from the file, so
/// later changes there apply without importing again.
pub fn from_ssh_config(file: &Path) -> Vec<Session> {
    let mut aliases = Vec::new();
    read_aliases(file, file.parent().unwrap_or(Path::new("/")), 0, &mut aliases);
    aliases
        .into_iter()
        .map(|alias| Session {
            id: Session::new_id(),
            name: alias.clone(),
            folder: FOLDER.to_owned(),
            host: alias,
            ..Session::default()
        })
        .filter(|session| session.validate().is_ok())
        .collect()
}

fn read_aliases(file: &Path, base: &Path, depth: u32, aliases: &mut Vec<String>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(text) = std::fs::read(file) else { return };
    for line in String::from_utf8_lossy(&text).lines() {
        let line = line.trim();
        // Both `Host name` and `Host=name` are valid.
        let split = line.find(|c: char| c.is_whitespace() || c == '=');
        let Some((keyword, rest)) = split.map(|at| line.split_at(at)) else { continue };
        let words = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
        let words = words.split_whitespace().map(|word| word.trim_matches('"'));
        if keyword.eq_ignore_ascii_case("host") {
            for word in words.take_while(|word| !word.starts_with('#')) {
                let is_pattern = word.contains(['*', '?', '!']);
                if !is_pattern && !aliases.iter().any(|known| known == word) {
                    aliases.push(word.to_owned());
                }
            }
        } else if keyword.eq_ignore_ascii_case("include") {
            for path in words.flat_map(|word| expand(word, base)) {
                read_aliases(&path, base, depth + 1, aliases);
            }
        }
    }
}

/// Resolves an `Include` path, with `*` and `?` allowed in the file name.
fn expand(word: &str, base: &Path) -> Vec<PathBuf> {
    let path = match word.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest),
        None => base.join(word),
    };
    let Some((folder, pattern)) = path.parent().zip(path.file_name().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    if !pattern.contains(['*', '?']) {
        return vec![path];
    }
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            name.to_str().is_some_and(|name| {
                // Like a shell, a wildcard does not match hidden files.
                (!name.starts_with('.') || pattern.starts_with('.'))
                    && matches_pattern(pattern.as_bytes(), name.as_bytes())
            })
        })
        .map(|entry| entry.path())
        .collect();
    matches.sort();
    matches
}

fn matches_pattern(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, None) => true,
        (Some((b'*', rest)), _) => {
            (0..=name.len()).any(|skipped| matches_pattern(rest, &name[skipped..]))
        }
        (Some((b'?', pattern)), Some((_, name))) => matches_pattern(pattern, name),
        (Some((a, pattern)), Some((b, name))) if a == b => matches_pattern(pattern, name),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn imports_aliases_but_not_patterns() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("conf.d")).unwrap();
        fs::write(folder.path().join("conf.d/b.conf"), "Host included\n  Port 22\n").unwrap();
        fs::write(folder.path().join("conf.d/.hidden.conf"), "Host hidden\n").unwrap();
        fs::write(folder.path().join("conf.d/skip.txt"), "Host skipped\n").unwrap();
        let config = folder.path().join("config");
        fs::write(
            &config,
            "# Host commented\nInclude conf.d/*.conf missing\nInclude config\n\
             HOST web web2 *.example.com !bad # note\n  HostName 10.0.0.1\n\
             host=\"db\"\nHost *\nHost web -oProxyCommand=evil\nMatch host x\n",
        )
        .unwrap();
        let names: Vec<_> = from_ssh_config(&config).into_iter().map(|s| s.host).collect();
        assert_eq!(names, ["included", "web", "web2", "db"]);
        assert!(from_ssh_config(&folder.path().join("nothing")).is_empty());
    }
}
