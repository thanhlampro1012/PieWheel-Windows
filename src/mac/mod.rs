//! Frontend macOS: AppKit + CoreGraphics + CoreText + Carbon qua FFI (không crate ngoài).

pub(crate) mod app;
mod draw;
mod e2e;
mod ffi;
mod hud;
mod settings;
mod sys;

pub fn main() {
    app::run();
}
