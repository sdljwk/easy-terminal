//! Built-in reference lookups never invoke an external command.
use crate::{renderer as r, store::CmdEntry};
use std::borrow::Cow;

const TERMS: &str = include_str!("../../reference.tsv");
const RULES: &str = include_str!("../../contexts.tsv");

fn lookup(line: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let (kind, query) = match line.split_once(' ') {
        Some(("--abbr", q)) => ("abbr", q.trim()),
        Some(("--dir", q)) => ("dir", q.trim()),
        Some(("--error", q)) => ("error", q.trim()),
        _ => ("", line),
    };
    for row in TERMS.lines() {
        let mut fields = row.split('\t');
        let category = fields.next()?;
        let key = fields.next()?;
        let label = fields.next()?;
        let detail = fields.next()?;
        if !kind.is_empty() && category != kind {
            continue;
        }
        let matched = match category {
            "dir" => query == key || query.trim_end_matches('/') == key,
            "abbr" if kind.is_empty() => query == key,
            "abbr" => query.eq_ignore_ascii_case(key),
            "error" if kind == "error" => {
                query.eq_ignore_ascii_case(label)
                    || query
                        .to_ascii_lowercase()
                        .contains(&key.to_ascii_lowercase())
            }
            _ => query.eq_ignore_ascii_case(key),
        };
        if matched {
            return Some((key, label, detail));
        }
    }
    None
}

pub fn show(line: &str) -> bool {
    if let Some((key, label, detail)) = lookup(line) {
        println!("\n  {} — {}", r::cyan(key), r::bold(label));
        for part in r::wrap_cjk(detail, r::term_bar_width() - 4, "") {
            println!("    {part}");
        }
        println!();
        return true;
    }
    let opt = line.split_whitespace().next().unwrap_or("");
    if matches!(opt, "--abbr" | "--dir" | "--error") {
        eprintln!("No matching entry for {opt}");
        return true;
    }
    false
}

// Match leading subcommands only, never an argument that happens to contain a verb.
pub fn contextual<'a>(cmd: &str, args: &[String], entry: &'a CmdEntry) -> Cow<'a, CmdEntry> {
    let mut result = Cow::Borrowed(entry);
    for row in RULES.lines() {
        let mut fields = row.split('\t');
        let mut words = fields.next().unwrap().split_whitespace();
        if words.next() != Some(cmd) {
            continue;
        }
        if !words
            .enumerate()
            .all(|(i, word)| args.get(i).is_some_and(|arg| arg == word))
        {
            continue;
        }
        if let (Some(flag), Some(root), Some(desc)) = (fields.next(), fields.next(), fields.next())
        {
            result
                .to_mut()
                .flags
                .insert(flag.into(), (root.into(), desc.into()));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn topics_and_commands_do_not_collide() {
        assert_eq!(lookup("SSH").unwrap().1, "Secure Shell");
        assert_eq!(lookup("--abbr ssh").unwrap().0, "SSH");
        assert!(lookup("ssh").is_none());
        assert!(lookup("echo Permission denied").is_none());
        assert_eq!(
            lookup("--error bash: x: Permission denied").unwrap().1,
            "EACCES"
        );
        assert_eq!(lookup("/usr/").unwrap().0, "/usr");
        for row in TERMS.lines() {
            let key = row.split('\t').nth(1).unwrap();
            assert_eq!(lookup(key).unwrap().0, key);
        }
    }
    #[test]
    fn verbs_change_flag_meanings() {
        let b = crate::store::load_runtime_bundle(false);
        for row in RULES.lines() {
            let f: Vec<_> = row.split('\t').collect();
            let mut parts = f[0].split_whitespace();
            let cmd = parts.next().unwrap();
            let args: Vec<String> = parts.map(String::from).collect();
            let entry = contextual(cmd, &args, &b.commands[cmd]);
            assert_eq!(entry.flags[f[1]].1, f[3]);
        }
        let args = ["logs".into(), "run".into()];
        assert_eq!(
            contextual("docker", &args, &b.commands["docker"]).flags["-f"].0,
            "Follow"
        );
    }
}
