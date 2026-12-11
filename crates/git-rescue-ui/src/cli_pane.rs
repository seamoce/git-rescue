use crate::{app::Game, guide, theme::*};
use git_game_core::{
    cli::{CHEATSHEET, OutputStyle, completions},
    session::Entry,
};
use gpui::{prelude::*, *};

actions!(rescue_terminal, [Submit, Complete, Previous, Next]);
pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", Submit, Some("Terminal")),
        KeyBinding::new("tab", Complete, Some("Terminal")),
        KeyBinding::new("up", Previous, Some("Terminal")),
        KeyBinding::new("down", Next, Some("Terminal")),
    ]);
}
fn submit(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    let command = game.input.read(cx).value().trim().to_string();
    if command.is_empty() {
        return;
    }
    game.run(&command, cx);
    game.insert(String::new(), window, cx);
}
fn complete(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    let current = game.input.read(cx).value().to_string();
    if let Some((list, index)) = &mut game.completion_cycle
        && list[*index] == current
    {
        *index = (*index + 1) % list.len();
        let choice = list[*index].clone();
        game.set_input(choice, window, cx);
        return;
    }
    let list = completions(game.session.repo(), &current);
    if let Some(choice) = list.first().cloned() {
        game.completion_cycle = Some((list, 0));
        game.set_input(choice, window, cx);
    }
}
fn history(game: &mut Game, older: bool, window: &mut Window, cx: &mut Context<Game>) {
    let len = game.history.len();
    if len == 0 {
        return;
    }
    if game.history_index.is_none() {
        game.draft = game.input.read(cx).value().to_string();
    }
    game.history_index = match (older, game.history_index) {
        (true, None) => Some(len - 1),
        (true, Some(i)) => Some(i.saturating_sub(1)),
        (false, Some(i)) if i + 1 < len => Some(i + 1),
        _ => None,
    };
    game.completion_cycle = None;
    let input = game
        .history_index
        .map_or_else(|| game.draft.clone(), |i| game.history[i].clone());
    game.set_input(input, window, cx);
}

fn output(entry: &Entry) -> Div {
    let color = if entry.failed { REMOVED } else { SOFT };
    let highlights = entry.highlights.iter().map(|highlight| {
        let color = match highlight.style {
            OutputStyle::Staged
            | OutputStyle::DiffAdded
            | OutputStyle::BranchRef
            | OutputStyle::Success => ADDED,
            OutputStyle::Unstaged | OutputStyle::Untracked | OutputStyle::DiffRemoved => REMOVED,
            OutputStyle::Conflict => CONFLICT,
            OutputStyle::DiffHeader => TEXT,
            OutputStyle::CommitHash => WORKING,
            OutputStyle::CurrentRef => STAGED,
        };
        let style = HighlightStyle {
            color: Some(rgb(color).into()),
            ..Default::default()
        };
        (highlight.range.clone(), style)
    });
    mono(color).child(StyledText::new(entry.response.as_str()).with_highlights(highlights))
}

pub fn pane(game: &Game, wide: bool, cx: &mut Context<Game>) -> Div {
    let b = game.session.mission().brief();
    col()
        .size_full()
        .min_h_0()
        .bg(rgb(SUNK))
        .child(
            row()
                .justify_between()
                .flex_none()
                .gap_2()
                .px_4()
                .pt_2()
                .child(
                    row()
                        .min_w_0()
                        .gap_2()
                        .child(code(">_", BRASS).flex_none())
                        .child(display("Terminal", 20., TEXT).flex_none())
                        .when(wide, |p| p.child(code(b.slug, MUTED).min_w_0().truncate())),
                )
                .child(
                    tab("cheatsheet", "Supported commands", game.cheatsheet)
                        .flex_none()
                        .on_click(cx.listener(|g, _, _, cx| {
                            g.cheatsheet = !g.cheatsheet;
                            cx.notify();
                        })),
                ),
        )
        .child(
            col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .when(game.cheatsheet, |p| {
                    p.child(
                        div()
                            .id("cheatsheet-body")
                            .overflow_y_scroll()
                            .max_h(relative(0.56))
                            .flex_none()
                            .mx_4()
                            .mt_2()
                            .p_3()
                            .rounded(px(5.))
                            .bg(rgb(SURFACE))
                            .grid()
                            .grid_cols(if wide { 2 } else { 1 })
                            .gap_x_4()
                            .gap_y_2()
                            .children(CHEATSHEET.iter().map(|&(command, description)| {
                                col()
                                    .min_w_0()
                                    .child(code(command, TEXT))
                                    .child(caption(description))
                            })),
                    )
                })
                .child(
                    col()
                        .id("terminal-log")
                        .track_scroll(&game.terminal_scroll)
                        .overflow_y_scroll()
                        .flex_1()
                        .min_h_0()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .when(game.session.log().is_empty(), |p| {
                            p.child(
                                row()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(text("Start by looking around:", BODY_SIZE, SOFT))
                                    .child(
                                        button("starter", b.starter)
                                            .font_family(MONO)
                                            .text_color(rgb(TEXT))
                                            .on_click(cx.listener(move |g, _, w, cx| {
                                                g.run(b.starter, cx);
                                                g.input.focus_handle(cx).focus(w, cx);
                                            })),
                                    )
                                    .child(
                                        tab("quick-start", "Quick start", false)
                                            .focusable()
                                            .role(Role::Button)
                                            .on_click(cx.listener(|game, _, window, cx| {
                                                guide::start(game, window, cx)
                                            })),
                                    ),
                            )
                        })
                        .children(game.session.log().iter().map(|entry| {
                            col()
                                .min_w_0()
                                .child(
                                    row()
                                        .gap_2()
                                        .items_start()
                                        .child(code("$", MUTED).flex_none())
                                        .child(code(entry.input.clone(), TEXT).min_w_0()),
                                )
                                .when(!entry.response.is_empty(), |p| p.child(output(entry)))
                        })),
                ),
        )
        .child(
            row()
                .key_context("Terminal")
                .flex_none()
                .gap_2()
                .mx_4()
                .mb_3()
                .pl_3()
                .pr_1()
                .py_1()
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(LINE))
                .bg(rgb(BG))
                .on_action(cx.listener(|g, _: &Submit, w, cx| submit(g, w, cx)))
                .on_action(cx.listener(|g, _: &Complete, w, cx| complete(g, w, cx)))
                .on_action(cx.listener(|g, _: &Previous, w, cx| history(g, true, w, cx)))
                .on_action(cx.listener(|g, _: &Next, w, cx| history(g, false, w, cx)))
                .child(code("$", MUTED).flex_none())
                .child(div().flex_1().min_w_0().child(game.input.clone()))
                .when(wide, |p| {
                    p.child(caption("Tab completes, ↑ ↓ recalls").flex_none())
                })
                .child(
                    primary("terminal-run", "Run")
                        .on_click(cx.listener(|g, _, w, cx| submit(g, w, cx))),
                ),
        )
}
