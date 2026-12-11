use crate::{app::Game, theme::*};
use gpui::{prelude::*, *};

const GRIP: Pixels = px(8.);
const KEY_STEP: Pixels = px(24.);
pub(crate) const TERMINAL_MAX_FRACTION: f32 = 0.65;

#[derive(Clone, Copy)]
pub(crate) enum Split {
    Terminal,
    Hints,
}

impl Split {
    fn default_size(self) -> Pixels {
        match self {
            Self::Terminal => px(280.),
            Self::Hints => px(320.),
        }
    }

    fn clamp(self, requested: Pixels, body: Size<Pixels>) -> Pixels {
        let (min, max) = match self {
            Self::Terminal => (px(195.), body.height * TERMINAL_MAX_FRACTION),
            Self::Hints => (px(250.), (body.width - GRIP - px(540.)).min(px(560.))),
        };
        let max = max.max(px(0.));
        requested.clamp(min.min(max), max)
    }

    fn size_at(self, body: Bounds<Pixels>, pointer: Point<Pixels>) -> Pixels {
        match self {
            Self::Terminal => body.bottom() - pointer.y - GRIP / 2.,
            Self::Hints => body.right() - pointer.x - GRIP / 2.,
        }
    }
}

pub(crate) struct Panels {
    pub hints_open: bool,
    pub terminal_height: Pixels,
    hints_width: Pixels,
    body: ScrollHandle,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            hints_open: false,
            terminal_height: Split::Terminal.default_size(),
            hints_width: Split::Hints.default_size(),
            body: ScrollHandle::new(),
        }
    }
}

impl Panels {
    pub(crate) fn hints_width(&self, viewport: Size<Pixels>) -> Pixels {
        Split::Hints.clamp(self.hints_width, viewport)
    }

    fn resize(&mut self, split: Split, requested: Pixels, body: Size<Pixels>) {
        match split {
            Split::Terminal => self.terminal_height = split.clamp(requested, body),
            Split::Hints => self.hints_width = split.clamp(requested, body),
        }
    }

    fn reset(&mut self, split: Split) {
        match split {
            Split::Terminal => self.terminal_height = split.default_size(),
            Split::Hints => self.hints_width = split.default_size(),
        }
    }
}

pub(crate) fn resizable_body(panels: &Panels, cx: &mut Context<Game>) -> Stateful<Div> {
    row()
        .id("desktop-panels")
        .items_stretch()
        .flex_1()
        .min_h_0()
        .track_scroll(&panels.body)
        .on_drag_move(cx.listener(|game, event: &DragMoveEvent<Split>, _, cx| {
            let split = *event.drag(cx);
            let requested = split.size_at(event.bounds, event.event.position);
            game.panels.resize(split, requested, event.bounds.size);
            cx.notify();
        }))
}

pub(crate) fn divider(split: Split, cx: &mut Context<Game>) -> Stateful<Div> {
    let (id, label, orientation) = match split {
        Split::Terminal => (
            "terminal-divider",
            "Resize terminal height",
            Orientation::Horizontal,
        ),
        Split::Hints => ("hints-divider", "Resize hints width", Orientation::Vertical),
    };
    let vertical = matches!(split, Split::Hints);
    let grip = row()
        .when(vertical, |p| p.flex_col())
        .gap(px(3.))
        .children((0..3).map(|_| {
            div()
                .w(px(if vertical { 2. } else { 6. }))
                .h(px(if vertical { 6. } else { 2. }))
                .bg(rgb(MUTED))
                .group_hover("panel-divider", |s| s.bg(rgb(BRASS)))
        }));
    row()
        .id(id)
        .group("panel-divider")
        .flex_none()
        .justify_center()
        .bg(rgb(BG))
        .border_color(rgb(LINE))
        .when(!vertical, |p| {
            p.h(GRIP).w_full().border_t_1().cursor_row_resize()
        })
        .when(vertical, |p| {
            p.w(GRIP).h_full().border_l_1().cursor_col_resize()
        })
        .child(grip)
        .hover(|s| s.bg(rgb(HOVER)))
        .focusable()
        .focus(|s| s.bg(rgb(HOVER)).border_color(rgb(STAGED)))
        .role(Role::Splitter)
        .aria_label(label)
        .aria_orientation(orientation)
        .aria_description(
            "Drag or use the arrow keys to resize. Double-click or press Enter to reset.",
        )
        .on_drag(split, |_, _, _, cx| cx.new(|_| Empty))
        .on_click(cx.listener(move |game, event: &ClickEvent, _, cx| {
            if event.click_count() == 2 || matches!(event, ClickEvent::Keyboard(_)) {
                game.panels.reset(split);
                cx.notify();
            }
        }))
        .on_key_down(cx.listener(move |game, event: &KeyDownEvent, _, cx| {
            let delta = match (split, event.keystroke.key.as_str()) {
                (Split::Terminal, "up") | (Split::Hints, "left") => KEY_STEP,
                (Split::Terminal, "down") | (Split::Hints, "right") => -KEY_STEP,
                _ => return,
            };
            let body = game.panels.body.bounds().size;
            let current = match split {
                Split::Terminal => game.panels.terminal_height,
                Split::Hints => game.panels.hints_width,
            };
            game.panels
                .resize(split, split.clamp(current, body) + delta, body);
            cx.stop_propagation();
            cx.notify();
        }))
}

#[cfg(test)]
mod tests {
    use super::Split;
    use gpui::{px, size};

    #[test]
    fn drag_sizes_keep_the_workspace_visible() {
        let body = size(px(985.), px(500.));
        assert_eq!(Split::Hints.clamp(px(800.), body), px(437.));
        assert_eq!(Split::Hints.clamp(px(20.), body), px(250.));
        assert_eq!(Split::Terminal.clamp(px(800.), body), px(325.));
        assert_eq!(Split::Terminal.clamp(px(20.), body), px(195.));
    }

    #[test]
    fn short_windows_can_shrink_below_the_normal_terminal_minimum() {
        let body = size(px(985.), px(200.));
        assert_eq!(Split::Terminal.clamp(px(280.), body), px(130.));
    }
}
