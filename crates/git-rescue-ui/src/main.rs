#[cfg(not(target_arch = "wasm32"))]
fn main() {
    gpui_platform::application().run(git_rescue_ui::open_game);
}

#[cfg(target_arch = "wasm32")]
fn main() {}
