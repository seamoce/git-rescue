use crate::{
    cli_pane,
    controls::{self, Controls, HINTS_KEY, MISSIONS_KEY, RESET_KEY},
    copilot_pane, goals, graph_pane,
    guide::{self, Guide, Step},
    panels::{self, Panels, Split, TERMINAL_MAX_FRACTION},
    text_input::TextInput,
    theme::*,
};
use git_game_core::{
    agent::Hint,
    engine::{CommitId, changes},
    levels::{MISSIONS, Mission, TRACKS},
    session::{Campaign, Session},
};
use gpui::{prelude::*, *};

pub(crate) struct Game {
    pub session: Session,
    pub(crate) campaign: Campaign,
    pub(crate) panels: Panels,
    pub(crate) guide: Guide,
    pub(crate) controls: Controls,
    pub input: Entity<TextInput>,
    pub(crate) mobile_scroll: ScrollHandle,
    pub terminal_scroll: ScrollHandle,
    pub hint_scroll: ScrollHandle,
    pub cheatsheet: bool,
    pub goals_expanded: bool,
    pub mission_menu: bool,
    pub confirm_reset: bool,
    pub selected_file: Option<String>,
    pub selected_commit: Option<CommitId>,
    pub compare_staged: bool,
    pub show_reflog: bool,
    pub editor: Option<graph_pane::Editor>,
    pub hints: Vec<Hint>,
    pub history: Vec<String>,
    pub history_index: Option<usize>,
    pub draft: String,
    pub completion_cycle: Option<(Vec<String>, usize)>,
}
impl Game {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("", "Type a Git command…", cx));
        let session = Session::new(Mission::Secrets);
        Self {
            session,
            campaign: Campaign::default(),
            panels: Panels::default(),
            guide: Guide::new(cx),
            controls: Controls::new(cx),
            input,
            mobile_scroll: ScrollHandle::new(),
            terminal_scroll: ScrollHandle::new(),
            hint_scroll: ScrollHandle::new(),
            cheatsheet: false,
            goals_expanded: false,
            mission_menu: false,
            confirm_reset: false,
            selected_file: Some(".env".into()),
            selected_commit: None,
            compare_staged: true,
            show_reflog: false,
            editor: None,
            hints: vec![],
            history: vec![],
            history_index: None,
            draft: String::new(),
            completion_cycle: None,
        }
    }
    pub fn select(&mut self, mission: Mission, window: &mut Window, cx: &mut Context<Self>) {
        self.session = Session::new(mission);
        self.mission_menu = false;
        self.confirm_reset = false;
        self.cheatsheet = false;
        self.goals_expanded = false;
        self.selected_commit = None;
        self.show_reflog = false;
        self.editor = None;
        self.hints.clear();
        self.history.clear();
        self.history_index = None;
        self.draft.clear();
        self.mobile_scroll.set_offset(Point::default());
        self.terminal_scroll = ScrollHandle::new();
        self.hint_scroll = ScrollHandle::new();
        let r = self.session.repo();
        let staged = changes(r.head_tree(), &r.index);
        self.compare_staged = !staged.is_empty();
        self.selected_file = staged
            .into_iter()
            .next()
            .or_else(|| changes(&r.index, &r.working).into_iter().next());
        self.insert(String::new(), window, cx);
    }
    pub fn insert(&mut self, input: String, window: &mut Window, cx: &mut Context<Self>) {
        self.completion_cycle = None;
        self.history_index = None;
        self.set_input(input, window, cx);
    }
    pub fn set_input(&self, input: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.set(input, cx));
        self.input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }
    pub(crate) fn reveal_terminal(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !is_wide(window.viewport_size()) {
            self.mobile_scroll.scroll_to_item(2);
        }
        self.input.focus_handle(cx).focus(window, cx);
    }
    pub(crate) fn reveal_hints(&self, window: &Window) {
        if !is_wide(window.viewport_size()) {
            self.mobile_scroll.scroll_to_item(3);
        }
    }
    pub fn run(&mut self, input: &str, cx: &mut Context<Self>) {
        if input.trim().is_empty() {
            return;
        }
        let before = self.session.repo().clone();
        self.editor = None;
        self.history.push(input.to_string());
        self.history_index = None;
        self.completion_cycle = None;
        let _ = self.session.execute(input);
        if self.session.repo().merge != before.merge
            && let Some(file) = self.session.repo().conflicts().next()
        {
            self.selected_file = Some(file.into());
            self.compare_staged = false;
            self.selected_commit = None;
        }
        if let Some(file) = &self.selected_file {
            let r = self.session.repo();
            let was_staged = before.index.get(file) != before.head_tree().get(file);
            let staged = r.index.get(file) != r.head_tree().get(file);
            if was_staged != staged {
                self.compare_staged = staged;
            }
        }
        self.refresh(cx);
    }
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.campaign.record(&self.session);
        self.selected_commit = self
            .selected_commit
            .filter(|id| self.session.repo().commits.contains_key(id));
        self.terminal_scroll.scroll_to_bottom();
        cx.notify();
    }
    fn header(&self, wide: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let mission = self.session.mission();
        let b = mission.brief();
        let solved = self.session.solved();
        let stats = self.session.stats();
        let next = MISSIONS.get(mission.index() + 1).copied();
        let undo = if self.session.can_undo() {
            button("undo", "Undo").on_click(cx.listener(|this, _, _, cx| {
                this.editor = None;
                this.session.undo();
                this.refresh(cx);
            }))
        } else {
            disabled("undo", "Undo")
        };
        let redo = if self.session.can_redo() {
            button("redo", "Redo").on_click(cx.listener(|this, _, _, cx| {
                this.editor = None;
                this.session.redo();
                this.refresh(cx);
            }))
        } else {
            disabled("redo", "Redo")
        };
        let reset =
            if self.confirm_reset && self.guide.step().is_none() {
                row()
                    .gap_1()
                    .child(caption("Start over?"))
                    .child(
                        button("reset-confirm", "Reset mission")
                            .track_focus(&self.controls.reset)
                            .focus(|s| s.border_color(rgb(CONFLICT)))
                            .role(Role::Button)
                            .text_color(rgb(CONFLICT))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.select(this.session.mission(), w, cx)
                            })),
                    )
                    .child(
                        button("cancel-reset", "Keep playing")
                            .track_focus(&self.controls.cancel)
                            .focus(|s| s.border_color(rgb(BRASS)))
                            .role(Role::Button)
                            .on_click(cx.listener(|game, _, window, cx| {
                                controls::cancel_reset(game, window, cx)
                            })),
                    )
            } else {
                row().child(
                    button("reset", "Reset")
                        .role(Role::Button)
                        .aria_keyshortcuts(RESET_KEY)
                        .on_click(cx.listener(|game, _, window, cx| {
                            controls::open_reset(game, window, cx)
                        })),
                )
            };
        let moves = format!(
            "{} {}",
            stats.steps,
            if stats.steps == 1 { "move" } else { "moves" }
        );
        let score = if solved {
            row()
                .gap_2()
                .child(star_rating(self.session.stars()))
                .child(caption(moves))
        } else {
            row().child(caption(format!("{moves}, par {}", b.par)))
        };
        let controls = row()
            .flex_wrap()
            .gap_2()
            .child(score)
            .child(div().w(px(1.)).h(px(18.)).mx_1().bg(rgb(LINE)))
            .child(undo)
            .child(redo)
            .child(reset)
            .when(wide, |p| {
                let open = self.panels.hints_open;
                p.child(
                    button("toggle-hints", if open { "Hide hints" } else { "Hints" })
                        .focusable()
                        .focus(|s| s.border_color(rgb(STAGED)))
                        .role(Role::Button)
                        .aria_expanded(open)
                        .aria_keyshortcuts(HINTS_KEY)
                        .on_click(cx.listener(|game, _, window, cx| {
                            controls::toggle_hints(game, window, cx)
                        })),
                )
            })
            .when(solved, |p| match next {
                Some(next) => p.child(
                    primary("next-mission", "Next mission")
                        .role(Role::Button)
                        .aria_label(format!("Next mission: {}", next.brief().title))
                        .on_click(cx.listener(move |this, _, w, cx| this.select(next, w, cx))),
                ),
                None => p.child(text("All missions cleared", BODY_SIZE, ADDED)),
            })
            .child(
                button("help", "? Help")
                    .focusable()
                    .focus(|s| s.border_color(rgb(BRASS)))
                    .role(Role::Button)
                    .aria_label("Help and keyboard shortcuts")
                    .aria_keyshortcuts("?")
                    .on_click(
                        cx.listener(|game, _, window, cx| guide::open_shortcuts(game, window, cx)),
                    ),
            )
            .child(
                button(
                    "missions",
                    if self.mission_menu {
                        "Close"
                    } else {
                        "Missions"
                    },
                )
                .role(Role::Button)
                .aria_keyshortcuts(MISSIONS_KEY)
                .aria_expanded(self.mission_menu)
                .on_click(
                    cx.listener(|game, _, window, cx| controls::toggle_missions(game, window, cx)),
                ),
            );
        let plate = col()
            .flex_none()
            .items_center()
            .justify_center()
            .px_2()
            .py_1()
            .border_l_2()
            .border_color(rgb(BRASS))
            .bg(rgb(SURFACE))
            .child(
                code("GIT RESCUE", BRASS)
                    .text_size(px(11.))
                    .line_height(px(15.)),
            )
            .child(display(format!("{:02}", mission.index() + 1), 31., TEXT));
        let title = row()
            .min_w_0()
            .flex_wrap()
            .gap_x_2()
            .child(
                display(b.title, if wide { 38. } else { 32. }, TEXT)
                    .min_w_0()
                    .id("mission-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(b.title),
            )
            .when(solved, |p| p.child(text("Rescued", LABEL_SIZE, ADDED)));
        let dispatch = text(b.dispatch, BODY_SIZE, SOFT);
        let brief = if wide {
            row().gap_3().child(plate).child(
                col()
                    .min_w_0()
                    .flex_1()
                    .child(row().justify_between().gap_3().child(title).child(controls))
                    .child(dispatch),
            )
        } else {
            col()
                .gap_1()
                .child(row().gap_3().child(plate).child(title))
                .child(dispatch)
                .child(controls.mt_2())
        };
        brief
            .id("mission-brief")
            .track_scroll(self.guide.anchor(Step::Mission))
            .min_w_0()
            .flex_none()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(rgb(LINE))
    }
    fn mission_select(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cleared = MISSIONS
            .iter()
            .filter(|&&m| self.campaign.best(m) > 0)
            .count();
        col()
            .id("mission-menu")
            .track_focus(&self.controls.missions)
            .role(Role::ListBox)
            .aria_label("Missions")
            .track_scroll(&self.controls.menu_scroll)
            .overflow_y_scroll()
            .max_h(relative(0.55))
            .flex_none()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .bg(rgb(SURFACE))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(caption(format!("{cleared} of {} cleared", MISSIONS.len())))
                    .child(
                        button(
                            "unlock",
                            if self.campaign.unlock_all {
                                "Lock unplayed missions"
                            } else {
                                "Unlock all missions"
                            },
                        )
                        .track_focus(&self.controls.unlock)
                        .focus(|s| s.border_color(rgb(BRASS)))
                        .role(Role::Button)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.campaign.unlock_all = !this.campaign.unlock_all;
                            if !this.campaign.unlocked(this.controls.mission) {
                                this.controls.mission = this.session.mission();
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(
                row()
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .children(TRACKS.iter().enumerate().map(|(i, track)| {
                        let missions: Vec<_> = MISSIONS
                            .into_iter()
                            .filter(|m| m.brief().track == i)
                            .collect();
                        col()
                            .gap_1()
                            .flex_1()
                            .min_w(px(200.))
                            .child(heading(*track).pb_1())
                            .when(missions.is_empty(), |p| p.child(caption("Coming later")))
                            .children(missions.into_iter().map(|m| {
                                let unlocked = self.campaign.unlocked(m);
                                let active = m == self.session.mission();
                                let cursor = m == self.controls.mission;
                                let best = self.campaign.best(m);
                                row()
                                    .id(("select-mission", m.index()))
                                    .track_scroll(&self.controls.mission_rows[m.index()])
                                    .role(Role::ListBoxOption)
                                    .aria_label(m.brief().title)
                                    .aria_selected(cursor)
                                    .when(cursor, |p| {
                                        p.aria_active_descendant().border_color(rgb(BRASS))
                                    })
                                    .when(!cursor, |p| p.border_color(rgba(0)))
                                    .border_1()
                                    .justify_between()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.))
                                    .when(active, |p| p.bg(rgb(HOVER)))
                                    .child(text(
                                        format!("{}. {}", m.index() + 1, m.brief().title),
                                        BODY_SIZE,
                                        if unlocked { TEXT } else { MUTED },
                                    ))
                                    .child(if !unlocked {
                                        caption("Locked").into_any_element()
                                    } else if best > 0 {
                                        star_rating(best).into_any_element()
                                    } else {
                                        div().into_any_element()
                                    })
                                    .when(unlocked, |b| {
                                        b.cursor_pointer().hover(|s| s.bg(rgb(HOVER))).on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                controls::choose_mission(this, m, window, cx)
                                            }),
                                        )
                                    })
                                    .when(!unlocked, |b| b.cursor_not_allowed())
                            }))
                    })),
            )
    }
}

pub(crate) fn is_wide(viewport: Size<Pixels>) -> bool {
    viewport.width >= px(985.) && viewport.height >= px(460.)
}

impl Render for Game {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let wide = is_wide(viewport);
        let workspace = col()
            .min_w_0()
            .min_h_0()
            .when(wide, |p| p.flex_1())
            .when(!wide, |p| p.flex_none())
            .child(graph_pane::pane(self, wide, cx));
        let goals = div()
            .id("tour-goals-anchor")
            .flex_none()
            .track_scroll(self.guide.anchor(Step::Goals))
            .child(goals::strip(self, wide, cx));
        let terminal = col()
            .id("tour-terminal-anchor")
            .track_scroll(self.guide.anchor(Step::Terminal))
            .min_w_0()
            .min_h_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(cli_pane::pane(self, wide, cx));
        let body = if wide {
            panels::resizable_body(&self.panels, cx)
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(workspace)
                        .child(panels::divider(Split::Terminal, cx))
                        .child(
                            col()
                                .flex_none()
                                .min_h_0()
                                .h(self.panels.terminal_height)
                                .max_h(relative(TERMINAL_MAX_FRACTION))
                                .child(goals)
                                .child(terminal.flex_1()),
                        ),
                )
                .when(
                    self.panels.hints_open || self.guide.step() == Some(Step::Hints),
                    |p| {
                        p.child(panels::divider(Split::Hints, cx)).child(
                            col()
                                .id("tour-hints-anchor")
                                .track_scroll(self.guide.anchor(Step::Hints))
                                .flex_none()
                                .min_h_0()
                                .w(self.panels.hints_width(viewport))
                                .bg(rgb(SURFACE))
                                .child(copilot_pane::pane(self, cx)),
                        )
                    },
                )
                .into_any_element()
        } else {
            col()
                .id("game-main")
                .track_scroll(&self.mobile_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(workspace)
                .child(goals)
                .child(terminal.h(px(360.)).flex_none())
                .child(
                    col()
                        .id("tour-hints-anchor")
                        .track_scroll(self.guide.anchor(Step::Hints))
                        .flex_none()
                        .bg(rgb(SURFACE))
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .child(copilot_pane::pane(self, cx)),
                )
                .into_any_element()
        };
        col()
            .size_full()
            .relative()
            .capture_key_down(cx.listener(guide::on_key))
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family(SANS)
            .text_size(px(BODY_SIZE))
            .line_height(px(23.))
            .child(self.header(wide, cx))
            .when(self.mission_menu && self.guide.step().is_none(), |p| {
                p.child(self.mission_select(cx))
            })
            .child(body)
            .when_some(self.guide.page, |p, page| {
                p.child(guide::overlay(self, page, cx))
            })
    }
}
