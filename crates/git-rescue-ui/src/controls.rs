use crate::app::{Game, is_wide};
use git_game_core::levels::{MISSIONS, Mission};
use gpui::*;

pub(crate) const HINTS_KEY: &str = "Alt+H";
pub(crate) const MISSIONS_KEY: &str = "Alt+M";
pub(crate) const RESET_KEY: &str = "Alt+R";

pub(crate) struct Controls {
    previous: Option<FocusHandle>,
    previous_scroll: Option<Point<Pixels>>,
    pub missions: FocusHandle,
    pub unlock: FocusHandle,
    pub reset: FocusHandle,
    pub cancel: FocusHandle,
    pub hints: [FocusHandle; 3],
    pub mission: Mission,
    pub menu_scroll: ScrollHandle,
    pub mission_rows: [ScrollHandle; MISSIONS.len()],
}

impl Controls {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            previous: None,
            previous_scroll: None,
            missions: cx.focus_handle(),
            unlock: cx.focus_handle(),
            reset: cx.focus_handle(),
            cancel: cx.focus_handle(),
            hints: std::array::from_fn(|_| cx.focus_handle()),
            mission: Mission::Secrets,
            menu_scroll: ScrollHandle::new(),
            mission_rows: std::array::from_fn(|_| ScrollHandle::new()),
        }
    }

    fn focused_hint(&self, window: &Window) -> Option<usize> {
        self.hints
            .iter()
            .position(|handle| handle.is_focused(window))
    }

    fn save_focus(&mut self, scroll: &ScrollHandle, window: &Window, cx: &App) {
        if self.focused_hint(window).is_none()
            && [&self.missions, &self.unlock, &self.reset, &self.cancel]
                .into_iter()
                .all(|handle| !handle.is_focused(window))
        {
            self.previous = window.focused(cx);
            self.previous_scroll = Some(scroll.offset());
        }
    }

    fn show_mission_row(&self) {
        let item = self.mission_rows[self.mission.index()].bounds();
        let viewport = self.menu_scroll.bounds();
        let delta = if item.bottom() > viewport.bottom() {
            viewport.bottom() - item.bottom()
        } else if item.top() < viewport.top() {
            viewport.top() - item.top()
        } else {
            return;
        };
        let offset = self.menu_scroll.offset();
        self.menu_scroll
            .set_offset(point(offset.x, offset.y + delta));
    }
}

fn restore_focus(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    if let Some(offset) = game.controls.previous_scroll.take() {
        game.mobile_scroll.set_offset(offset);
    }
    if let Some(previous) = game.controls.previous.take() {
        previous.focus(window, cx);
    } else {
        game.input.focus_handle(cx).focus(window, cx);
    }
    cx.notify();
}

pub(crate) fn toggle_hints(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    let wide = is_wide(window.viewport_size());
    if wide && game.panels.hints_open {
        game.panels.hints_open = false;
        if game.controls.focused_hint(window).is_some() {
            restore_focus(game, window, cx);
        }
    } else {
        game.controls.save_focus(&game.mobile_scroll, window, cx);
        game.mission_menu = false;
        game.confirm_reset = false;
        if wide {
            game.panels.hints_open = true;
        }
        game.hint_scroll.set_offset(Point::default());
        game.reveal_hints(window);
        game.controls.hints[0].focus(window, cx);
    }
    cx.notify();
}

pub(crate) fn toggle_missions(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    if game.mission_menu {
        game.mission_menu = false;
        restore_focus(game, window, cx);
    } else {
        game.controls.save_focus(&game.mobile_scroll, window, cx);
        game.mission_menu = true;
        game.confirm_reset = false;
        game.controls.mission = game.session.mission();
        game.controls.menu_scroll.set_offset(Point::default());
        game.controls.missions.focus(window, cx);
        cx.notify();
    }
}

pub(crate) fn choose_mission(
    game: &mut Game,
    mission: Mission,
    window: &mut Window,
    cx: &mut Context<Game>,
) {
    if mission != game.session.mission() {
        game.controls.previous = None;
        game.controls.previous_scroll = None;
        game.select(mission, window, cx);
    } else {
        game.mission_menu = false;
        restore_focus(game, window, cx);
    }
}

pub(crate) fn open_reset(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    game.controls.save_focus(&game.mobile_scroll, window, cx);
    game.confirm_reset = true;
    game.mission_menu = false;
    game.controls.cancel.focus(window, cx);
    cx.notify();
}

pub(crate) fn cancel_reset(game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
    game.confirm_reset = false;
    restore_focus(game, window, cx);
}

fn alt_key(key: &str, apple: bool) -> &str {
    // Browser key events may report the Option-composed character instead of the letter.
    match (apple, key) {
        (true, "˙") => "h",
        (true, "µ" | "μ") => "m",
        (true, "®") => "r",
        _ => key,
    }
}

pub(crate) enum Shortcut {
    Hints,
    Missions,
    Reset,
}

impl Shortcut {
    pub(crate) fn from_key(stroke: &Keystroke, cx: &App) -> Option<Self> {
        let mods = &stroke.modifiers;
        if !mods.alt || mods.platform || mods.control || mods.shift {
            return None;
        }
        let apple = matches!(
            cx.platform_info().os,
            OperatingSystem::Mac | OperatingSystem::Ios
        );
        match alt_key(&stroke.key, apple) {
            "h" => Some(Self::Hints),
            "m" => Some(Self::Missions),
            "r" => Some(Self::Reset),
            _ => None,
        }
    }

    pub(crate) fn invoke(self, game: &mut Game, window: &mut Window, cx: &mut Context<Game>) {
        match self {
            Self::Hints => toggle_hints(game, window, cx),
            Self::Missions => toggle_missions(game, window, cx),
            Self::Reset => open_reset(game, window, cx),
        }
    }
}

pub(crate) fn on_key(
    game: &mut Game,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<Game>,
) -> bool {
    let stroke = &event.keystroke;
    let key = stroke.key.as_str();
    let mods = &stroke.modifiers;
    if let Some(shortcut) = Shortcut::from_key(stroke, cx) {
        if !event.is_held {
            shortcut.invoke(game, window, cx);
        }
    } else if mods.alt || mods.control || mods.platform {
        return false;
    } else if game.confirm_reset
        && (game.controls.cancel.is_focused(window) || game.controls.reset.is_focused(window))
    {
        match key {
            "escape" => cancel_reset(game, window, cx),
            "tab" | "left" | "right" => {
                let other = if game.controls.cancel.is_focused(window) {
                    &game.controls.reset
                } else {
                    &game.controls.cancel
                };
                other.focus(window, cx);
            }
            _ => return false,
        }
    } else if game.mission_menu
        && (game.controls.missions.is_focused(window) || game.controls.unlock.is_focused(window))
    {
        match key {
            "escape" => toggle_missions(game, window, cx),
            "tab" => {
                let other = if game.controls.missions.is_focused(window) {
                    &game.controls.unlock
                } else {
                    &game.controls.missions
                };
                other.focus(window, cx);
                if game.controls.missions.is_focused(window) {
                    game.controls.show_mission_row();
                }
            }
            "up" | "down" if game.controls.missions.is_focused(window) => {
                let current = game.controls.mission.index();
                let next = if key == "up" {
                    MISSIONS[..current]
                        .iter()
                        .rev()
                        .copied()
                        .find(|&mission| game.campaign.unlocked(mission))
                } else {
                    MISSIONS[current + 1..]
                        .iter()
                        .copied()
                        .find(|&mission| game.campaign.unlocked(mission))
                };
                if let Some(next) = next {
                    game.controls.mission = next;
                    game.controls.show_mission_row();
                    cx.notify();
                }
            }
            "enter" if game.controls.missions.is_focused(window) => {
                choose_mission(game, game.controls.mission, window, cx)
            }
            _ => return false,
        }
    } else if let Some(index) = game.controls.focused_hint(window) {
        match key {
            "escape" => {
                if is_wide(window.viewport_size()) {
                    toggle_hints(game, window, cx);
                } else {
                    restore_focus(game, window, cx);
                }
            }
            "tab" | "left" | "right" => {
                let n = game.controls.hints.len();
                let reverse = key == "left" || (key == "tab" && mods.shift);
                let next = if reverse {
                    (index + n - 1) % n
                } else {
                    (index + 1) % n
                };
                game.controls.hints[next].focus(window, cx);
            }
            _ => return false,
        }
    } else {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::alt_key;

    #[test]
    fn option_shortcuts_accept_browser_composed_letters_on_apple_platforms() {
        assert_eq!(alt_key("˙", true), "h");
        assert_eq!(alt_key("µ", true), "m");
        assert_eq!(alt_key("®", true), "r");
        assert_eq!(alt_key("®", false), "®");
    }
}
