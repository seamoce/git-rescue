use git_game_core::{
    agent::Tier,
    cli::completions,
    engine::{DomainEvent, LineKind, Resolution, hash, line_diff},
    levels::Mission,
    session::{Campaign, Session},
};

fn run(session: &mut Session, commands: &[&str]) {
    for command in commands {
        session
            .execute(command)
            .unwrap_or_else(|err| panic!("{command}: {err}"));
    }
}

#[test]
fn unstage_only_the_secret_and_commit_the_code() {
    let mut session = Session::new(Mission::Secrets);
    let env = session.repo().working[".env"].clone();
    let status = session.execute("git status").unwrap().text;
    assert!(status.contains("staged    .env"));
    assert!(
        completions(session.repo(), "git restore --staged .")
            .contains(&"git restore --staged .env".into())
    );
    let diff = session.execute("git diff --staged app.rs").unwrap().text;
    assert!(diff.contains("+    println!(\"Ready to receive requests\");"));
    assert_eq!(session.stats().steps, 0);
    run(&mut session, &["git restore --staged .env"]);
    let out = session.execute("git commit -m 'Ship app fix'").unwrap();
    assert_eq!(session.repo().working[".env"], env);
    assert!(!session.repo().head_tree().contains_key(".env"));
    assert!(out.events.contains(&DomainEvent::LevelSolved(3)));
}

#[test]
fn unstaging_does_not_erase_a_secret_already_in_history() {
    let mut session = Session::new(Mission::Secrets);
    run(&mut session, &["git commit -m 'Accidental leak'"]);
    assert!(!session.checks()[2]);
    run(&mut session, &["git revert HEAD"]);
    assert!(!session.checks()[2]);
    assert!(!session.solved());
}

#[test]
fn preserve_local_notes_while_moving_login_work() {
    let mut session = Session::new(Mission::WrongBranch);
    let login = session.repo().tip();
    let notes = session.repo().working["notes.md"].clone();
    run(
        &mut session,
        &["git branch feat/login", "git reset --mixed HEAD~1"],
    );
    assert_eq!(session.repo().branches["feat/login"], login);
    assert_eq!(session.repo().working["notes.md"], notes);
    assert!(!session.repo().index.contains_key("login.rs"));
    run(&mut session, &["rm login.rs"]);
    assert_eq!(session.stars(), 3);
}

#[test]
fn risky_hint_is_review_only_and_undo_recovers_the_notes() {
    let mut session = Session::new(Mission::WrongBranch);
    run(&mut session, &["git branch feat/login"]);
    let snapshot = session.repo().clone();
    let proposed = session.hint(Tier::Command);
    assert!(proposed.caution.is_some());
    let command = proposed.command.unwrap();
    assert_eq!(command, "git reset --hard HEAD~1");
    assert_eq!(session.repo(), &snapshot);
    assert!(session.execute(&command).unwrap().destructive);
    assert!(!session.checks()[2]);
    assert!(session.undo());
    assert_eq!(session.repo(), &snapshot);
    assert!(session.redo());
    assert!(!session.checks()[2]);
    assert!(session.undo());
    run(&mut session, &["git reset --mixed HEAD~1", "rm login.rs"]);
    assert!(!session.can_redo());
    assert_eq!(session.stars(), 1);
    session.reset();
    assert_eq!(session.stats().hint_cost, 0);
    assert!(session.log().is_empty());
}

#[test]
fn merge_requires_a_resolved_and_tested_tree() {
    let mut session = Session::new(Mission::MergeConflict);
    let main = session.repo().tip();
    let hotfix = session.repo().branches["hotfix/auth"];
    let out = session.execute("git merge hotfix/auth").unwrap();
    assert!(
        out.events
            .contains(&DomainEvent::ConflictDetected("auth.rs".into()))
    );
    let conflict = session.execute("cat auth.rs").unwrap().text;
    assert!(conflict.contains("<<<<<<< HEAD\n"));
    assert!(conflict.contains("=======\n"));
    assert!(conflict.contains(">>>>>>> hotfix/auth\n"));
    assert!(session.execute("git add auth.rs").is_err());
    session.resolve("auth.rs", Resolution::Ours).unwrap();
    assert!(session.execute("test").is_err());
    session.resolve("auth.rs", Resolution::Both).unwrap();
    assert!(session.execute("test").is_err());
    session.resolve("auth.rs", Resolution::Theirs).unwrap();
    assert!(session.execute("test").is_err());
    session
        .edit(
            "auth.rs",
            "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    !locked && active\n}\n",
        )
        .unwrap();
    run(&mut session, &["git add auth.rs"]);
    assert!(session.execute("git commit -m 'Without tests'").is_err());
    run(&mut session, &["test --staged"]);
    session
        .edit(
            "auth.rs",
            "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    active && !locked\n}\n",
        )
        .unwrap();
    run(&mut session, &["git add auth.rs"]);
    assert!(session.execute("git commit -m 'Stale test'").is_err());
    run(&mut session, &["test", "git commit -m 'Merge both rules'"]);
    assert!(session.solved());
    assert_eq!(
        session.repo().commits[&session.repo().tip()].parents,
        [main, hotfix]
    );
}

#[test]
fn standard_merge_route_earns_three_stars() {
    let mut session = Session::new(Mission::MergeConflict);
    run(
        &mut session,
        &[
            "git merge hotfix/auth",
            "edit auth.rs \"pub fn can_sign_in(active: bool, locked: bool) -> bool {\\n    active && !locked\\n}\\n\"",
            "git add auth.rs",
            "test --staged",
            "git commit -m 'Merge auth hotfix'",
        ],
    );
    assert_eq!(session.stars(), 3);
}

#[test]
fn reflog_supports_restoring_the_original_tip_and_replaying_changes() {
    for replay in [false, true] {
        let mut session = Session::new(Mission::Reflog);
        let base = session.repo().branches["main"];
        let out = session.execute("git reflog").unwrap().text;
        let lost = session.repo().resolve_ref("HEAD@{1}").unwrap();
        assert!(out.contains(&format!(
            "{} HEAD@{{1}}: commit: Document the audit event",
            hash(lost)
        )));
        assert!(
            !session
                .repo()
                .reachable(session.repo().branches.values().copied())
                .contains(&lost)
        );
        if replay {
            run(&mut session, &["git cherry-pick HEAD@{1}~1 HEAD@{2}"]);
        } else {
            run(&mut session, &["git reset --hard HEAD@{1}"]);
        }
        assert_eq!(session.repo().branches["main"], base);
        assert_eq!(session.repo().head, "feat/audit");
        assert_eq!(session.stars(), 3);
    }
}

#[test]
fn failed_multi_file_command_is_atomic() {
    let mut session = Session::new(Mission::Secrets);
    run(&mut session, &["git restore --staged app.rs"]);
    let before = session.repo().clone();
    assert!(session.execute("git add app.rs missing").is_err());
    assert_eq!(session.repo(), &before);
    assert!(session.undo());
    assert!(session.repo().index.contains_key("app.rs"));
}

#[test]
fn campaign_unlocks_the_next_mission_and_keeps_the_best_rating() {
    let mut campaign = Campaign::default();
    let mut session = Session::new(Mission::Secrets);
    assert!(!campaign.unlocked(Mission::WrongBranch));
    let hint = session.hint(Tier::Command);
    assert!(session.repo().index.contains_key(".env"));
    run(
        &mut session,
        &[&hint.command.unwrap(), "git commit -m 'Ready'"],
    );
    campaign.record(&session);
    assert_eq!(campaign.best(Mission::Secrets), 2);
    assert!(campaign.unlocked(Mission::WrongBranch));
    assert!(!campaign.unlocked(Mission::MergeConflict));
    session.reset();
    campaign.record(&session);
    assert_eq!(campaign.best(Mission::Secrets), 2);
    campaign.unlock_all = true;
    assert!(campaign.unlocked(Mission::Reflog));
}

#[test]
fn line_diff_preserves_context_and_unterminated_lines() {
    let diff = line_diff("alpha\nremove\nomega", "alpha\nadd\nomega");
    assert_eq!(
        diff.into_iter()
            .map(|line| (line.kind, line.text))
            .collect::<Vec<_>>(),
        [
            (LineKind::Context, "alpha\n"),
            (LineKind::Removed, "remove\n"),
            (LineKind::Added, "add\n"),
            (LineKind::Context, "omega"),
        ]
    );
}
