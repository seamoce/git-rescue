use crate::engine::{
    DomainEvent as E, LineKind, RepoState, ResetMode, Resolution, changes, hash, line_diff, paths,
};
use crate::levels::Mission;
use std::ops::Range;

pub const CHEATSHEET: &[(&str, &str)] = &[
    ("git status", "Inspect the working tree and index"),
    ("git diff [--staged]", "Compare file versions"),
    ("git log [--all]", "Read commit history"),
    ("git add <file>", "Stage the working version"),
    (
        "git restore --staged <file>",
        "Unstage without deleting local work",
    ),
    (
        "git restore <file>",
        "Restore the working file from the index",
    ),
    ("git commit -m \"message\"", "Commit exactly what is staged"),
    ("git branch [name] [ref]", "List or create branches"),
    (
        "git switch [-c] <name>",
        "Switch to a branch; -c creates it",
    ),
    ("git merge <ref>", "Merge into the current branch"),
    ("git merge --abort", "Cancel a pending merge"),
    (
        "git reset [--soft|--mixed|--hard] <ref>",
        "Move HEAD; mixed resets the index; hard also resets tracked files",
    ),
    ("git reflog", "Find previous HEAD positions"),
    (
        "git cherry-pick <ref>...",
        "Replay commits in the order listed",
    ),
    ("git revert <ref>", "Commit the inverse of a change"),
    ("ls / cat <file>", "List or read simulated files"),
    ("rm <file>", "Remove an untracked simulated file"),
    (
        "edit <file> \"text\"",
        "Replace file contents; \\n inserts a newline",
    ),
    (
        "resolve <file> ours|theirs|both",
        "Choose conflict text, then stage it",
    ),
    (
        "test [--staged]",
        "Run mission checks on working or staged files",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputStyle {
    Staged,
    Unstaged,
    Untracked,
    Conflict,
    DiffHeader,
    DiffAdded,
    DiffRemoved,
    CommitHash,
    CurrentRef,
    BranchRef,
    Success,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputHighlight {
    /// A UTF-8 byte range in the command's plain-text output.
    pub range: Range<usize>,
    pub style: OutputStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub highlights: Vec<OutputHighlight>,
    pub events: Vec<E>,
    pub destructive: bool,
}
impl Outcome {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub(crate) fn event(text: impl Into<String>, event: E) -> Self {
        Self {
            events: vec![event],
            ..Self::text(text)
        }
    }
    pub(crate) fn highlight(&mut self, text: &str, style: OutputStyle) {
        let start = self.text.len();
        self.text.push_str(text);
        self.highlights.push(OutputHighlight {
            range: start..self.text.len(),
            style,
        });
    }
    fn next_line(&mut self) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
    }
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    if input.len() > 16_384 {
        return Err("Command is too long.".into());
    }
    let mut words = vec![];
    let mut word = String::new();
    let mut quote = None;
    let mut active = false;
    let mut it = input.chars();
    while let Some(c) = it.next() {
        if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '\'' | '"') {
            quote = Some(c);
            active = true;
        } else if quote.is_none() && c.is_whitespace() {
            if active {
                words.push(std::mem::take(&mut word));
                active = false;
            }
        } else if c == '\\' && quote != Some('\'') {
            word.push(match it.next().ok_or("Trailing backslash.")? {
                'n' if quote.is_some() => '\n',
                't' if quote.is_some() => '\t',
                n => n,
            });
            active = true;
        } else {
            word.push(c);
            active = true;
        }
    }
    if quote.is_some() {
        return Err("Close the quote before running the command.".into());
    }
    if active {
        words.push(word);
    }
    Ok(words)
}

pub(crate) fn run(repo: &mut RepoState, mission: Mission, input: &str) -> Result<Outcome, String> {
    let tokens = tokenize(input)?;
    let args: Vec<_> = tokens.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] => return Err("Enter a command.".into()),
        ["help"] | ["git", "help"] => Outcome::text(
            CHEATSHEET
                .iter()
                .map(|(c, d)| format!("{c}  ·  {d}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ["ls"] => Outcome::text(repo.working.keys().cloned().collect::<Vec<_>>().join("  ")),
        ["cat", p] => Outcome::text(
            repo.working
                .get(*p)
                .ok_or_else(|| format!("Unknown working file: {p}"))?
                .clone(),
        ),
        ["rm", path] => {
            if repo.index.contains_key(*path) || repo.head_tree().contains_key(*path) {
                return Err("This helper only removes untracked files.".into());
            }
            let removed = repo
                .working
                .remove(*path)
                .ok_or_else(|| format!("Unknown working file: {path}"))?;
            let redundant = repo
                .reachable(repo.branches.values().copied())
                .into_iter()
                .any(|id| repo.commits[&id].tree.get(*path) == Some(&removed));
            Outcome {
                destructive: !redundant,
                ..Outcome::event(
                    format!("Removed {path} from the working tree."),
                    E::FileEdited((*path).into()),
                )
            }
        }
        ["edit", file, text] => {
            repo.edit(file, text)?;
            Outcome::event(format!("Saved {file}."), E::FileEdited((*file).into()))
        }
        ["resolve", file, side] => {
            let choice = match *side {
                "ours" => Resolution::Ours,
                "theirs" => Resolution::Theirs,
                "both" => Resolution::Both,
                _ => return Err("Choose ours, theirs, or both.".into()),
            };
            resolve(repo, file, choice)?
        }
        ["test"] | ["test", "--staged"] => {
            let tree = if args.len() == 2 {
                &repo.index
            } else {
                &repo.working
            };
            if args.len() == 2 && repo.conflicts().next().is_some() {
                return Err("FAIL · stage the conflict resolutions first.".into());
            }
            mission.validate_tests(tree)?;
            repo.tested_tree = Some(tree.clone());
            let mut out = Outcome::event("", E::TestsPassed);
            out.highlight("PASS · mission tests passed.", OutputStyle::Success);
            out
        }
        ["git", "status"] | ["git", "status", "--short"] => {
            let mut out = Outcome::text(format!("On branch {}", repo.head));
            if let Some(merge) = &repo.merge {
                out.text.push_str(&format!("\nMerging {}", merge.branch));
            }
            let conflicted: Vec<_> = repo.conflicts().collect();
            for p in &conflicted {
                out.next_line();
                out.highlight(&format!("  CONFLICT  {p}"), OutputStyle::Conflict);
            }
            for p in changes(repo.head_tree(), &repo.index) {
                if !conflicted.contains(&p.as_str()) {
                    out.next_line();
                    out.highlight(&format!("  staged    {p}"), OutputStyle::Staged);
                }
            }
            for p in changes(&repo.index, &repo.working) {
                if !conflicted.contains(&p.as_str()) {
                    let (label, style) =
                        if !repo.index.contains_key(&p) && !repo.head_tree().contains_key(&p) {
                            ("untracked", OutputStyle::Untracked)
                        } else {
                            ("unstaged ", OutputStyle::Unstaged)
                        };
                    out.next_line();
                    out.highlight(&format!("  {label}  {p}"), style);
                }
            }
            if repo.merge.is_none() && out.highlights.is_empty() {
                out.text.push_str("\nWorking tree clean.");
            }
            out
        }
        ["git", "diff", rest @ ..] => {
            let mut staged = false;
            let mut file = None;
            for arg in rest.iter().filter(|&&arg| arg != "--") {
                match *arg {
                    "--staged" | "--cached" => staged = true,
                    p if file.is_none() && !p.starts_with('-') => file = Some(p),
                    _ => return Err("Use git diff [--staged] [file].".into()),
                }
            }
            let (old, new) = if staged {
                (repo.head_tree(), &repo.index)
            } else {
                (&repo.index, &repo.working)
            };
            let mut out = Outcome::default();
            for p in changes(old, new) {
                if file.is_some_and(|f| f != p) || !staged && !old.contains_key(&p) {
                    continue;
                }
                out.next_line();
                out.highlight(&format!("--- a/{p}\n+++ b/{p}"), OutputStyle::DiffHeader);
                for line in line_diff(
                    old.get(&p).map_or("", String::as_str),
                    new.get(&p).map_or("", String::as_str),
                ) {
                    out.next_line();
                    let text = line.text.trim_end_matches('\n');
                    match line.kind {
                        LineKind::Context => {
                            out.text.push(' ');
                            out.text.push_str(text);
                        }
                        LineKind::Added => {
                            out.highlight(&format!("+{text}"), OutputStyle::DiffAdded)
                        }
                        LineKind::Removed => {
                            out.highlight(&format!("-{text}"), OutputStyle::DiffRemoved)
                        }
                    }
                }
            }
            if out.text.is_empty() {
                out.text.push_str("No changes in this comparison.");
            }
            out
        }
        ["git", "log", options @ ..]
            if options
                .iter()
                .all(|o| ["--oneline", "--all", "--graph"].contains(o)) =>
        {
            let tips = if options.contains(&"--all") {
                repo.branches.values().copied().collect()
            } else {
                vec![repo.tip()]
            };
            let mut out = Outcome::default();
            for id in repo.reachable(tips).into_iter().rev() {
                out.next_line();
                if options.contains(&"--graph") {
                    out.text.push_str("* ");
                }
                out.highlight(&hash(id), OutputStyle::CommitHash);
                out.text.push(' ');
                let mut refs = repo
                    .branches
                    .iter()
                    .filter(|&(_, &tip)| tip == id)
                    .peekable();
                if refs.peek().is_some() {
                    out.text.push('(');
                    while let Some((branch, _)) = refs.next() {
                        if branch == &repo.head {
                            out.highlight("HEAD ->", OutputStyle::CurrentRef);
                            out.text.push(' ');
                        }
                        out.highlight(branch, OutputStyle::BranchRef);
                        if refs.peek().is_some() {
                            out.text.push_str(", ");
                        }
                    }
                    out.text.push_str(") ");
                }
                out.text.push_str(&repo.commits[&id].message);
            }
            out
        }
        ["git", "reflog"] => {
            let mut out = Outcome::default();
            for (n, entry) in repo.reflog.iter().rev().enumerate() {
                out.next_line();
                out.highlight(&hash(entry.to), OutputStyle::CommitHash);
                out.text.push(' ');
                out.highlight(&format!("HEAD@{{{n}}}"), OutputStyle::CurrentRef);
                out.text.push_str(": ");
                out.text.push_str(&entry.action);
            }
            out
        }
        ["git", "add", rest @ ..] if !rest.is_empty() => {
            let files: Vec<_> = if rest == ["."] || rest == ["-A"] {
                paths(&repo.index, &repo.working)
            } else {
                rest.iter()
                    .filter(|&&p| p != "--")
                    .map(|p| p.to_string())
                    .collect()
            };
            for file in &files {
                repo.add(file)?;
            }
            Outcome {
                events: files.iter().cloned().map(E::FileStaged).collect(),
                ..Outcome::text(format!("Staged: {}", files.join(", ")))
            }
        }
        ["git", "restore", rest @ ..] => {
            let (staged, files) = if let ["--staged", files @ ..] = rest {
                (true, files)
            } else {
                (false, rest)
            };
            let mut out = Outcome::text(if staged {
                "Updated staging index."
            } else {
                "Restored working files from the index."
            });
            let mut count = 0;
            for &p in files.iter().filter(|&&p| p != "--") {
                out.destructive |= repo.restore(p, staged)?;
                out.events.push(E::FileRestored(p.into()));
                count += 1;
            }
            if count == 0 {
                return Err("Use git restore [--staged] <file>.".into());
            }
            out
        }
        ["git", "commit", "-m", message] => commit(repo, mission, message)?,
        ["git", "branch"] => {
            let mut out = Outcome::default();
            for (branch, id) in &repo.branches {
                out.next_line();
                if branch == &repo.head {
                    out.text.push_str("* ");
                    out.highlight(&format!("{branch:<16}"), OutputStyle::BranchRef);
                } else {
                    out.text.push_str(&format!("  {branch:<16}"));
                }
                out.text.push(' ');
                out.highlight(&hash(*id), OutputStyle::CommitHash);
            }
            out
        }
        ["git", "branch", name] | ["git", "branch", name, _] => {
            let at = repo.resolve_ref(args.get(3).copied().unwrap_or("HEAD"))?;
            repo.branch(name, at)?;
            Outcome::event(
                format!("Created {name} at {}.", hash(at)),
                E::BranchCreated((*name).into()),
            )
        }
        ["git", "switch", name] | ["git", "checkout", name] => {
            repo.switch(name)?;
            Outcome::event(format!("On branch {name}."), E::HeadMoved(repo.tip()))
        }
        ["git", "switch", "-c", name]
        | ["git", "checkout", "-b", name]
        | ["git", "switch", "-c", name, _] => {
            let at = repo.resolve_ref(args.get(4).copied().unwrap_or("HEAD"))?;
            repo.branch(name, at)?;
            repo.switch(name)?;
            Outcome {
                events: vec![E::BranchCreated((*name).into()), E::HeadMoved(at)],
                ..Outcome::text(format!("Created and switched to {name}."))
            }
        }
        ["git", "reset", rest @ ..] => {
            let (mode, at) = match rest {
                ["--soft", at] => (ResetMode::Soft, *at),
                ["--hard", at] => (ResetMode::Hard, *at),
                ["--mixed", at] => (ResetMode::Mixed, *at),
                ["--soft"] => (ResetMode::Soft, "HEAD"),
                ["--hard"] => (ResetMode::Hard, "HEAD"),
                ["--mixed"] | [] => (ResetMode::Mixed, "HEAD"),
                [at] if !at.starts_with('-') => (ResetMode::Mixed, *at),
                _ => return Err("Use git reset [--soft|--mixed|--hard] [ref].".into()),
            };
            let id = repo.resolve_ref(at)?;
            let destructive = repo.reset(id, mode, at)?;
            let msg = if destructive {
                " Local changes were discarded. Use Undo to recover them."
            } else {
                ""
            };
            Outcome {
                destructive,
                ..Outcome::event(
                    format!("HEAD is now at {}.{msg}", hash(id)),
                    E::HeadMoved(id),
                )
            }
        }
        ["git", "merge", "--abort"] => {
            repo.abort_merge()?;
            Outcome::text("Merge aborted.")
        }
        ["git", "merge", branch] => {
            let (text, events) = repo.merge(branch)?;
            let mut out = Outcome {
                events,
                ..Outcome::default()
            };
            if out
                .events
                .iter()
                .any(|e| matches!(e, E::ConflictDetected(_)))
            {
                out.highlight(&text, OutputStyle::Conflict);
            } else {
                out.text = text;
            }
            out
        }
        ["git", "revert", at] => {
            let id = repo.replay(repo.resolve_ref(at)?, true)?;
            Outcome {
                events: vec![E::CommitCreated(id), E::HeadMoved(id)],
                ..Outcome::text(format!("Created revert {}.", hash(id)))
            }
        }
        ["git", "cherry-pick", refs @ ..] if !refs.is_empty() => {
            let mut out = Outcome::default();
            for at in refs {
                let id = repo.replay(repo.resolve_ref(at)?, false)?;
                out.events.extend([E::CommitCreated(id), E::HeadMoved(id)]);
                out.text
                    .push_str(&format!("Replayed {at} as {}.\n", hash(id)));
            }
            out
        }
        _ => return Err("Unknown command or arguments. Enter help for supported commands.".into()),
    };
    Ok(result)
}

pub(crate) fn resolve(
    repo: &mut RepoState,
    file: &str,
    choice: Resolution,
) -> Result<Outcome, String> {
    repo.resolve_conflict(file, choice)?;
    Ok(Outcome::event(
        format!("Updated {file} with {choice:?}. Review and stage the result."),
        E::FileEdited(file.into()),
    ))
}

fn commit(repo: &mut RepoState, mission: Mission, message: &str) -> Result<Outcome, String> {
    if mission == Mission::MergeConflict
        && repo.merge.is_some()
        && repo.conflicts().next().is_none()
        && repo.tested_tree.as_ref() != Some(&repo.index)
    {
        return Err("Run test --staged before committing this merge.".into());
    }
    let id = repo.commit(message)?;
    Ok(Outcome {
        events: vec![E::CommitCreated(id), E::HeadMoved(id)],
        ..Outcome::text(format!("[{} {}] {message}", repo.head, hash(id)))
    })
}

pub fn completions(repo: &RepoState, input: &str) -> Vec<String> {
    let mut options = vec![
        "git",
        "ls",
        "cat",
        "edit",
        "rm",
        "resolve",
        "test",
        "test --staged",
        "help",
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<Vec<_>>();
    for (command, _) in CHEATSHEET.iter().filter(|(c, _)| c.starts_with("git ")) {
        options.push(
            command
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    options.extend(
        [
            "git restore --staged",
            "git diff --staged",
            "git commit -m",
            "git switch -c",
            "git reset --soft",
            "git reset --mixed",
            "git reset --hard",
        ]
        .map(str::to_string),
    );
    for path in paths(repo.head_tree(), &repo.working)
        .into_iter()
        .chain(repo.index.keys().cloned())
    {
        for cmd in [
            "cat",
            "edit",
            "rm",
            "git add",
            "git restore",
            "git restore --staged",
            "git diff",
            "git diff --staged",
        ] {
            options.push(format!("{cmd} {path}"));
        }
    }
    let mut refs = repo.branches.keys().cloned().collect::<Vec<_>>();
    refs.extend(["HEAD", "HEAD~1", "HEAD~2"].map(str::to_string));
    refs.extend(repo.commits.keys().map(|&id| hash(id)));
    refs.extend(
        repo.reflog
            .iter()
            .enumerate()
            .map(|(n, _)| format!("HEAD@{{{n}}}")),
    );
    for r in refs {
        for cmd in [
            "git switch",
            "git merge",
            "git reset",
            "git reset --soft",
            "git reset --mixed",
            "git reset --hard",
            "git revert",
            "git cherry-pick",
        ] {
            if cmd != "git switch" || repo.branches.contains_key(&r) {
                options.push(format!("{cmd} {r}"));
            }
        }
    }
    options.sort();
    options.dedup();
    options.retain(|s| s.starts_with(input) && s != input);
    options
}
