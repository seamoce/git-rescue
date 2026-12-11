use gpui::{prelude::*, *};

// Surfaces: neutral graphite, no blue cast.
pub const BG: u32 = 0x1b1c1a;
pub const SURFACE: u32 = 0x222420;
pub const SUNK: u32 = 0x161715;
pub const HOVER: u32 = 0x2c2e29;
pub const LINE: u32 = 0x363831;
// Instrument markings, not a Git state.
pub const BRASS: u32 = 0xe9bb91;

// Text.
pub const TEXT: u32 = 0xe9e9e2;
pub const SOFT: u32 = 0xb7b9ae;
pub const MUTED: u32 = 0x8a8d80;

// Git states in the workspace; the terminal follows Git's console colors.
pub const WORKING: u32 = 0xd9a441;
pub const STAGED: u32 = 0x6ba6cf;
pub const COMMITTED: u32 = 0xc8cbc2;
pub const CONFLICT: u32 = 0xd3577f;

// Diff colors (also used for Git-style terminal output).
pub const ADDED: u32 = 0x8fbf6e;
pub const REMOVED: u32 = 0xd8705f;
pub const ADDED_BG: u32 = 0x1f2a1b;
pub const REMOVED_BG: u32 = 0x2e1f1c;

pub const SANS: &str = "IBM Plex Sans";
pub const MONO: &str = "IBM Plex Mono";
pub const BODY_SIZE: f32 = 16.;
pub const LABEL_SIZE: f32 = 14.;
pub const CODE_SIZE: f32 = 16.;
pub const CODE_LINE: f32 = 23.;
const DISPLAY: &str = "Barlow Semi Condensed";

pub fn row() -> Div {
    div().flex().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}

/// Git content: hashes, paths, commands, terminal output.
pub fn code(text: impl Into<SharedString>, color: u32) -> Div {
    mono(color).child(text.into())
}
pub fn mono(color: u32) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(CODE_SIZE))
        .line_height(px(CODE_LINE))
        .text_color(rgb(color))
}
/// Interface copy.
pub fn text(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .font_family(SANS)
        .text_size(px(size))
        .line_height(px((size * 1.45).round()))
        .text_color(rgb(color))
        .child(text.into())
}
pub fn display(t: impl Into<SharedString>, size: f32, color: u32) -> Div {
    text(t, size, color)
        .font_family(DISPLAY)
        .font_weight(FontWeight::BOLD)
        .line_height(px((size * 1.1).round()))
}
pub fn caption(t: impl Into<SharedString>) -> Div {
    text(t, LABEL_SIZE, MUTED)
}
pub fn heading(t: impl Into<SharedString>) -> Div {
    display(t, 20., TEXT)
}

fn base_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    text(label, BODY_SIZE, SOFT)
        .id(id)
        .flex_none()
        .px(px(12.))
        .py(px(5.))
        .rounded(px(5.))
        .cursor_pointer()
}
/// Quiet secondary action.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id, label)
        .border_1()
        .border_color(rgb(LINE))
        .hover(|s| s.bg(rgb(HOVER)).text_color(rgb(TEXT)))
        .active(|s| s.bg(rgb(SUNK)))
}
/// Action that is shown but cannot run right now.
pub fn disabled(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id, label)
        .border_1()
        .border_color(rgb(LINE))
        .text_color(rgb(0x5c5f55))
        .cursor_not_allowed()
}
/// The one thing to do next.
pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    base_button(id, label)
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(SUNK))
        .bg(rgb(STAGED))
        .border_1()
        .border_color(rgb(STAGED))
        .hover(|s| s.bg(rgb(0x86b8db)))
        .active(|s| s.bg(rgb(0x5590b8)))
}
/// Text-only toggle, underlined when active.
pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    text(label, LABEL_SIZE, if active { TEXT } else { MUTED })
        .id(id)
        .flex_none()
        .py(px(2.))
        .border_b_2()
        .border_color(if active { rgb(TEXT) } else { rgba(0) })
        .cursor_pointer()
        .hover(|s| s.text_color(rgb(TEXT)))
}

pub fn star_rating(n: u8) -> impl IntoElement {
    let points = [
        (0., -6.),
        (1.8, -2.),
        (6., -1.8),
        (2.8, 1.1),
        (3.7, 5.3),
        (0., 3.1),
        (-3.7, 5.3),
        (-2.8, 1.1),
        (-6., -1.8),
        (-1.8, -2.),
    ];
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for star in 0..3 {
                let x = bounds.left() + px(7. + 16. * f32::from(star));
                let y = bounds.top() + px(7.);
                let mut path = if star < n {
                    PathBuilder::fill()
                } else {
                    PathBuilder::stroke(px(1.))
                };
                path.move_to(point(x + px(points[0].0), y + px(points[0].1)));
                for &(dx, dy) in &points[1..] {
                    path.line_to(point(x + px(dx), y + px(dy)));
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(if star < n { WORKING } else { MUTED }));
                }
            }
        },
    )
    .w(px(46.))
    .h(px(14.))
}
