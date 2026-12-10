//! Frontend macOS: AppKit + CoreGraphics + CoreText + Carbon qua FFI (không crate ngoài).

mod app;
mod draw;
mod ffi;
mod sys;

pub fn main() {
    app::run();
}
