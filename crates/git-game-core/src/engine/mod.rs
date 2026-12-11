mod diff;
pub use diff::{DiffLine, LineKind, line_diff};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type Tree = BTreeMap<String, String>;
pub type CommitId = u32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub message: String,
    pub tree: Tree,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflogEntry {
    pub from: CommitId,
    pub to: CommitId,
    pub action: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub ours: Option<String>,
    pub theirs: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merge {
    pub incoming: CommitId,
    pub branch: String,
    pub conflicts: BTreeMap<String, Conflict>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Ours,
    Theirs,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    FileStaged(String),
    FileRestored(String),
    FileEdited(String),
    ConflictDetected(String),
    CommitCreated(CommitId),
    HeadMoved(CommitId),
    BranchCreated(String),
    TestsPassed,
    LevelSolved(u8),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoState {
    pub commits: BTreeMap<CommitId, Commit>,
    pub branches: BTreeMap<String, CommitId>,
    pub head: String,
    pub working: Tree,
    pub index: Tree,
    pub reflog: Vec<ReflogEntry>,
    pub merge: Option<Merge>,
    pub(crate) tested_tree: Option<Tree>,
    next_id: CommitId,
}

pub fn hash(id: CommitId) -> String {
    format!("{:07x}", id.wrapping_mul(0x4b719d) & 0x0fffffff)
}
pub fn paths(a: &Tree, b: &Tree) -> Vec<String> {
    a.keys()
        .chain(b.keys())
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub fn changes(a: &Tree, b: &Tree) -> Vec<String> {
    paths(a, b)
        .into_iter()
        .filter(|p| a.get(p) != b.get(p))
        .collect()
}
pub fn has_markers(text: &str) -> bool {
    text.lines().any(|line| {
        ["<<<<<<<", "=======", ">>>>>>>"]
            .iter()
            .any(|marker| line.starts_with(marker))
    })
}
fn assign(tree: &mut Tree, path: &str, value: Option<String>) {
    if let Some(value) = value {
        tree.insert(path.to_string(), value);
    } else {
        tree.remove(path);
    }
}
fn overlay_untracked(tree: &mut Tree, working: &Tree, old: &Tree, index: &Tree) {
    for (path, content) in working {
        if !old.contains_key(path) && !index.contains_key(path) {
            tree.entry(path.clone()).or_insert_with(|| content.clone());
        }
    }
}

impl RepoState {
    pub(crate) fn new(tree: Tree, message: &str) -> Self {
        let mut state = Self {
            commits: BTreeMap::new(),
            branches: BTreeMap::new(),
            head: "main".into(),
            working: tree.clone(),
            index: tree.clone(),
            reflog: vec![],
            merge: None,
            tested_tree: None,
            next_id: 1,
        };
        let id = state.insert(tree, vec![], message);
        state.record_head(id, format!("commit (initial): {message}"));
        state
    }
    pub fn tip(&self) -> CommitId {
        self.branches[&self.head]
    }
    pub fn head_tree(&self) -> &Tree {
        &self.commits[&self.tip()].tree
    }
    pub fn conflicts(&self) -> impl Iterator<Item = &str> {
        self.merge
            .iter()
            .flat_map(|merge| merge.conflicts.keys().map(String::as_str))
    }
    pub fn resolve_ref(&self, name: &str) -> Result<CommitId, String> {
        let split = name.find(['^', '~']).unwrap_or(name.len());
        let (root, mut suffix) = name.split_at(split);
        let mut id = if root == "HEAD" {
            self.tip()
        } else if let Some(s) = root
            .strip_prefix("HEAD@{")
            .and_then(|s| s.strip_suffix('}'))
        {
            s.parse::<usize>()
                .ok()
                .and_then(|n| self.reflog.iter().rev().nth(n))
                .map(|e| e.to)
                .ok_or_else(|| format!("Unknown reflog entry: {root}"))?
        } else if let Some(id) = self.branches.get(root) {
            *id
        } else {
            let mut matches = self
                .commits
                .keys()
                .filter(|&&id| !root.is_empty() && hash(id).starts_with(root));
            let id = matches
                .next()
                .ok_or_else(|| format!("Unknown revision: {root}"))?;
            if matches.next().is_some() {
                return Err(format!("Ambiguous revision: {root}"));
            }
            *id
        };
        while !suffix.is_empty() {
            let (op, rest) = suffix.split_at(1);
            let end = rest.find(['^', '~']).unwrap_or(rest.len());
            let n = if end == 0 {
                1
            } else {
                rest[..end]
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid revision: {name}"))?
            };
            if op == "^" && n > 0 {
                id = *self.commits[&id]
                    .parents
                    .get(n - 1)
                    .ok_or_else(|| format!("No such parent: {name}"))?;
            } else if op == "~" {
                for _ in 0..n {
                    id = *self.commits[&id]
                        .parents
                        .first()
                        .ok_or_else(|| format!("No such ancestor: {name}"))?;
                }
            }
            suffix = &rest[end..];
        }
        Ok(id)
    }
    pub fn reachable(&self, starts: impl IntoIterator<Item = CommitId>) -> BTreeSet<CommitId> {
        let mut queue: Vec<_> = starts.into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = queue.pop() {
            if seen.insert(id) {
                queue.extend(&self.commits[&id].parents);
            }
        }
        seen
    }
    fn merge_base(&self, ours: CommitId, theirs: CommitId) -> Option<CommitId> {
        let ancestors = self.reachable([theirs]);
        let mut queue = VecDeque::from([ours]);
        let mut seen = BTreeSet::new();
        while let Some(id) = queue.pop_front() {
            if ancestors.contains(&id) {
                return Some(id);
            }
            if seen.insert(id) {
                queue.extend(&self.commits[&id].parents);
            }
        }
        None
    }
    fn insert(&mut self, tree: Tree, parents: Vec<CommitId>, message: &str) -> CommitId {
        let id = self.next_id;
        self.next_id += 1;
        self.commits.insert(
            id,
            Commit {
                id,
                parents,
                tree,
                message: message.into(),
            },
        );
        id
    }
    fn record_head(&mut self, to: CommitId, action: String) {
        let from = self.branches.insert(self.head.clone(), to).unwrap_or(to);
        self.reflog.push(ReflogEntry { from, to, action });
    }
    pub(crate) fn branch(&mut self, name: &str, at: CommitId) -> Result<(), String> {
        if name.is_empty()
            || name.starts_with(['-', '/', '.'])
            || name.ends_with(['/', '.'])
            || name.contains("..")
            || name.contains("//")
            || name == "HEAD"
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_/ .".replace(' ', "").contains(c))
        {
            return Err(format!("Invalid branch name: {name}"));
        }
        if self.branches.contains_key(name) {
            return Err(format!("Branch already exists: {name}"));
        }
        self.branches.insert(name.into(), at);
        Ok(())
    }
    pub(crate) fn switch(&mut self, name: &str) -> Result<(), String> {
        let to = *self
            .branches
            .get(name)
            .ok_or_else(|| format!("Unknown branch: {name}"))?;
        if name == self.head {
            return Ok(());
        }
        if self.merge.is_some() {
            return Err("Finish or abort the merge first.".into());
        }
        let from = self.tip();
        let old = self.head_tree().clone();
        let new = &self.commits[&to].tree;
        for path in changes(&old, new) {
            if self.working.get(&path) != old.get(&path) || self.index.get(&path) != old.get(&path)
            {
                return Err(format!("Switch would overwrite local work in {path}."));
            }
            assign(&mut self.working, &path, new.get(&path).cloned());
            assign(&mut self.index, &path, new.get(&path).cloned());
        }
        self.reflog.push(ReflogEntry {
            from,
            to,
            action: format!("checkout: moving from {} to {name}", self.head),
        });
        self.head = name.into();
        Ok(())
    }
    pub(crate) fn add(&mut self, path: &str) -> Result<(), String> {
        self.check_path(path)?;
        if self.working.get(path).is_some_and(|s| has_markers(s)) {
            return Err(format!("Remove conflict markers in {path} before staging."));
        }
        assign(&mut self.index, path, self.working.get(path).cloned());
        if let Some(merge) = &mut self.merge {
            merge.conflicts.remove(path);
        }
        Ok(())
    }
    fn check_path(&self, path: &str) -> Result<(), String> {
        if self.working.contains_key(path)
            || self.index.contains_key(path)
            || self.head_tree().contains_key(path)
            || self.conflicts().any(|p| p == path)
        {
            Ok(())
        } else {
            Err(format!("Unknown file: {path}"))
        }
    }
    pub(crate) fn restore(&mut self, path: &str, staged: bool) -> Result<bool, String> {
        self.check_path(path)?;
        if self.conflicts().any(|p| p == path) {
            return Err("Resolve the conflict instead of restoring this file.".into());
        }
        let (src, dst) = if staged {
            (self.head_tree().get(path).cloned(), &mut self.index)
        } else {
            (self.index.get(path).cloned(), &mut self.working)
        };
        if !staged && src.is_none() {
            return Err(format!("{path} is not in the staging index."));
        }
        let discarded = !staged && dst.get(path) != src.as_ref();
        assign(dst, path, src);
        Ok(discarded)
    }
    pub(crate) fn edit(&mut self, path: &str, text: &str) -> Result<(), String> {
        self.check_path(path)?;
        if text.len() > 8192 || text.lines().count() > 100 {
            return Err("Use at most 100 lines and 8 KB per file.".into());
        }
        self.working.insert(path.into(), text.into());
        Ok(())
    }
    pub(crate) fn commit(&mut self, message: &str) -> Result<CommitId, String> {
        if message.trim().is_empty() || message.len() > 240 {
            return Err("Use a nonempty commit message of at most 240 bytes.".into());
        }
        let mut parents = vec![self.tip()];
        if let Some(merge) = &self.merge {
            if !merge.conflicts.is_empty() {
                return Err("Resolve and stage all conflicts first.".into());
            }
            parents.push(merge.incoming);
        } else if self.head_tree() == &self.index {
            return Err("Nothing staged to commit.".into());
        }
        let id = self.insert(self.index.clone(), parents, message);
        self.record_head(id, format!("commit: {message}"));
        self.merge = None;
        Ok(id)
    }
    pub(crate) fn reset(
        &mut self,
        to: CommitId,
        mode: ResetMode,
        reference: &str,
    ) -> Result<bool, String> {
        if self.merge.is_some() && mode == ResetMode::Soft {
            return Err("Cannot use a soft reset during a merge.".into());
        }
        if to == self.tip()
            && self.merge.is_none()
            && (mode == ResetMode::Soft
                || self.index == *self.head_tree()
                    && (mode == ResetMode::Mixed || self.working == self.index))
        {
            return Ok(false);
        }
        let mut discarded = false;
        if mode == ResetMode::Hard {
            let mut working = self.commits[&to].tree.clone();
            overlay_untracked(&mut working, &self.working, self.head_tree(), &self.index);
            let dirty = changes(self.head_tree(), &self.index)
                .into_iter()
                .chain(changes(&self.index, &self.working));
            discarded = dirty.into_iter().any(|p| {
                working.get(&p) != self.working.get(&p)
                    || self.index.get(&p) != self.head_tree().get(&p)
            });
            self.working = working;
        }
        if mode != ResetMode::Soft {
            self.index = self.commits[&to].tree.clone();
        }
        self.merge = None;
        self.record_head(to, format!("reset: moving to {reference}"));
        Ok(discarded)
    }
    pub(crate) fn is_clean(&self) -> bool {
        self.head_tree() == &self.index
            && self
                .index
                .iter()
                .all(|(path, text)| self.working.get(path) == Some(text))
    }
    fn apply_tree(
        &mut self,
        base: &Tree,
        theirs: &Tree,
        label: &str,
    ) -> (Tree, BTreeMap<String, Conflict>) {
        let mut index = self.index.clone();
        let mut conflicts = BTreeMap::new();
        for path in changes(base, theirs) {
            let (base, ours, theirs) = (base.get(&path), self.index.get(&path), theirs.get(&path));
            if ours == theirs {
                continue;
            }
            let is_untracked = ours.is_none() && self.working.contains_key(&path);
            let merged = if is_untracked {
                None
            } else if ours == base {
                Some(theirs.cloned())
            } else if let (Some(base), Some(ours), Some(theirs)) = (base, ours, theirs) {
                diff::merge_lines(base, ours, theirs).map(Some)
            } else {
                None
            };
            if let Some(value) = merged {
                assign(&mut index, &path, value.clone());
                assign(&mut self.working, &path, value);
            } else {
                let ours = if is_untracked {
                    self.working.get(&path).cloned()
                } else {
                    ours.cloned()
                };
                let block = |side: Option<&String>| {
                    side.map_or(String::new(), |s| {
                        if s.ends_with('\n') {
                            s.clone()
                        } else {
                            format!("{s}\n")
                        }
                    })
                };
                self.working.insert(
                    path.clone(),
                    format!(
                        "<<<<<<< HEAD\n{}=======\n{}>>>>>>> {label}\n",
                        block(ours.as_ref()),
                        block(theirs)
                    ),
                );
                conflicts.insert(
                    path,
                    Conflict {
                        ours,
                        theirs: theirs.cloned(),
                    },
                );
            }
        }
        (index, conflicts)
    }
    pub(crate) fn merge(&mut self, name: &str) -> Result<(String, Vec<DomainEvent>), String> {
        if self.merge.is_some() {
            return Err("Finish or abort the current merge first.".into());
        }
        if !self.is_clean() {
            return Err("Commit or restore local changes before merging.".into());
        }
        let theirs = self.resolve_ref(name)?;
        let ours = self.tip();
        let base = self.merge_base(ours, theirs).ok_or("No common ancestor.")?;
        if base == theirs {
            return Ok(("Already up to date.".into(), vec![]));
        }
        let base_tree = self.commits[&base].tree.clone();
        let their_tree = self.commits[&theirs].tree.clone();
        if changes(&base_tree, &their_tree)
            .iter()
            .any(|p| !self.index.contains_key(p) && self.working.contains_key(p))
        {
            return Err("Merge would overwrite an untracked file.".into());
        }
        let (index, conflicts) = self.apply_tree(&base_tree, &their_tree, name);
        self.index = index;
        if ours == base {
            self.record_head(theirs, format!("merge {name}: fast-forward"));
            return Ok((
                format!("Fast-forward to {}.", hash(theirs)),
                vec![DomainEvent::HeadMoved(theirs)],
            ));
        }
        let events: Vec<_> = conflicts
            .keys()
            .cloned()
            .map(DomainEvent::ConflictDetected)
            .collect();
        self.merge = Some(Merge {
            incoming: theirs,
            branch: name.into(),
            conflicts,
        });
        if events.is_empty() {
            let id = self.commit(&format!("Merge {name}"))?;
            Ok((
                format!("Merged {name} as {}.", hash(id)),
                vec![DomainEvent::CommitCreated(id), DomainEvent::HeadMoved(id)],
            ))
        } else {
            Ok((
                "Merge conflict. Resolve the marked files, stage them, and commit.".into(),
                events,
            ))
        }
    }
    pub(crate) fn abort_merge(&mut self) -> Result<(), String> {
        if self.merge.is_none() {
            return Err("No merge is in progress.".into());
        }
        self.reset(self.tip(), ResetMode::Hard, "HEAD")?;
        Ok(())
    }
    pub(crate) fn resolve_conflict(
        &mut self,
        path: &str,
        resolution: Resolution,
    ) -> Result<(), String> {
        let conflict = self
            .merge
            .as_ref()
            .and_then(|m| m.conflicts.get(path))
            .ok_or_else(|| format!("No conflict in {path}."))?;
        let value = match resolution {
            Resolution::Ours => conflict.ours.clone(),
            Resolution::Theirs => conflict.theirs.clone(),
            Resolution::Both => match (&conflict.ours, &conflict.theirs) {
                (Some(a), Some(b)) => Some(format!("{}\n{}", a.trim_end_matches('\n'), b)),
                (a, b) => a.clone().or_else(|| b.clone()),
            },
        };
        assign(&mut self.working, path, value);
        Ok(())
    }
    pub(crate) fn replay(&mut self, id: CommitId, revert: bool) -> Result<CommitId, String> {
        if !self.is_clean() || self.merge.is_some() {
            return Err("Start with a clean working tree.".into());
        }
        let commit = &self.commits[&id];
        if commit.parents.len() != 1 {
            return Err("This simulator only replays single-parent commits.".into());
        }
        let parent = self.commits[&commit.parents[0]].tree.clone();
        let tree = commit.tree.clone();
        let message = if revert {
            format!("Revert \"{}\"", commit.message)
        } else {
            commit.message.clone()
        };
        let (base, target) = if revert {
            (&tree, &parent)
        } else {
            (&parent, &tree)
        };
        let (index, conflicts) = self.apply_tree(base, target, &hash(id));
        if !conflicts.is_empty() {
            return Err("Replay conflicts with the current tree. No changes applied.".into());
        }
        self.index = index;
        self.commit(&message)
    }
}
