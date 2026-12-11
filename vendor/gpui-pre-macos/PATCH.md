# Stable Rust patch

Source: `gpui-pre-macos` 0.3.14, an Apache-2.0 publication of Zed GPUI at `f126950`.

Git Rescue modifies `src/window.rs`. It replaces three unstable calls to `Option::map_or_default` with equivalent stable calls to `Option::map_or_else`. Remove the Cargo patch when a compatible GPUI release builds on stable Rust.
