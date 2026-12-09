//! Kênh IPC một chiều PieWheel → Dynamic-Island-Windows qua `WM_COPYDATA`.
//!
//! Giao thức (v1):
//! - Cửa sổ nhận: class `DynamicRustNativeIsland`.
//! - `COPYDATASTRUCT.dwData` = [`MAGIC`] (`"PWHE"`), `lpData` = JSON UTF-8 (không có `\0` cuối):
//!   `{"v":1,"app":"PieWheel","kind":"info"|"error","title":"…","body":"…"}`.
//! - Island xử lý xong trả về `1` (TRUE). Trả `0` / không có Island → PieWheel tự hiện
//!   balloon ở khay hệ thống như cũ.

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

#[cfg(test)]
mod tests {
    use super::*;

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
