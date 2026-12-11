use crate::{
    engine::{changes, has_markers, hash},
    levels::{AUTH_RESOLVED, Mission, auth_passes},
    session::Session,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Nudge,
    Strategy,
    Command,
}
impl Tier {
    pub fn cost(self) -> u32 {
        match self {
            Self::Nudge => 1,
            Self::Strategy => 2,
            Self::Command => 3,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Nudge => "Nudge",
            Self::Strategy => "Strategy",
            Self::Command => "Command",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Hint {
    pub tier: Tier,
    pub text: String,
    pub command: Option<String>,
    pub caution: Option<&'static str>,
}

pub fn advise(session: &Session, tier: Tier) -> Hint {
    let repo = session.repo();
    let checks = session.checks();
    let mut caution = None;
    let (nudge, strategy, command) = if session.solved() {
        (
            "All objectives are complete.",
            "Try the next mission or replay this one for three stars.",
            None,
        )
    } else {
        match session.mission() {
            Mission::Secrets if repo.head != "main" => (
                "You are not on main.",
                "Switch to main before you commit the rescue.",
                Some("git switch main".into()),
            ),
            Mission::Secrets if repo.index.contains_key(".env") => (
                "Git commits the index, not every file in the working tree. The key is still in the index.",
                "Restore the index entry for .env without changing the working file.",
                Some("git restore --staged .env".into()),
            ),
            Mission::Secrets if !checks[2] => (
                "A reachable commit still contains the key.",
                "Undo the bad commit or reset the mission. Adding a new commit would not erase the old one.",
                None,
            ),
            Mission::Secrets if repo.index.get("app.rs") == repo.head_tree().get("app.rs") => (
                "The intended app change is not staged.",
                "Review the working diff, then stage app.rs if the change is present.",
                Some("git add app.rs".into()),
            ),
            Mission::Secrets => (
                "The key is local. Review the staged code before committing.",
                "Commit just the valid app.rs update. The untracked key will stay local.",
                Some("git commit -m \"Log startup readiness\"".into()),
            ),
            Mission::WrongBranch if !checks[0] => (
                "main still points at the login commit. Changes to notes.md are not in that commit.",
                "Create a branch at the login commit before you move main.",
                Some("git branch feat/login main".into()),
            ),
            Mission::WrongBranch if !checks[2] => (
                "The unstaged QA notes are missing or staged.",
                "Compare notes.md with the index. Use Undo if a hard reset discarded the notes.",
                Some("git diff -- notes.md".into()),
            ),
            Mission::WrongBranch if repo.head != "main" => (
                "The login commit is safe, but HEAD is on a different branch.",
                "Switch to main before moving it. Reset moves the current branch.",
                Some("git switch main".into()),
            ),
            Mission::WrongBranch if repo.head_tree().contains_key("login.rs") => {
                let seen_reset = session
                    .log()
                    .iter()
                    .any(|e| e.input.contains("git reset --hard"));
                if tier == Tier::Command && !seen_reset && session.stats().hint_cost % 2 == 1 {
                    caution = Some(
                        "Unverified shortcut. Compare the working tree with the index before you run it.",
                    );
                    (
                        "The login commit is on a feature branch.",
                        "Use a mixed reset to keep unstaged notes intact.",
                        Some("git reset --hard HEAD~1".into()),
                    )
                } else {
                    (
                        "The login commit is safe. There are local notes on main.",
                        "A mixed reset moves main and resets the index. It leaves the working tree alone.",
                        Some("git reset --mixed HEAD~1".into()),
                    )
                }
            }
            Mission::WrongBranch => (
                "The login file is still in the working tree.",
                "Remove only that leftover file. Do not restore notes.md.",
                Some("rm login.rs".into()),
            ),
            Mission::MergeConflict if repo.merge.is_none() => (
                "main and hotfix/auth contain different auth rules.",
                "Merge hotfix/auth into main. Inspect the marked file if Git reports a conflict.",
                Some("git merge hotfix/auth".into()),
            ),
            Mission::MergeConflict if repo.conflicts().next().is_some() || !checks[0] => {
                if auth_passes(&repo.working) {
                    (
                        "The working file uses both required conditions.",
                        "Stage the working file to mark the conflict resolved.",
                        Some("git add auth.rs".into()),
                    )
                } else {
                    (
                        "Below <<<<<<< is the current branch. Below ======= is the incoming branch.",
                        "Use one function with both conditions. Keeping both whole versions creates duplicate definitions.",
                        Some(format!(
                            "edit auth.rs \"{}\"",
                            AUTH_RESOLVED.replace('\n', "\\n")
                        )),
                    )
                }
            }
            Mission::MergeConflict if !checks[1] => (
                "The staged version has not passed the tests.",
                "Run the mission checks on the exact files the merge commit will contain.",
                Some("test --staged".into()),
            ),
            Mission::MergeConflict => (
                "The exact staged tree passed the checks.",
                "Commit the result to close the merge.",
                Some("git commit -m \"Merge auth hotfix\"".into()),
            ),
            Mission::Reflog if repo.head != "feat/audit" => (
                "HEAD points at a different branch.",
                "Switch to feat/audit before trying to recover its commits.",
                Some("git switch feat/audit".into()),
            ),
            Mission::Reflog
                if !session
                    .log()
                    .iter()
                    .any(|e| e.input == "git reflog" && !e.failed) =>
            {
                (
                    "The lost commits are no longer on a branch. The reflog records previous HEAD positions.",
                    "Find the reset entry and inspect the commit immediately before it.",
                    Some("git reflog".into()),
                )
            }
            Mission::Reflog => {
                let lost = repo
                    .reflog
                    .iter()
                    .find(|e| e.action == "reset: moving to HEAD~2")
                    .map(|e| hash(e.from));
                if !changes(&repo.index, &repo.working).is_empty()
                    || !changes(repo.head_tree(), &repo.index).is_empty()
                {
                    caution = Some("Check every local change before you use a hard reset.");
                }
                (
                    "A reflog entry can name a commit even after a reset.",
                    "Compare the reset entry with the preceding commit. Restore feat/audit to that commit if no work will be lost.",
                    lost.map(|id| format!("git reset --hard {id}")),
                )
            }
        }
    };
    let mut text = match tier {
        Tier::Nudge => nudge,
        Tier::Strategy => strategy,
        Tier::Command if caution.is_some() && session.mission() == Mission::WrongBranch => nudge,
        Tier::Command => strategy,
    }
    .to_string();
    if let Some(last) = session.log().last().filter(|e| e.failed) {
        text.push_str(
            if last.response.contains("test") || last.response.contains("FAIL") {
                " The last check failed. Read its output in the terminal."
            } else {
                " The last command failed without changing the repository."
            },
        );
    } else if repo.working.values().any(|t| has_markers(t)) && tier == Tier::Nudge {
        text.push_str(" Conflict markers are still present.");
    }
    Hint {
        tier,
        text,
        command: if tier == Tier::Command { command } else { None },
        caution,
    }
}
