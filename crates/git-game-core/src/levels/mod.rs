use crate::engine::{CommitId, RepoState, ResetMode, Tree, changes, has_markers};

pub const TRACKS: [&str; 4] = [
    "Basics & Staging",
    "Branching & Merging",
    "Rewriting & Recovery",
    "Diagnostics & Remotes",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mission {
    Secrets,
    WrongBranch,
    MergeConflict,
    Reflog,
}
pub const MISSIONS: [Mission; 4] = [
    Mission::Secrets,
    Mission::WrongBranch,
    Mission::MergeConflict,
    Mission::Reflog,
];

pub struct Brief {
    pub title: &'static str,
    pub slug: &'static str,
    pub track: usize,
    pub severity: &'static str,
    pub dispatch: &'static str,
    pub objectives: [&'static str; 3],
    pub starter: &'static str,
    pub par: u32,
}

pub(crate) const AUTH_RESOLVED: &str = "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    // Reject inactive and locked accounts.\n    active && !locked\n}\n\n// Called by the login route.\n";
const AUTH_OURS: &str = "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    // Main: reject locked accounts.\n    !locked\n}\n\n// Called by the login route.\n";
pub const AUTH_THEIRS: &str = "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    // Hotfix: reject inactive accounts.\n    active\n}\n\n// Called by the login route.\n";
const AUTH_BASE: &str = "pub fn can_sign_in(active: bool, locked: bool) -> bool {\n    // Temporary rule from the prototype.\n    true\n}\n\n// Called by the login route.\n";
const APP: &str = "fn main() {\n    let port = 8080;\n    let name = \"Relay\";\n    println!(\"Starting {name} on {port}\");\n}\n";
const APP_FIXED: &str = "fn main() {\n    let port = 8080;\n    let name = \"Relay\";\n    println!(\"Starting {name} on {port}\");\n    println!(\"Ready to receive requests\");\n}\n";
const SECRET: &str = "# Local simulator only\nAPP_ENV=development\nAPI_KEY=demo_not_a_real_key\nLOG_LEVEL=debug\nPORT=8080\n";
const NOTES: &str =
    "# Relay notes\n\n- Run the local demo.\n- Check the response.\n- Record the result.\n";
const NOTES_LOCAL: &str = "# Relay notes\n\n- Run the local demo.\n- Check the response.\n- Record the result.\n- Preserve the login QA checklist.\n";

impl Mission {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn brief(self) -> Brief {
        match self {
            Self::Secrets => Brief {
                title: "Secrets in Staging",
                slug: "relay-service",
                track: 0,
                severity: "P1 / CONTAINMENT",
                dispatch: "An API key was staged alongside a valid change to app.rs. Keep the key local and ship only the code change.",
                objectives: [
                    "Keep .env local and out of staging",
                    "Commit only the intended app.rs change",
                    "Keep the secret out of branch history",
                ],
                starter: "git status",
                par: 2,
            },
            Self::WrongBranch => Brief {
                title: "Wrong Branch Commit",
                slug: "login-service",
                track: 1,
                severity: "P2 / MISROUTED",
                dispatch: "A login commit landed on main. Move it to feat/login, restore main to its previous commit, and keep the unstaged QA notes.",
                objectives: [
                    "Keep the login commit on feat/login",
                    "Return main and its index to the base commit",
                    "Preserve the unstaged QA notes",
                ],
                starter: "git status",
                par: 4,
            },
            Self::MergeConflict => Brief {
                title: "Merge Conflict Triage",
                slug: "auth-gateway",
                track: 1,
                severity: "P1 / COLLISION",
                dispatch: "Integrate hotfix/auth into main. The merged rule must reject both locked and inactive accounts. Run test before committing.",
                objectives: [
                    "Resolve auth.rs and stage a valid rule",
                    "Test the exact staged merge result",
                    "Finish a tested merge into main",
                ],
                starter: "git status",
                par: 5,
            },
            Self::Reflog => Brief {
                title: "Lost in the Reflog",
                slug: "audit-stream",
                track: 2,
                severity: "P1 / RECOVERY",
                dispatch: "A hard reset dropped two commits from feat/audit. Find the lost tip in the reflog and restore both changes to the feature branch.",
                objectives: [
                    "Recover both audit changes on feat/audit",
                    "Keep main at its original commit",
                    "Leave the recovered branch clean",
                ],
                starter: "git reflog",
                par: 2,
            },
        }
    }
    pub(crate) fn seed(self) -> RepoState {
        fn put(tree: &mut Tree, name: &str, value: &str) {
            tree.insert(name.into(), value.into());
        }
        let mut tree = Tree::new();
        put(
            &mut tree,
            "README.md",
            "# Relay services\n\nLocal development\nRun the smoke checks.\nKeep secrets out of Git.\n",
        );
        match self {
            Self::Secrets => {
                put(&mut tree, "app.rs", APP);
                let mut repo = RepoState::new(tree, "Initialize relay service");
                put(&mut repo.working, ".env", SECRET);
                put(&mut repo.working, "app.rs", APP_FIXED);
                repo.add(".env").unwrap();
                repo.add("app.rs").unwrap();
                repo
            }
            Self::WrongBranch => {
                put(&mut tree, "notes.md", NOTES);
                let mut repo = RepoState::new(tree, "Ship stable login baseline");
                put(
                    &mut repo.working,
                    "login.rs",
                    "pub fn login_path() -> &'static str {\n    // Route used by the app.\n    \"/login\"\n}\n// Ready for QA.\n",
                );
                repo.add("login.rs").unwrap();
                repo.commit("Add login flow").unwrap();
                put(&mut repo.working, "notes.md", NOTES_LOCAL);
                repo
            }
            Self::MergeConflict => {
                put(&mut tree, "auth.rs", AUTH_BASE);
                let mut repo = RepoState::new(tree, "Add prototype auth gate");
                repo.branch("hotfix/auth", repo.tip()).unwrap();
                put(&mut repo.working, "auth.rs", AUTH_OURS);
                repo.add("auth.rs").unwrap();
                repo.commit("Reject locked accounts").unwrap();
                repo.switch("hotfix/auth").unwrap();
                put(&mut repo.working, "auth.rs", AUTH_THEIRS);
                repo.add("auth.rs").unwrap();
                put(
                    &mut repo.working,
                    "hotfix.md",
                    "# Auth hotfix\n\nReject inactive accounts.\nKeep the lock rule.\nRun the auth tests.\n",
                );
                repo.add("hotfix.md").unwrap();
                repo.commit("Ship auth hotfix").unwrap();
                repo.switch("main").unwrap();
                repo
            }
            Self::Reflog => {
                let mut repo = RepoState::new(tree, "Launch audit stream");
                let base = repo.tip();
                repo.branch("feat/audit", base).unwrap();
                repo.switch("feat/audit").unwrap();
                put(
                    &mut repo.working,
                    "audit.rs",
                    "pub fn audit_event() -> &'static str {\n    // A stable event name.\n    \"login.accepted\"\n}\n// Read by the audit sink.\n",
                );
                repo.add("audit.rs").unwrap();
                repo.commit("Add audit event").unwrap();
                put(
                    &mut repo.working,
                    "audit.md",
                    "# Audit events\n\nRecord successful logins.\nShip events to the audit sink.\nKeep the event name stable.\n",
                );
                repo.add("audit.md").unwrap();
                repo.commit("Document the audit event").unwrap();
                repo.reset(base, ResetMode::Hard, "HEAD~2").unwrap();
                repo
            }
        }
    }
    pub(crate) fn checks(self, r: &RepoState, baseline: &RepoState) -> [bool; 3] {
        let main = r.branches["main"];
        let tree = &r.commits[&main].tree;
        let original = baseline.head_tree();
        match self {
            Self::Secrets => [
                !r.index.contains_key(".env") && r.working.get(".env").is_some_and(|t| t == SECRET),
                tree.get("app.rs").is_some_and(|s| s == APP_FIXED)
                    && changes(original, tree) == ["app.rs"],
                r.reachable(r.branches.values().copied()).iter().all(|id| {
                    !r.commits[id]
                        .tree
                        .values()
                        .any(|text| text.contains("demo_not_a_real_key"))
                }),
            ],
            Self::WrongBranch => {
                let base = baseline.commits[&baseline.tip()].parents[0];
                let feature = r
                    .branches
                    .get("feat/login")
                    .is_some_and(|&id| r.reachable([id]).contains(&baseline.tip()));
                [
                    feature,
                    main == base
                        && (r.head != "main"
                            || r.index == r.commits[&base].tree
                                && !r.working.contains_key("login.rs")),
                    r.working.get("notes.md").is_some_and(|s| s == NOTES_LOCAL)
                        && r.index.get("notes.md").is_some_and(|s| s == NOTES),
                ]
            }
            Self::MergeConflict => {
                let parents = &r.commits[&main].parents;
                let original_hotfix = baseline.branches["hotfix/auth"];
                let staged = r.conflicts().next().is_none()
                    && auth_passes(&r.index)
                    && r.index.contains_key("hotfix.md");
                let tested = r.tested_tree.as_ref().is_some_and(|t| t == &r.index);
                let merged = r.merge.is_none()
                    && parents == &[baseline.tip(), original_hotfix]
                    && r.tested_tree.as_ref() == Some(tree);
                [staged, tested, merged]
            }
            Self::Reflog => {
                let lost: CommitId = baseline.reflog.last().unwrap().from;
                let restored = r
                    .branches
                    .get("feat/audit")
                    .is_some_and(|id| r.commits[id].tree == baseline.commits[&lost].tree);
                [
                    restored,
                    main == baseline.branches["main"],
                    r.head == "feat/audit" && r.working == r.index && &r.index == r.head_tree(),
                ]
            }
        }
    }
    pub(crate) fn validate_tests(self, tree: &Tree) -> Result<(), String> {
        if tree.values().any(|s| has_markers(s)) {
            return Err("FAIL · conflict markers remain".into());
        }
        if self == Self::MergeConflict && !auth_passes(tree) {
            return Err("FAIL · use one can_sign_in function with the rule `active && !locked` (or `!locked && active`).".into());
        }
        Ok(())
    }
}

pub(crate) fn auth_passes(tree: &Tree) -> bool {
    let Some(text) = tree.get("auth.rs") else {
        return false;
    };
    // This is a fixture check, not a Rust compiler. Ignore line comments and whitespace.
    let code: String = text
        .lines()
        .flat_map(|line| line.split("//").next().unwrap_or("").chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    matches!(
        code.as_str(),
        "pubfncan_sign_in(active:bool,locked:bool)->bool{active&&!locked}"
            | "pubfncan_sign_in(active:bool,locked:bool)->bool{!locked&&active}"
    )
}
