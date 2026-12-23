//! PieWheel — Radial menu bung tại con trỏ chuột (Giữ → Hất → Thả).
//! Lõi logic dùng chung; frontend riêng cho Windows (`win_app`) và macOS (`mac`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Clippy 1.100 trên toolchain GNU báo nhầm `thread_local!` đã có `const { … }` (macro bung
// khác MSVC). CI (MSVC) vẫn kiểm tra lint này bình thường.
#![cfg_attr(target_env = "gnu", allow(clippy::missing_const_for_thread_local))]
// Frontend macOS chỉ dùng một phần lõi (Studio / Island / nộp bài là tính năng riêng Windows).
#![cfg_attr(not(windows), allow(dead_code))]

// ---- Lõi dùng chung (không gọi API hệ điều hành) ----
mod caps;
mod config;
mod context;
mod geometry;
mod keys;
mod layout;
#[cfg(any(test, target_os = "macos"))]
mod macplan;
mod presets;
mod profiles;
mod qr;
mod spring;
mod submit;
mod submit_pro;
mod subs;
mod table;
mod textops;
mod theme;
mod tutorial;
mod zipstore;

/// Chỉ kiểm tra URL ban đầu. GitHub có thể chuyển hướng tới CDN khi tải.
fn is_release_url(url: &str, repo: &str) -> bool {
    let prefix = format!("https://github.com/{repo}/releases/download/");
    url.strip_prefix(&prefix).is_some_and(|tail| {
        !tail.is_empty()
            && !tail.contains('\\')
            && !tail.chars().any(char::is_control)
            && !tail.split('/').any(|part| matches!(part, "." | ".."))
    })
}

// ---- Frontend Windows ----
#[cfg(windows)]
mod actions;
#[cfg(windows)]
mod appicon;
#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod card;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod crashlog;
#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod island;
#[cfg(windows)]
mod ocr;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod pie;
#[cfg(windows)]
mod pin;
#[cfg(windows)]
mod renderer;
#[cfg(windows)]
mod studio;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod usage;
#[cfg(windows)]
mod win_app;
#[cfg(windows)]
mod window_ops;
#[cfg(windows)]
pub(crate) use win_app::{accent_refresh, reload_config, schedule_idle_trim};

// ---- Frontend macOS ----
#[cfg(target_os = "macos")]
mod mac;

use std::io::Write as _;

/// Ghi 1 dòng vào `piewheel.log` trong thư mục dữ liệu app (giới hạn 256 KB).
pub(crate) fn log_line(msg: &str) {
    let dir = config::app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("piewheel.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 262_144)
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}

fn main() {
    #[cfg(windows)]
    win_app::main();
    #[cfg(target_os = "macos")]
    mac::main();
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        eprintln!("PieWheel chỉ hỗ trợ Windows và macOS.");
        std::process::exit(1);
    }
}
