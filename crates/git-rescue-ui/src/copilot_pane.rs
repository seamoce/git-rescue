use crate::{app::Game, theme::*};
use git_game_core::agent::Tier;
use gpui::{prelude::*, *};

pub fn pane(game: &Game, cx: &mut Context<Game>) -> Div {
    let solved = game.session.solved();
    let hints = game.hints.iter().enumerate().map(|(i, h)| {
        col()
            .flex_none()
            .gap_1()
            .pl_3()
            .border_l_2()
            .border_color(rgb(if h.caution.is_some() { CONFLICT } else { LINE }))
            .child(caption(h.tier.label()))
            .child(text(h.text.clone(), BODY_SIZE, SOFT))
            .when_some(h.caution, |p, msg| p.child(text(msg, BODY_SIZE, CONFLICT)))
            .when_some(h.command.as_ref(), |p, command| {
                let command = command.clone();
                p.child(
                    row()
                        .mt_1()
                        .flex_wrap()
                        .gap_2()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .rounded(px(5.))
                        .bg(rgb(SUNK))
                        .child(code(command.clone(), TEXT).min_w_0())
                        .child(button(("insert-command", i), "Put in terminal").on_click(
                            cx.listener(move |game, _, w, cx| game.insert(command.clone(), w, cx)),
                        )),
                )
            })
    });
    col().size_full().min_h_0().child(
        col()
            .id("hint-feed")
            .track_scroll(&game.hint_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_4()
            .child(
                col()
                    .gap_2()
                    .child(heading("Hints"))
                    .child(caption(
                        "Hints lower your rating. Each one shows you a little more.",
                    ))
                    .child(
                        row().flex_wrap().gap_2().children(
                            [Tier::Nudge, Tier::Strategy, Tier::Command]
                                .into_iter()
                                .enumerate()
                                .map(|(index, tier)| {
                                    let label = tier.label();
                                    let id = ("hint", index);
                                    let control = if solved {
                                        disabled(id, label)
                                    } else {
                                        button(id, label)
                                    };
                                    control
                                        .track_focus(&game.controls.hints[index])
                                        .focus(|s| s.border_color(rgb(BRASS)))
                                        .role(Role::Button)
                                        .when(!solved, |p| {
                                            p.on_click(cx.listener(move |game, _, _, cx| {
                                                let h = game.session.hint(tier);
                                                game.hints.push(h);
                                                game.hint_scroll.scroll_to_bottom();
                                                cx.notify();
                                            }))
                                        })
                                }),
                        ),
                    ),
            )
            .children(hints),
    )
}
