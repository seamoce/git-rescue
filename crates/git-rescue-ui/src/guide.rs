use crate::{
    app::{Game, is_wide},
    controls::{self, HINTS_KEY, MISSIONS_KEY, RESET_KEY},
    theme::*,
};
use gpui::{prelude::*, *};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Mission,
    Workspace,
    Goals,
    Terminal,
    Hints,
}

const STEPS: [Step; 5] = [
    Step::Mission,
    Step::Workspace,
    Step::Goals,
    Step::Terminal,
    Step::Hints,
];

impl Step {
    fn index(self) -> usize {
        self as usize
    }

    fn caption(self) -> (&'static str, &'static str) {
        match self {
            Self::Mission => (
                "Mission brief",
                "Read the situation here. Missions lets you switch exercises; Reset restarts this one after you confirm.",
            ),
            Self::Workspace => (
                "Repository workspace",
                "Browse the working tree, staging area, and committed files. Select a file to see its diff below.",
            ),
            Self::Goals => (
                "Rescue checklist",
                "These are the conditions for clearing the mission. Check what changed after each move.",
            ),
            Self::Terminal => (
                "Simulated terminal",
                "Run commands here. Read-only inspection costs no moves, and nothing here touches a real repository.",
            ),
            Self::Hints => (
                "Hints",
                "Choose a nudge, strategy, or suggested command. Opening this panel is free; asking for a hint can lower your rating.",
            ),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Page {
    Shortcuts,
    Tour(Step),
}

pub(crate) struct Guide {
    pub page: Option<Page>,
    previous: Option<FocusHandle>,
    tour_scroll: Option<Point<Pixels>>,
    close: FocusHandle,
    back: FocusHandle,
    next: FocusHandle,
    anchors: [ScrollHandle; STEPS.len()],
}

impl Guide {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            page: None,
            previous: None,
            tour_scroll: None,
            close: cx.focus_handle(),
            back: cx.focus_handle(),
            next: cx.focus_handle(),
            anchors: std::array::from_fn(|_| ScrollHandle::new()),
        }
    }

    pub(crate) fn anchor(&self, step: Step) -> &ScrollHandle {
        &self.anchors[step.index()]
    }

    pub(crate) fn step(&self) -> Option<Step> {
        match self.page {
            Some(Page::Tour(step)) => Some(step),
            _ => None,
        }
    }

    fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Game>) {
        if self.page.is_none() {
            self.previous = window.focused(cx);
        }
        self.close.focus(window, cx);
        self.page = Some(page);
        cx.notify();
    }

    fn cycle(&self, backward: bool, window: &mut Window, cx: &mut App) {
        // Back is absent on the first step, but is the Quick start button in the reference.
        let all = [&self.close, &self.back, &self.next];
        let first = [&self.close, &self.next];
        let handles: &[&FocusHandle] = if self.step() == Some(Step::Mission) {
            &first
        } else {
            &all
        };
        let current = handles.iter().position(|handle| handle.is_focused(window));
        let next = match (current, backward) {
            (Some(0) | None, true) => handles.len() - 1,
            (Some(i), true) => i - 1,
            (Some(i), false) => (i + 1) % handles.len(),
            (None, false) => 0,
        };
        handles[next].focus(window, cx);
    }
}

pub(crate) fn open_shortcuts(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    game.guide.open(Page::Shortcuts, window, cx);
}

pub(crate) fn start(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    game.guide.tour_scroll = Some(game.mobile_scroll.offset());
    game.guide.open(Page::Tour(Step::Mission), window, cx);
    game.guide.next.focus(window, cx);
}

fn close(game: &mut Game, restore_scroll: bool, window: &mut Window, cx: &mut Context<Game>) {
    game.guide.page = None;
    if let Some(offset) = game.guide.tour_scroll.take()
        && restore_scroll
    {
        game.mobile_scroll.set_offset(offset);
    }
    if let Some(previous) = game.guide.previous.take() {
        previous.focus(window, cx);
    } else {
        window.blur(cx);
    }
    cx.notify();
}

fn step_to(game: &mut Game, step: Step, window: &mut Window, cx: &mut Context<Game>) {
    game.guide.page = Some(Page::Tour(step));
    if !is_wide(window.viewport_size()) {
        match step {
            Step::Mission => game.mobile_scroll.set_offset(Point::default()),
            // In the stacked layout the workspace is child 0; its file columns come after its history.
            Step::Workspace => {
                let columns = game.guide.anchor(Step::Workspace).bounds();
                let page = game.mobile_scroll.bounds();
                let offset = game.mobile_scroll.offset();
                game.mobile_scroll.set_offset(point(
                    offset.x,
                    offset.y + page.top() - columns.top() + px(8.),
                ));
            }
            Step::Goals => game.mobile_scroll.scroll_to_top_of_item(1),
            Step::Terminal => game.mobile_scroll.scroll_to_item(2),
            Step::Hints => game.mobile_scroll.scroll_to_item(3),
        }
    }
    if step == Step::Mission && game.guide.back.is_focused(window) {
        game.guide.next.focus(window, cx);
    }
    cx.notify();
}

fn is_question(stroke: &Keystroke) -> bool {
    !stroke.modifiers.control
        && !stroke.modifiers.platform
        && (stroke.key == "?" || stroke.key_char.as_deref() == Some("?"))
}

pub(crate) fn on_key(
    game: &mut Game,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<Game>,
) {
    let stroke = &event.keystroke;
    if matches!(game.guide.page, Some(Page::Shortcuts))
        && let Some(shortcut) = controls::Shortcut::from_key(stroke, cx)
    {
        if !event.is_held {
            close(game, true, window, cx);
            shortcut.invoke(game, window, cx);
        }
    } else if game.guide.page.is_some() {
        match stroke.key.as_str() {
            "escape" => close(game, true, window, cx),
            "tab" => game.guide.cycle(stroke.modifiers.shift, window, cx),
            key @ ("left" | "right") if game.guide.step().is_some() => {
                let index = game.guide.step().unwrap().index();
                let next = if key == "left" {
                    index.checked_sub(1)
                } else {
                    Some(index + 1)
                };
                if let Some(step) = next.and_then(|i| STEPS.get(i)).copied() {
                    step_to(game, step, window, cx);
                }
            }
            _ => return,
        }
    } else if !event.is_held && is_question(stroke) {
        let terminal = game.input.read(cx);
        if (terminal.focus_handle(cx).is_focused(window) && !terminal.value().is_empty())
            || game
                .editor
                .as_ref()
                .is_some_and(|editor| editor.has_focus(window, cx))
        {
            return;
        }
        open_shortcuts(game, window, cx);
    } else if !controls::on_key(game, event, window, cx) {
        return;
    }
    window.prevent_default();
    cx.stop_propagation();
}

fn keycap(label: &str) -> Div {
    code(label, TEXT)
        .text_size(px(LABEL_SIZE))
        .line_height(px(20.))
        .px_2()
        .py_1()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(BG))
}

fn shortcuts() -> Div {
    col().gap_4().children([
        ("Game · Alt is Option on Mac", &[
            (&[HINTS_KEY][..], "Open Hints. Use Tab to choose a hint and Enter to request it."),
            (&[MISSIONS_KEY], "Open Missions. Use ↑ / ↓ and Enter to select a mission, or Tab for Unlock all."),
            (&[RESET_KEY], "Open the reset confirmation. Tab to Reset mission and press Enter to confirm."),
            (&["?"], "Open help when you’re not typing."),
            (&["Esc"], "Close help, Missions, or the reset confirmation."),
        ][..]),
        ("Terminal", &[
            (&["Enter"][..], "Run the current command."),
            (&["Tab"], "Complete a command. Press again to cycle matches."),
            (&["↑", "↓"], "Recall earlier or later commands."),
            (&["Home", "End"], "Go to the start or end of the input."),
        ][..]),
        ("Desktop dividers", &[
            (&["Arrow keys"][..], "Resize a divider after clicking it."),
            (&["Enter"], "Reset the focused divider to its default size."),
        ][..]),
    ].into_iter().map(|(title, keys)| {
        col().flex_none().gap_2().child(display(title, 20., TEXT))
            .children(keys.iter().map(|(keys, label)| row().flex_wrap().gap_2()
                .child(row().flex_none().gap_1().children(keys.iter().map(|key| keycap(key))))
                .child(text(*label, BODY_SIZE, SOFT).min_w_0())))
    }))
}

fn frame() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .occlude()
}

fn help_card(id: &'static str, name: &'static str) -> Stateful<Div> {
    col()
        .id(id)
        .role(Role::Dialog)
        .aria_label(name)
        .occlude()
        .min_w_0()
        .min_h_0()
        .border_1()
        .border_color(rgb(LINE))
        .rounded(px(6.))
        .bg(rgb(SURFACE))
}

pub(crate) fn overlay(game: &Game, page: Page, cx: &mut Context<Game>) -> Div {
    if let Page::Tour(step) = page {
        return tour(game, step, cx);
    }
    frame()
        .p_4()
        .child(
            div()
                .id("help-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x000000b3))
                .occlude()
                .on_click(cx.listener(|game, _, window, cx| close(game, true, window, cx))),
        )
        .child(
            help_card("help-dialog", "Keyboard shortcuts")
                .w_full()
                .max_w(px(660.))
                .max_h_full()
                .child(
                    row()
                        .flex_none()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(rgb(LINE))
                        .gap_2()
                        .justify_between()
                        .child(
                            row()
                                .min_w_0()
                                .gap_2()
                                .child(code("?", BRASS))
                                .child(display("Keyboard shortcuts", 24., TEXT)),
                        )
                        .child(
                            button("help-close", "Close")
                                .role(Role::Button)
                                .track_focus(&game.guide.close)
                                .focus(|s| s.border_color(rgb(BRASS)))
                                .on_click(
                                    cx.listener(|game, _, window, cx| {
                                        close(game, true, window, cx)
                                    }),
                                ),
                        ),
                )
                .child(
                    col()
                        .id("help-content")
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_4()
                        .child(shortcuts()),
                )
                .child(
                    row()
                        .flex_none()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .px_4()
                        .py_3()
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .child(
                            button("help-tour", "Quick start")
                                .role(Role::Button)
                                .track_focus(&game.guide.back)
                                .focus(|s| s.border_color(rgb(BRASS)))
                                .on_click(
                                    cx.listener(|game, _, window, cx| start(game, window, cx)),
                                ),
                        )
                        .child(
                            primary("help-terminal", "Go to terminal")
                                .role(Role::Button)
                                .track_focus(&game.guide.next)
                                .focus(|s| s.border_color(rgb(BRASS)))
                                .on_click(cx.listener(|game, _, window, cx| {
                                    close(game, false, window, cx);
                                    game.mission_menu = false;
                                    game.confirm_reset = false;
                                    game.reveal_terminal(window, cx);
                                })),
                        ),
                ),
        )
}

fn tour(game: &Game, step: Step, cx: &mut Context<Game>) -> Div {
    let (title, detail) = step.caption();
    let index = step.index();
    let starter = game.session.mission().brief().starter;
    let fresh = game.session.log().is_empty()
        && game.input.read(cx).value().is_empty()
        && game.editor.is_none();
    let back = index.checked_sub(1).map(|i| STEPS[i]);
    let next = STEPS.get(index + 1).copied();
    let label = if next.is_some() {
        "Next".to_owned()
    } else if fresh {
        format!("Run {starter}")
    } else {
        "Go to terminal".to_owned()
    };
    let card = help_card("tour-card", title)
        .border_color(rgb(BRASS))
        .child(
            row()
                .flex_none()
                .gap_2()
                .px_4()
                .py_2()
                .justify_between()
                .child(
                    code(format!("TOUR {}/{}", index + 1, STEPS.len()), BRASS)
                        .text_size(px(LABEL_SIZE)),
                )
                .child(
                    button("tour-skip", "Skip")
                        .role(Role::Button)
                        .track_focus(&game.guide.close)
                        .focus(|s| s.border_color(rgb(BRASS)))
                        .on_click(cx.listener(|game, _, window, cx| close(game, true, window, cx))),
                ),
        )
        .child(
            col()
                .id("tour-detail")
                .min_h_0()
                .overflow_y_scroll()
                .px_4()
                .pb_2()
                .gap_1()
                .child(display(title, 24., TEXT))
                .child(text(detail, BODY_SIZE, SOFT)),
        )
        .child(
            row()
                .flex_none()
                .gap_2()
                .justify_end()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(rgb(LINE))
                .when_some(back, |p, previous| {
                    p.child(
                        button("tour-back", "Back")
                            .role(Role::Button)
                            .track_focus(&game.guide.back)
                            .focus(|s| s.border_color(rgb(BRASS)))
                            .on_click(cx.listener(move |game, _, window, cx| {
                                step_to(game, previous, window, cx)
                            })),
                    )
                })
                .child(
                    primary("tour-next", label)
                        .role(Role::Button)
                        .track_focus(&game.guide.next)
                        .focus(|s| s.border_color(rgb(BRASS)))
                        .on_click(cx.listener(move |game, _, window, cx| {
                            if let Some(next) = next {
                                step_to(game, next, window, cx);
                            } else {
                                close(game, false, window, cx);
                                game.mission_menu = false;
                                game.confirm_reset = false;
                                if fresh {
                                    game.run(starter, cx);
                                }
                                game.reveal_terminal(window, cx);
                            }
                        })),
                ),
        );
    let anchor = game.guide.anchor(step).clone();
    let mobile = game.mobile_scroll.clone();
    frame().child(container_query(move |viewport, _, _| {
        // This runs in prepaint, after the workspace has recorded this frame’s bounds.
        let screen = Bounds::new(Point::default(), viewport);
        let clip = if is_wide(viewport) || step == Step::Mission {
            screen
        } else {
            mobile.bounds().intersect(&screen)
        };
        let target = anchor.bounds().intersect(&clip);
        spotlight(screen, target, card)
    }))
}

fn rect(bounds: Bounds<Pixels>) -> Div {
    div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
}

fn spotlight(screen: Bounds<Pixels>, target: Bounds<Pixels>, card: Stateful<Div>) -> Div {
    let width = (screen.size.width - px(24.)).clamp(px(0.), px(432.));
    let pad = px(12.);
    let gap = px(12.);
    let center = ((target.left() + target.right() - width) / 2.)
        .clamp(pad, (screen.right() - width - pad).max(pad));
    let above = target.top() - gap - pad;
    let below = screen.bottom() - target.bottom() - gap - pad;
    let preferred = if screen.size.width < px(440.) {
        px(230.)
    } else {
        px(190.)
    };
    let card = card.absolute().w(width);
    let card = if target.right() + gap + width + pad <= screen.right() {
        card.left(target.right() + gap)
            .top(
                target
                    .top()
                    .clamp(pad, (screen.bottom() - px(220.)).max(pad)),
            )
            .max_h(screen.size.height - px(24.))
    } else if target.left() - gap - width >= pad {
        card.left(target.left() - gap - width)
            .top(
                target
                    .top()
                    .clamp(pad, (screen.bottom() - px(220.)).max(pad)),
            )
            .max_h(screen.size.height - px(24.))
    } else if below >= preferred || (below >= above && below > px(140.)) {
        card.left(center).top(target.bottom() + gap).max_h(below)
    } else if above > px(140.) {
        card.left(center)
            .bottom(screen.bottom() - target.top() + gap)
            .max_h(above)
    } else {
        // On very small screens keep one end of the spotlight visible, with a scrollable card.
        card.left(center)
            .max_h(screen.size.height * 0.53)
            .when(above >= below, |p| p.top(pad))
            .when(above < below, |p| p.bottom(pad))
    };
    if target.size.width <= px(0.) || target.size.height <= px(0.) {
        return div()
            .relative()
            .size_full()
            .child(rect(screen).bg(rgba(0x000000b3)))
            .child(card);
    }
    let shade = rgba(0x000000b3);
    div()
        .relative()
        .size_full()
        .children(
            [
                Bounds::new(Point::default(), size(screen.size.width, target.top())),
                Bounds::new(
                    point(px(0.), target.bottom()),
                    size(screen.size.width, screen.bottom() - target.bottom()),
                ),
                Bounds::new(
                    point(px(0.), target.top()),
                    size(target.left(), target.size.height),
                ),
                Bounds::new(
                    point(target.right(), target.top()),
                    size(screen.right() - target.right(), target.size.height),
                ),
            ]
            .map(|b| rect(b).bg(shade)),
        )
        .child(rect(target).border_1().border_color(rgb(BRASS)))
        .child(card)
}
