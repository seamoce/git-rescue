use crate::{app::Game, theme::*};
use gpui::{prelude::*, *};

fn objective(index: usize, label: &str, done: bool, next: bool) -> Stateful<Div> {
    let (color, status) = if done {
        (ADDED, "Complete")
    } else if next {
        (WORKING, "Next goal")
    } else {
        (MUTED, "Incomplete")
    };
    let mark = row()
        .w(px(14.))
        .h(px(20.))
        .flex_none()
        .justify_center()
        .child(if done {
            text("✓", LABEL_SIZE, color)
        } else {
            div()
                .size(px(11.))
                .rounded_full()
                .border_1()
                .border_color(rgb(color))
        });
    row()
        .id(("objective", index))
        .role(Role::ListItem)
        .aria_label(format!("{status}: {label}"))
        .min_w_0()
        .items_start()
        .gap_2()
        .child(mark)
        .child(text(label, LABEL_SIZE, if done { SOFT } else { TEXT }).min_w_0())
}

pub(crate) fn strip(game: &Game, wide: bool, cx: &mut Context<Game>) -> Div {
    let labels = game.session.mission().brief().objectives;
    let checks = game.session.checks();
    let next = checks.iter().position(|&done| !done);
    let complete = checks.iter().filter(|&&done| done).count();
    let total = labels.len();
    let count = format!("{complete}/{total}");
    let count_color = if next.is_none() { ADDED } else { SOFT };
    let objective_at = |index| objective(index, labels[index], checks[index], next == Some(index));
    let strip = col()
        .flex_none()
        .min_w_0()
        .px_4()
        .border_t_1()
        .border_color(rgb(LINE))
        .bg(rgb(SURFACE));

    if wide {
        return strip.py_2().child(
            row()
                .gap_3()
                .child(
                    row()
                        .flex_none()
                        .gap_2()
                        .pr_3()
                        .border_r_1()
                        .border_color(rgb(LINE))
                        .child(display("Goals", 18., TEXT))
                        .child(code(count, count_color)),
                )
                .child(
                    row()
                        .id("objective-list")
                        .role(Role::List)
                        .min_w_0()
                        .flex_1()
                        .items_start()
                        .gap_3()
                        .children((0..total).map(|i| objective_at(i).flex_1())),
                ),
        );
    }

    let expanded = game.goals_expanded;
    let toggle = button(
        "toggle-goals",
        format!("{count} {}", if expanded { "Hide" } else { "Show" }),
    )
    .font_family(MONO)
    .text_size(px(LABEL_SIZE))
    .text_color(rgb(count_color))
    .min_h(px(44.))
    .flex()
    .items_center()
    .focusable()
    .focus(|s| s.border_color(rgb(STAGED)))
    .role(Role::Button)
    .aria_label(format!("Mission goals, {complete} of {total} complete"))
    .aria_expanded(expanded)
    .on_click(cx.listener(|game, _, _, cx| {
        game.goals_expanded = !game.goals_expanded;
        cx.notify();
    }));

    strip
        .py_2()
        .gap_2()
        .child(
            row()
                .gap_3()
                .justify_between()
                .child(
                    col()
                        .min_w_0()
                        .gap_1()
                        .child(caption(if !expanded && next.is_some() {
                            "Next goal"
                        } else {
                            "Goals"
                        }))
                        .when(!expanded, |p| match next {
                            Some(i) => p.child(text(labels[i], BODY_SIZE, TEXT)),
                            None => p.child(text("✓ All goals complete", BODY_SIZE, ADDED)),
                        }),
                )
                .child(toggle),
        )
        .when(expanded, |p| {
            p.child(
                col()
                    .id("objective-list")
                    .role(Role::List)
                    .gap_2()
                    .pb_1()
                    .children((0..total).map(objective_at)),
            )
        })
}
