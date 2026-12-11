#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine<'a> {
    pub kind: LineKind,
    pub text: &'a str,
}

pub fn line_diff<'a>(old: &'a str, new: &'a str) -> Vec<DiffLine<'a>> {
    let a: Vec<_> = old.split_inclusive('\n').collect();
    let b: Vec<_> = new.split_inclusive('\n').collect();
    // The simulator accepts short files only. Use an LCS table to align unchanged lines.
    let mut lcs = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                1 + lcs[i + 1][j + 1]
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut diff = Vec::new();
    while i < a.len() || j < b.len() {
        let (kind, text) = if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
            (LineKind::Context, a[i - 1])
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            i += 1;
            (LineKind::Removed, a[i - 1])
        } else {
            j += 1;
            (LineKind::Added, b[j - 1])
        };
        diff.push(DiffLine { kind, text });
    }
    diff
}

#[derive(Debug, PartialEq, Eq)]
struct Edit<'a> {
    start: usize,
    end: usize,
    replacement: Vec<&'a str>,
}

fn edits<'a>(base: &'a str, version: &'a str) -> Vec<Edit<'a>> {
    let mut result = Vec::new();
    let mut offset = 0;
    let mut edit = None;
    for line in line_diff(base, version) {
        match line.kind {
            LineKind::Context => {
                result.extend(edit.take());
                offset += 1;
            }
            kind => {
                let edit = edit.get_or_insert_with(|| Edit {
                    start: offset,
                    end: offset,
                    replacement: vec![],
                });
                if kind == LineKind::Added {
                    edit.replacement.push(line.text);
                } else {
                    offset += 1;
                    edit.end = offset;
                }
            }
        }
    }
    result.extend(edit);
    result
}

pub(super) fn merge_lines(base: &str, ours: &str, theirs: &str) -> Option<String> {
    let a = edits(base, ours);
    let b = edits(base, theirs);
    for x in &a {
        for y in &b {
            let overlap = x.start < y.end && y.start < x.end || x.start == y.start;
            if overlap && x != y {
                return None;
            }
        }
    }
    let mut combined: Vec<_> = a.iter().chain(&b).collect();
    combined.sort_by_key(|edit| (edit.start, edit.end));
    combined.dedup();
    let mut lines: Vec<_> = base.split_inclusive('\n').collect();
    for edit in combined.into_iter().rev() {
        lines.splice(edit.start..edit.end, edit.replacement.iter().copied());
    }
    Some(lines.concat())
}
