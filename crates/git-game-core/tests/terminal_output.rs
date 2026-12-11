use git_game_core::{
    cli::{Outcome, OutputStyle},
    levels::Mission,
    session::Session,
};

fn highlights(out: &Outcome) -> Vec<(OutputStyle, &str)> {
    out.highlights
        .iter()
        .map(|span| (span.style, &out.text[span.range.clone()]))
        .collect()
}

#[test]
fn status_highlights_index_working_tree_and_untracked_rows() {
    let mut session = Session::new(Mission::Secrets);
    session.execute("git restore --staged .env").unwrap();
    session.edit("app.rs", "// another working edit\n").unwrap();

    let out = session.execute("git status").unwrap();
    assert_eq!(
        highlights(&out),
        [
            (OutputStyle::Staged, "  staged    app.rs"),
            (OutputStyle::Untracked, "  untracked  .env"),
            (OutputStyle::Unstaged, "  unstaged   app.rs"),
        ]
    );
    let entry = session.log().last().unwrap();
    assert_eq!(entry.response, out.text);
    assert_eq!(entry.highlights, out.highlights);
}

#[test]
fn status_highlights_conflicts_instead_of_reporting_them_as_edits() {
    let mut session = Session::new(Mission::MergeConflict);
    session.execute("git merge hotfix/auth").unwrap();
    let out = session.execute("git status").unwrap();
    assert_eq!(
        highlights(&out),
        [
            (OutputStyle::Conflict, "  CONFLICT  auth.rs"),
            (OutputStyle::Staged, "  staged    hotfix.md"),
        ]
    );
}

#[test]
fn diff_distinguishes_headers_and_changes_and_leaves_file_content_plain() {
    let mut session = Session::new(Mission::Secrets);
    session.edit("app.rs", "PASS · café\n").unwrap();
    let out = session.execute("git diff app.rs").unwrap();
    let spans = highlights(&out);
    assert_eq!(
        spans[0],
        (OutputStyle::DiffHeader, "--- a/app.rs\n+++ b/app.rs")
    );
    assert!(
        spans
            .iter()
            .any(|(style, text)| *style == OutputStyle::DiffRemoved && text.starts_with('-'))
    );
    assert!(spans.contains(&(OutputStyle::DiffAdded, "+PASS · café")));
    assert!(session.execute("cat app.rs").unwrap().highlights.is_empty());
}

#[test]
fn history_highlights_hashes_and_refs_but_not_commit_messages() {
    let mut session = Session::new(Mission::Secrets);
    let out = session.execute("git log --oneline").unwrap();
    let spans = highlights(&out);
    assert_eq!(spans[0].0, OutputStyle::CommitHash);
    assert_eq!(spans[1], (OutputStyle::CurrentRef, "HEAD ->"));
    assert_eq!(spans[2], (OutputStyle::BranchRef, "main"));
    assert!(out.text[out.highlights[2].range.end..].starts_with(") "));
}
