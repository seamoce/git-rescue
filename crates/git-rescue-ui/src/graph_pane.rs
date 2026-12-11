use crate::{app::Game, guide::Step, text_input::TextInput, theme::*};
use git_game_core::engine::{
    CommitId, LineKind, RepoState, Resolution, Tree, changes, has_markers, hash, line_diff, paths,
};
use gpui::{prelude::*, *};
use std::collections::BTreeMap;

pub struct Editor {
    path: String,
    lines: Vec<(usize, Entity<TextInput>)>,
    next: usize,
}
impl Editor {
    fn new(path: String, source: &str, cx: &mut Context<Game>) -> Self {
        let lines = source
            .split('\n')
            .enumerate()
            .map(|(i, line)| (i, cx.new(|cx| TextInput::new(line, "", cx))))
            .collect::<Vec<_>>();
        let next = lines.len();
        Self { path, lines, next }
    }
    pub(crate) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.lines
            .iter()
            .any(|(_, input)| input.focus_handle(cx).is_focused(window))
    }

    fn render(&self, cx: &mut Context<Game>) -> Div {
        col()
            .gap_1()
            .p_2()
            .bg(rgb(SUNK))
            .rounded(px(6.))
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .pb_1()
                    .child(
                        row()
                            .gap_2()
                            .child(code(self.path.clone(), TEXT))
                            .child(caption("Editing working copy")),
                    )
                    .child(
                        row()
                            .gap_1()
                            .child(button("cancel-edit", "Cancel").on_click(cx.listener(
                                |g, _, _, cx| {
                                    g.editor = None;
                                    cx.notify();
                                },
                            )))
                            .child(primary("save-edit", "Save file").on_click(cx.listener(
                                |g, _, _, cx| {
                                    let Some(edit) = &g.editor else {
                                        return;
                                    };
                                    let content = edit
                                        .lines
                                        .iter()
                                        .map(|(_, l)| l.read(cx).value())
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    let path = edit.path.clone();
                                    if g.session.edit(&path, &content).is_ok() {
                                        g.editor = None;
                                    }
                                    g.refresh(cx);
                                },
                            ))),
                    ),
            )
            .children(self.lines.iter().enumerate().map(|(i, (id, input))| {
                let id = *id;
                row()
                    .id(("editor-line", id))
                    .gap_1()
                    .child(code(format!("{:>3}", i + 1), MUTED))
                    .child(div().flex_1().min_w_0().child(input.clone()))
                    .child(button(("insert-line", id), "+").on_click(cx.listener(
                        move |g, _, w, cx| {
                            let Some(edit) = &mut g.editor else {
                                return;
                            };
                            if edit.lines.len() >= 100 {
                                return;
                            }
                            let Some(i) = edit.lines.iter().position(|(item, _)| *item == id)
                            else {
                                return;
                            };
                            let input = cx.new(|cx| TextInput::new("", "", cx));
                            input.focus_handle(cx).focus(w, cx);
                            edit.lines.insert(i + 1, (edit.next, input));
                            edit.next += 1;
                            cx.notify();
                        },
                    )))
                    .child(button(("remove-line", id), "−").on_click(cx.listener(
                        move |g, _, _, cx| {
                            let Some(edit) = &mut g.editor else {
                                return;
                            };
                            if edit.lines.len() > 1 {
                                edit.lines.retain(|(item, _)| *item != id);
                                cx.notify();
                            } else {
                                edit.lines[0]
                                    .1
                                    .update(cx, |input, cx| input.set(String::new(), cx));
                            }
                        },
                    )))
            }))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Area {
    Working,
    Staged,
    Committed,
}

impl Area {
    /// Title, what the area means, its color, and the empty-state text.
    fn copy(self) -> (&'static str, &'static str, u32, &'static str) {
        match self {
            Self::Working => ("Working tree", "Edited, not staged", WORKING, "Clean"),
            Self::Staged => (
                "Staged",
                "Goes into the next commit",
                STAGED,
                "Nothing staged",
            ),
            Self::Committed => (
                "Committed",
                "Same as the last commit",
                COMMITTED,
                "No unchanged files",
            ),
        }
    }
}

struct Entry {
    path: String,
    note: Option<&'static str>,
    tone: u32,
}

fn file_column(
    game: &Game,
    area: Area,
    entries: Vec<Entry>,
    wide: bool,
    cx: &mut Context<Game>,
) -> Div {
    let (title, meaning, tone, empty) = area.copy();
    let count = entries.len();
    let detail_size = if wide { LABEL_SIZE } else { 13. };
    let path_size = if wide { CODE_SIZE } else { 14. };
    col()
        .flex_1()
        .min_w(px(0.))
        .gap_1()
        .child(
            row()
                .justify_between()
                .gap_1()
                .pb_1()
                .mb_1()
                .border_b_2()
                .border_color(rgb(tone))
                .child(display(title, if wide { 22. } else { 16. }, tone).min_w_0())
                .when(wide, |p| {
                    p.child(
                        code(count.to_string(), if count == 0 { MUTED } else { TEXT }).flex_none(),
                    )
                }),
        )
        .child(text(meaning, detail_size, MUTED).px_2().pb_1())
        .when(count == 0, |p| {
            p.child(text(empty, detail_size, MUTED).px_2().py_1())
        })
        .children(entries.into_iter().enumerate().map(|(i, e)| {
            let selected = game.selected_file.as_deref() == Some(e.path.as_str());
            let active = selected
                && match area {
                    Area::Working => !game.compare_staged,
                    Area::Staged => game.compare_staged,
                    Area::Committed => true,
                };
            let path = e.path.clone();
            row()
                .id((
                    match area {
                        Area::Working => "working-file",
                        Area::Staged => "staged-file",
                        Area::Committed => "committed-file",
                    },
                    i,
                ))
                .justify_between()
                .gap_2()
                .when(!wide && e.note.is_some(), |p| {
                    p.flex_col().items_start().gap_0()
                })
                .px_2()
                .py(px(3.))
                .rounded(px(5.))
                .cursor_pointer()
                .when(active, |p| p.bg(rgb(HOVER)))
                .hover(|p| p.bg(rgb(HOVER)))
                .child(
                    code(e.path, if area == Area::Committed { SOFT } else { TEXT })
                        .min_w_0()
                        .max_w_full()
                        .text_size(px(path_size))
                        .line_height(px((path_size * 1.5).round()))
                        .truncate(),
                )
                .when_some(e.note, |p, note| {
                    p.child(text(note, detail_size, e.tone).flex_none())
                })
                .on_click(cx.listener(move |g, _, _, cx| {
                    g.selected_file = Some(path.clone());
                    g.selected_commit = None;
                    g.compare_staged = area != Area::Working;
                    g.editor = None;
                    cx.notify();
                }))
        }))
}

pub fn pane(game: &Game, wide: bool, cx: &mut Context<Game>) -> Div {
    let r = game.session.repo();
    let staged = changes(r.head_tree(), &r.index);
    let working = changes(&r.index, &r.working);
    let conflicted: Vec<_> = r.conflicts().collect();
    let files = paths(&r.index, &r.working)
        .into_iter()
        .chain(r.head_tree().keys().cloned())
        .collect::<std::collections::BTreeSet<_>>();
    let selected = game.selected_file.as_ref().filter(|f| files.contains(*f));
    let is_conflict = |f: &str| conflicted.contains(&f);

    let working_entries = files
        .iter()
        .filter(|f| is_conflict(f) || working.contains(*f))
        .map(|f| {
            let (note, tone) = if is_conflict(f) {
                (Some("conflict"), CONFLICT)
            } else if !r.index.contains_key(f) && !r.head_tree().contains_key(f) {
                (Some("untracked"), WORKING)
            } else if !r.working.contains_key(f) {
                (Some("deleted"), WORKING)
            } else {
                (None, WORKING)
            };
            Entry {
                path: f.clone(),
                note,
                tone,
            }
        })
        .collect();
    let staged_entries = files
        .iter()
        .filter(|f| staged.contains(*f) && !is_conflict(f))
        .map(|f| Entry {
            path: f.clone(),
            note: if !r.head_tree().contains_key(f) {
                Some("new")
            } else if !r.index.contains_key(f) {
                Some("deleted")
            } else {
                None
            },
            tone: STAGED,
        })
        .collect();
    let committed_entries = r
        .head_tree()
        .keys()
        .filter(|f| !staged.contains(*f) && !working.contains(*f) && !is_conflict(f))
        .map(|f| Entry {
            path: f.clone(),
            note: None,
            tone: COMMITTED,
        })
        .collect();

    let history = col()
        .flex_none()
        .gap_2()
        .child(
            row()
                .gap_4()
                .child(
                    tab("show-graph", "Commit graph", !game.show_reflog).on_click(cx.listener(
                        |g, _, _, cx| {
                            g.show_reflog = false;
                            g.selected_commit = None;
                            cx.notify();
                        },
                    )),
                )
                .child(
                    tab("show-reflog", "Reflog", game.show_reflog).on_click(cx.listener(
                        |g, _, _, cx| {
                            g.show_reflog = true;
                            g.selected_commit = None;
                            cx.notify();
                        },
                    )),
                ),
        )
        .when(game.show_reflog, |p| p.child(reflog(game, cx)))
        .when(!game.show_reflog, |p| p.child(graph(game, wide, cx)))
        .when_some(
            game.selected_commit.and_then(|id| r.commits.get(&id)),
            |p, commit| {
                let empty = Tree::new();
                let base = commit
                    .parents
                    .first()
                    .map_or(&empty, |id| &r.commits[id].tree);
                let parents = commit
                    .parents
                    .iter()
                    .copied()
                    .map(hash)
                    .collect::<Vec<_>>()
                    .join(", ");
                p.child(
                    col()
                        .gap_2()
                        .p_3()
                        .rounded(px(6.))
                        .bg(rgb(SURFACE))
                        .child(
                            row()
                                .justify_between()
                                .gap_2()
                                .child(row().gap_2().child(code(hash(commit.id), TEXT)).child(
                                    caption(if parents.is_empty() {
                                        "First commit".to_string()
                                    } else {
                                        format!("Parent {parents}")
                                    }),
                                ))
                                .child(button("close-commit", "Close").on_click(cx.listener(
                                    |g, _, _, cx| {
                                        g.selected_commit = None;
                                        cx.notify();
                                    },
                                ))),
                        )
                        .child(text(commit.message.clone(), BODY_SIZE, TEXT))
                        .children(
                            changes(base, &commit.tree)
                                .into_iter()
                                .map(|f| diff(base, &commit.tree, &f)),
                        ),
                )
            },
        );

    let areas = div()
        .id("tour-workspace-anchor")
        .track_scroll(game.guide.anchor(Step::Workspace))
        .flex()
        .gap_4()
        .when(!wide, |p| p.flex_wrap())
        .child(file_column(game, Area::Working, working_entries, wide, cx))
        .child(file_column(game, Area::Staged, staged_entries, wide, cx))
        .child(file_column(
            game,
            Area::Committed,
            committed_entries,
            wide,
            cx,
        ));

    let detail = selected.map(|f| {
        if let Some(edit) = &game.editor {
            return edit.render(cx);
        }
        let conflict = is_conflict(f);
        let is_staged = staged.contains(f) && !conflict;
        let is_working = working.contains(f) || conflict;
        let showing_staged = game.compare_staged && is_staged;
        let showing_working = !game.compare_staged && is_working;
        let (old, new, what) = if conflict {
            (
                &r.index,
                &r.working,
                "Merge conflict. Edit the file or keep one side.",
            )
        } else if showing_staged {
            (
                r.head_tree(),
                &r.index,
                "Staged changes, compared with HEAD",
            )
        } else if showing_working {
            (
                &r.index,
                &r.working,
                "Unstaged changes, compared with the index",
            )
        } else {
            (&r.index, &r.index, "No changes")
        };
        let path = f.clone();
        col()
            .flex_none()
            .gap_2()
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        row()
                            .min_w_0()
                            .flex_wrap()
                            .gap_x_2()
                            .child(code(f.clone(), TEXT).min_w_0())
                            .child(caption(what).min_w_0()),
                    )
                    .child(
                        row()
                            .min_w_0()
                            .flex_wrap()
                            .gap_2()
                            .when(conflict, |p| {
                                p.children(
                                    [
                                        (Resolution::Ours, "Keep ours"),
                                        (Resolution::Theirs, "Keep theirs"),
                                        (Resolution::Both, "Keep both"),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(
                                        |(i, (side, label))| {
                                            let path = f.clone();
                                            button(("resolve", i), label).on_click(cx.listener(
                                                move |g, _, _, cx| {
                                                    let _ = g.session.resolve(&path, side);
                                                    g.compare_staged = false;
                                                    g.refresh(cx);
                                                },
                                            ))
                                        },
                                    ),
                                )
                            })
                            .when(r.working.contains_key(f), |p| {
                                p.child(button("edit-file", "Edit").on_click(cx.listener(
                                    move |g, _, _, cx| {
                                        let source = g
                                            .session
                                            .repo()
                                            .working
                                            .get(&path)
                                            .cloned()
                                            .unwrap_or_default();
                                        g.editor = Some(Editor::new(path.clone(), &source, cx));
                                        cx.notify();
                                    },
                                )))
                            })
                            .when(showing_staged, |p| {
                                p.child(command_button(
                                    "unstage",
                                    "Unstage",
                                    format!("git restore --staged {f}"),
                                    cx,
                                ))
                            })
                            .when(showing_working || conflict, |p| {
                                p.child(command_button(
                                    "stage",
                                    "Stage",
                                    format!("git add {f}"),
                                    cx,
                                ))
                            }),
                    ),
            )
            .child(diff(old, new, f))
    });

    col().size_full().min_h_0().child(
        col()
            .id("repo-scroll")
            .size_full()
            .min_h_0()
            .when(wide, |p| p.overflow_y_scroll())
            .gap_5()
            .px_4()
            .py_4()
            .child(history)
            .child(areas)
            .children(detail),
    )
}

fn command_button(
    id: &'static str,
    label: &'static str,
    command: String,
    cx: &mut Context<Game>,
) -> Stateful<Div> {
    button(id, label).on_click(cx.listener(move |g, _, _, cx| g.run(&command, cx)))
}

fn diff(old: &Tree, new: &Tree, path: &str) -> Div {
    let a = old.get(path).map_or("", String::as_str);
    let b = new.get(path).map_or("", String::as_str);
    col()
        .flex_none()
        .py_2()
        .rounded(px(6.))
        .overflow_hidden()
        .bg(rgb(SUNK))
        .children(line_diff(a, b).into_iter().map(|line| {
            let text = line.text.trim_end_matches('\n');
            let (prefix, tone, background) = match line.kind {
                LineKind::Added => ("+", ADDED, Some(ADDED_BG)),
                LineKind::Removed => ("-", REMOVED, Some(REMOVED_BG)),
                LineKind::Context => (" ", SOFT, None),
            };
            let tone = if has_markers(text) { CONFLICT } else { tone };
            code(format!("{prefix} {text}"), tone)
                .px_3()
                .when_some(background, |p, bg| p.bg(rgb(bg)))
        }))
}

fn reflog(game: &Game, cx: &mut Context<Game>) -> Div {
    let selected = game.selected_commit;
    col().flex_none().children(
        game.session
            .repo()
            .reflog
            .iter()
            .rev()
            .enumerate()
            .map(|(i, e)| {
                let id = e.to;
                row()
                    .id(("reflog-entry", i))
                    .gap_3()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(HOVER)))
                    .when(selected == Some(id), |p| p.bg(rgb(HOVER)))
                    .child(code(hash(id), SOFT).flex_none())
                    .child(code(format!("HEAD@{{{i}}}"), MUTED).flex_none())
                    .child(text(e.action.clone(), BODY_SIZE, TEXT).min_w_0().truncate())
                    .on_click(cx.listener(move |g, _, _, cx| {
                        g.selected_commit = Some(id);
                        cx.notify();
                    }))
            }),
    )
}

// Branch lanes avoid the four state colors so a lane never reads as a file state.
const LANE_TONES: [u32; 4] = [COMMITTED, 0xa592d8, 0x74b8a4, 0xd59cc0];

fn lanes(repo: &RepoState, ids: &[CommitId]) -> BTreeMap<CommitId, usize> {
    let mut active: Vec<Option<CommitId>> = vec![None];
    let mut positions = BTreeMap::new();
    for &id in ids {
        let lane = active
            .iter()
            .position(|p| *p == Some(id))
            .unwrap_or_else(|| {
                if let Some(i) = active.iter().position(Option::is_none) {
                    i
                } else {
                    active.push(None);
                    active.len() - 1
                }
            });
        positions.insert(id, lane);
        active[lane] = None;
        for &parent in &repo.commits[&id].parents {
            if active.contains(&Some(parent)) {
                continue;
            }
            if let Some(slot) = active.iter_mut().find(|p| p.is_none()) {
                *slot = Some(parent);
            } else {
                active.push(Some(parent));
            }
        }
    }
    positions
}

fn graph(game: &Game, wide: bool, cx: &mut Context<Game>) -> Div {
    let row_height = if wide { 36. } else { 54. };
    let r = game.session.repo();
    let ids: Vec<_> = r
        .reachable(r.branches.values().copied())
        .into_iter()
        .rev()
        .collect();
    let cols = lanes(r, &ids);
    let coords = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, (cols[id], i)))
        .collect::<BTreeMap<_, _>>();
    let edges = ids
        .iter()
        .flat_map(|id| {
            r.commits[id]
                .parents
                .iter()
                .map(|p| (coords[id], coords[p]))
        })
        .collect::<Vec<_>>();
    let lane_x = |lane: usize| 10. + lane as f32 * 16.;
    let graph_width = lane_x(cols.values().max().copied().unwrap_or(0)) + 18.;
    let wire = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for &((from_lane, from_row), (to_lane, to_row)) in &edges {
                let start = point(
                    bounds.left() + px(lane_x(from_lane)),
                    bounds.top() + px(row_height * (from_row as f32 + 0.5)),
                );
                let end = point(
                    bounds.left() + px(lane_x(to_lane)),
                    bounds.top() + px(row_height * (to_row as f32 + 0.5)),
                );
                let mut line = PathBuilder::stroke(px(2.));
                line.move_to(start);
                if from_lane != to_lane {
                    line.line_to(point(start.x, end.y - px(10.)));
                }
                line.line_to(end);
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(LANE_TONES[from_lane.max(to_lane) % 4]));
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .w(px(graph_width))
    .h_full();
    col()
        .flex_none()
        .relative()
        .child(wire)
        .children(ids.into_iter().map(|id| {
            let c = &r.commits[&id];
            let lane = cols[&id];
            let tone = LANE_TONES[lane % 4];
            let is_head = id == r.tip();
            let refs = r
                .branches
                .iter()
                .filter(|(_, tip)| **tip == id)
                .map(|(name, _)| {
                    if *name == r.head {
                        format!("HEAD -> {name}")
                    } else {
                        name.clone()
                    }
                })
                .collect::<Vec<_>>();
            row()
                .id(("commit", id as usize))
                .relative()
                .h(px(row_height))
                .pr_2()
                .pl(px(graph_width + 4.))
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(HOVER)))
                .when(game.selected_commit == Some(id), |p| p.bg(rgb(HOVER)))
                .child(
                    div()
                        .absolute()
                        .top(px((row_height - 12.) * 0.5))
                        .left(px(lane_x(lane) - 6.))
                        .size(px(12.))
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(tone))
                        .bg(rgb(if is_head { tone } else { BG })),
                )
                .child(
                    row()
                        .min_w_0()
                        .flex_1()
                        .gap_2()
                        .when(!wide, |p| p.flex_col().items_start().gap_0())
                        .child(
                            row()
                                .min_w_0()
                                .max_w_full()
                                .gap_2()
                                .child(code(hash(id), MUTED).flex_none())
                                .children(refs.into_iter().map(move |name| {
                                    code(name, tone)
                                        .text_size(px(if wide { CODE_SIZE } else { LABEL_SIZE }))
                                        .min_w_0()
                                        .truncate()
                                        .px_1()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(tone))
                                })),
                        )
                        .child(
                            text(c.message.clone(), BODY_SIZE, TEXT)
                                .max_w_full()
                                .min_w_0()
                                .truncate(),
                        ),
                )
                .on_click(cx.listener(move |g, _, _, cx| {
                    g.selected_commit = if g.selected_commit == Some(id) {
                        None
                    } else {
                        Some(id)
                    };
                    cx.notify();
                }))
        }))
}
