mod app;
mod cli_pane;
mod controls;
mod copilot_pane;
mod goals;
mod graph_pane;
mod guide;
mod panels;
mod text_input;
mod theme;

use gpui::{
    App, Bounds, Focusable, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use std::borrow::Cow;

pub fn open_game(cx: &mut App) {
    let fonts: &[&'static [u8]] = &[
        include_bytes!("../assets/BarlowSemiCondensed-Bold.ttf"),
        include_bytes!("../assets/IBMPlexSans.ttf"),
        include_bytes!("../assets/IBMPlexMono-Regular.ttf"),
    ];
    cx.text_system()
        .add_fonts(fonts.iter().copied().map(Cow::Borrowed).collect())
        .expect("Load Git Rescue fonts");
    text_input::TextInput::bind(cx);
    cli_pane::bind(cx);
    let bounds = Bounds::centered(None, size(px(1260.), px(792.)), cx);
    cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Git Rescue".into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(410.), px(520.))),
            ..Default::default()
        },
        |window, cx| {
            let game = cx.new(app::Game::new);
            game.read(cx)
                .input
                .read(cx)
                .focus_handle(cx)
                .focus(window, cx);
            game
        },
    )
    .expect("Open Git Rescue window");
    #[cfg(not(target_arch = "wasm32"))]
    {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn launch_web(webgl2: bool) {
    use std::rc::Rc;
    gpui_web::init_logging();
    let platform = if webgl2 {
        gpui_web::WebPlatform::new_with_backend(false, gpui_web::WebBackendPreference::WebGl)
    } else {
        gpui_web::WebPlatform::new(false)
    };
    gpui::Application::with_platform(Rc::new(platform)).run(open_game);
}
