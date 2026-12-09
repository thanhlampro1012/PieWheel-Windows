//! Kênh IPC một chiều PieWheel → Dynamic-Island-Windows qua `WM_COPYDATA`.
//!
//! Giao thức (v1):
//! - Cửa sổ nhận: class `DynamicRustNativeIsland`.
//! - `COPYDATASTRUCT.dwData` = [`MAGIC`] (`"PWHE"`), `lpData` = JSON UTF-8 (không có `\0` cuối):
//!   `{"v":1,"app":"PieWheel","kind":"info"|"error","title":"…","body":"…"}`.
//! - Island xử lý xong trả về `1` (TRUE). Trả `0` / không có Island → PieWheel tự hiện
//!   balloon ở khay hệ thống như cũ.
//!
//! Chiều ngược lại: PieWheel đọc `accent_color` trong `%APPDATA%\DynamicRust\config.json`
//! để dùng chung màu nhấn với Island (tự cập nhật khi file đổi).

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_COPYDATA,
};

pub const MAGIC: usize = 0x5057_4845; // "PWHE"
const TIMEOUT_MS: u32 = 300;

#[derive(Serialize)]
struct Payload<'a> {
    v: u8,
    app: &'a str,
    kind: &'a str,
    title: &'a str,
    body: &'a str,
}

pub fn payload(title: &str, body: &str, error: bool) -> String {
    serde_json::to_string(&Payload {
        v: 1,
        app: "PieWheel",
        kind: if error { "error" } else { "info" },
        title,
        body,
    })
    .unwrap_or_default()
}

/// Gửi thông báo lên Island HUD. `true` = Island đã nhận và hiển thị.
pub fn send(from: HWND, title: &str, body: &str, error: bool) -> bool {
    unsafe {
        let Ok(island) = FindWindowW(w!("DynamicRustNativeIsland"), PCWSTR::null()) else {
            return false;
        };
        if island.0.is_null() {
            return false;
        }
        let json = payload(title, body, error);
        let cds = COPYDATASTRUCT {
            dwData: MAGIC,
            cbData: json.len() as u32,
            lpData: json.as_ptr() as *mut _,
        };
        let mut result = 0usize;
        let ok = SendMessageTimeoutW(
            island,
            WM_COPYDATA,
            WPARAM(from.0 as usize),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            TIMEOUT_MS,
            Some(&mut result),
        );
        ok.0 != 0 && result == 1
    }
}

/// Người dùng cho phép gửi sang Island (`island_hud` trong config).
pub static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sự kiện chỉ dành cho Island HUD (vd "Đã ghim ảnh", "OCR 5 dòng"): không có Island thì bỏ qua,
/// không hiện balloon (người dùng đã thấy kết quả trên màn hình rồi).
pub fn event(title: &str, body: &str) {
    if !ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let main = crate::actions::main_hwnd();
    if main != 0 {
        send(HWND(main as *mut _), title, body, false);
    }
}

pub fn island_config_path() -> std::path::PathBuf {
    std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join("DynamicRust")
        .join("config.json")
}

/// Lấy `accent_color` từ JSON cấu hình của Island.
pub fn accent_from_config(json: &str) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    crate::theme::parse_hex(v.get("accent_color")?.as_str()?)
}

/// Đồng bộ màu nhấn theo Island (chỉ đọc lại khi file cấu hình của Island thay đổi).
/// Trả `true` nếu màu accent vừa đổi.
pub fn sync_theme() -> bool {
    use std::sync::Mutex;
    static SEEN: Mutex<Option<std::time::SystemTime>> = Mutex::new(None);
    let path = island_config_path();
    let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(mut seen) = SEEN.lock() else {
        return false;
    };
    if *seen == Some(mtime) {
        return false;
    }
    *seen = Some(mtime);
    if let Some(rgb) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| accent_from_config(&s))
    {
        let changed = crate::theme::accent_rgb() != rgb;
        crate::theme::set_accent(rgb);
        return changed;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_island_accent() {
        assert_eq!(
            accent_from_config(r##"{"accent_color":"#ff7b72","font_scale":1.0}"##),
            Some(0xff7b72)
        );
        assert_eq!(accent_from_config(r#"{"accent_color":"red"}"#), None);
        assert_eq!(accent_from_config("{}"), None);
        assert_eq!(accent_from_config("oops"), None);
    }

    #[test]
    fn payload_is_json() {
        let p = payload("Nộp bài", "Đã nộp \"Lab3\"", false);
        let v: serde_json::Value = serde_json::from_str(&p).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["app"], "PieWheel");
        assert_eq!(v["kind"], "info");
        assert_eq!(v["body"], "Đã nộp \"Lab3\"");
        assert!(payload("a", "b", true).contains("\"error\""));
    }

    #[test]
    fn magic_spells_pwhe() {
        assert_eq!(&(MAGIC as u32).to_be_bytes(), b"PWHE");
    }
}
