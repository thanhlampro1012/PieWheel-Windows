//! Kênh IPC một chiều PieWheel → Dynamic-Island-Windows qua `WM_COPYDATA`.
//!
//! Giao thức (v1):
//! - Cửa sổ nhận: class `DynamicRustNativeIsland`.
//! - `COPYDATASTRUCT.dwData` = [`MAGIC`] (`"PWHE"`), `lpData` = JSON UTF-8 (không có `\0` cuối):
//!   `{"v":1,"app":"PieWheel","kind":"info"|"error","title":"…","body":"…"}`, hoặc
//!   `{"v":1,"app":"PieWheel","kind":"clip_quiet","ms":2000}` = nhờ Island bỏ qua clipboard
//!   trong `ms` (PieWheel đang copy/dán tạm, không để rác lịch sử Clip / Mini Preview).
//! - Chiều Island → PieWheel: `{"v":1,"app":"DynamicIsland","kind":"snaplens"}` gửi tới cửa sổ
//!   `PieWheelOverlay` = nút *Chụp vùng* của Island mở SnapLens (xem [`parse_request`]).
//! - `{"v":1,"app":"PieWheel","kind":"quick_capture"|"mic_mute"}` = mở Ghi chú nhanh / tắt mic
//!   của Island từ vòng phụ (Island không dùng phím tắt toàn máy nào).
//! - `document_search` mở ô tìm tài liệu, `body` chứa truy vấn ban đầu (có thể để trống).
//! - Island xử lý xong trả về `1` (TRUE). Trả `0` / không có Island → PieWheel tự hiện
//!   balloon ở khay hệ thống như cũ.
//!
//! Chiều ngược lại: PieWheel đọc `accentColor` + `fontFamily/fontScale/fontWeight` trong `%APPDATA%\DynamicRust\config.json`
//! để dùng chung màu nhấn và font với Island (tự cập nhật khi file đổi).

use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, SendMessageTimeoutW,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_COPYDATA,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    ms: Option<u32>,
}

pub fn payload(title: &str, body: &str, error: bool) -> String {
    serde_json::to_string(&Payload {
        v: 1,
        app: "PieWheel",
        kind: if error { "error" } else { "info" },
        title,
        body,
        ms: None,
    })
    .unwrap_or_default()
}

pub fn quiet_payload(ms: u32) -> String {
    serde_json::to_string(&Payload {
        v: 1,
        app: "PieWheel",
        kind: "clip_quiet",
        title: "",
        body: "",
        ms: Some(ms),
    })
    .unwrap_or_default()
}

/// Lệnh PieWheel nhờ Island làm (chip trên vòng phụ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    DocumentSearch(&'a str),
    /// Ô Ghi chú nhanh & Hẹn giờ.
    QuickCapture,
    /// Tắt / bật micro toàn máy.
    MicMute,
}

pub fn command_payload(c: Command) -> String {
    if let Command::DocumentSearch(text) = c {
        let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut chars = normalized.chars();
        let query: String = chars.by_ref().take(160).collect();
        return serde_json::json!({"v":1,"app":"PieWheel","kind":"document_search","body":query,"truncated":chars.next().is_some()}).to_string();
    }
    serde_json::to_string(&Payload {
        v: 1,
        app: "PieWheel",
        kind: match c {
            Command::QuickCapture => "quick_capture",
            Command::MicMute => "mic_mute",
            Command::DocumentSearch(_) => "document_search",
        },
        title: "",
        body: match c {
            Command::DocumentSearch(query) => query,
            _ => "",
        },
        ms: None,
    })
    .unwrap_or_default()
}

pub fn prewarm(from: HWND) -> bool {
    send_json(from, r#"{"v":1,"app":"PieWheel","kind":"prewarm"}"#)
}
fn find_island() -> Option<HWND> {
    let h = unsafe { FindWindowW(w!("DynamicRustNativeIsland"), PCWSTR::null()) }.ok()?;
    (!h.0.is_null()).then_some(h)
}

/// Island có đang chạy không (để hiện chip Island trên vòng phụ).
pub fn running() -> bool {
    find_island().is_some()
}

/// Gửi lệnh sang Island. Cho Island quyền lên foreground (ô Ghi chú cần nhận phím).
pub fn command(from: HWND, c: Command) -> bool {
    if let Some(island) = find_island() {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(island, Some(&mut pid));
            if pid != 0 {
                let _ = AllowSetForegroundWindow(pid);
            }
        }
    }
    send_json(from, &command_payload(c))
}

/// Yêu cầu từ Island gửi sang PieWheel.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Nút *Chụp vùng* trên Island → mở SnapLens.
    SnapLens,
}

pub fn parse_request(bytes: &[u8]) -> Option<Request> {
    if bytes.len() > 4096 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if v.get("v")?.as_u64()? != 1 {
        return None;
    }
    match v.get("kind")?.as_str()? {
        "snaplens" => Some(Request::SnapLens),
        _ => None,
    }
}

/// Nhờ Island bỏ qua thay đổi clipboard trong `ms` tới (Text Tools copy/dán tạm).
pub fn clip_quiet(ms: u32) {
    let main = crate::actions::main_hwnd();
    if main != 0 {
        send_json(HWND(main as *mut _), &quiet_payload(ms));
    }
}

/// Gửi thông báo lên Island HUD. `true` = Island đã nhận và hiển thị.
pub fn send(from: HWND, title: &str, body: &str, error: bool) -> bool {
    send_json(from, &payload(title, body, error))
}

fn send_json(from: HWND, json: &str) -> bool {
    let Some(island) = find_island() else {
        return false;
    };
    unsafe {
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

/// Lấy giá trị theo khoá camelCase (Island hiện tại) hoặc snake_case (bản cũ).
fn key<'a>(v: &'a serde_json::Value, camel: &str, snake: &str) -> Option<&'a serde_json::Value> {
    v.get(camel).or_else(|| v.get(snake))
}

/// Lấy `accentColor` từ JSON cấu hình của Island.
fn accent_from_value(v: &serde_json::Value) -> Option<u32> {
    crate::theme::parse_hex(key(v, "accentColor", "accent_color")?.as_str()?)
}

/// Lấy `fontFamily` / `fontScale` / `fontWeight` từ JSON cấu hình của Island.
fn font_from_value(v: &serde_json::Value) -> Option<crate::theme::UiFont> {
    let family = key(v, "fontFamily", "font_family")?.as_str()?;
    let scale = key(v, "fontScale", "font_scale")
        .and_then(|x| x.as_f64())
        .unwrap_or(1.0) as f32;
    let weight = key(v, "fontWeight", "font_weight")
        .and_then(|x| x.as_u64())
        .unwrap_or(500)
        .min(1000) as u16;
    Some(crate::theme::UiFont::new(family, scale, weight))
}

/// Đồng bộ màu nhấn + font theo Island (chỉ đọc lại khi file cấu hình của Island thay đổi).
/// Trả `true` nếu có gì vừa đổi (cần vẽ lại icon tray / tạo lại renderer).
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
    let Some(value) = read_theme(&mut seen, mtime, || std::fs::read_to_string(&path)) else {
        return false;
    };
    let reduce = key(&value, "reduceMotion", "reduce_motion")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    REDUCE_MOTION.store(reduce, std::sync::atomic::Ordering::Relaxed);
    let mut changed = crate::theme::set_glass(
        key(&value, "glassPreset", "glass_preset")
            .and_then(|v| v.as_str())
            .unwrap_or_default(),
    );
    if let Some(rgb) = accent_from_value(&value) {
        changed |= crate::theme::set_accent(rgb);
    }
    if let Some(font) = font_from_value(&value) {
        changed |= crate::theme::set_ui_font(font);
    }
    changed
}

fn read_theme(
    seen: &mut Option<std::time::SystemTime>,
    mtime: std::time::SystemTime,
    read: impl FnOnce() -> std::io::Result<String>,
) -> Option<serde_json::Value> {
    if *seen == Some(mtime) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(&read().ok()?).ok()?;
    if !value.is_object() {
        return None;
    }
    // Retry on the next open if the file was locked or only partly written.
    *seen = Some(mtime);
    Some(value)
}

static REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn reduce_motion() -> bool {
    REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accent_from_config(json: &str) -> Option<u32> {
        accent_from_value(&serde_json::from_str(json).ok()?)
    }

    fn font_from_config(json: &str) -> Option<crate::theme::UiFont> {
        font_from_value(&serde_json::from_str(json).ok()?)
    }

    #[test]
    fn retries_locked_and_partial_theme_at_same_timestamp() {
        let time = std::time::SystemTime::now();
        let mut seen = None;
        assert!(read_theme(&mut seen, time, || Err(
            std::io::ErrorKind::PermissionDenied.into()
        ))
        .is_none());
        for bad in ["{", "null", "[]"] {
            assert!(read_theme(&mut seen, time, || Ok(bad.into())).is_none());
            assert!(seen.is_none());
        }
        let theme = read_theme(&mut seen, time, || {
            Ok(r##"{"accentColor":"#abcdef","fontFamily":"Inter"}"##.into())
        })
        .unwrap();
        assert_eq!(accent_from_value(&theme), Some(0xabcdef));
        assert_eq!(font_from_value(&theme).unwrap().family, "Inter");
        assert!(read_theme(&mut seen, time, || panic!("unexpected reread")).is_none());
    }

    #[test]
    fn bounds_ocr_query_after_normalizing_whitespace() {
        let text = format!("   a\n  {}", "đ".repeat(160));
        let v: serde_json::Value =
            serde_json::from_str(&command_payload(Command::DocumentSearch(&text))).unwrap();
        assert_eq!(v["truncated"], true);
        assert_eq!(v["body"], format!("a {}", "đ".repeat(158)));
    }

    #[test]
    fn command_payload_kinds() {
        for (c, k) in [
            (Command::QuickCapture, "quick_capture"),
            (Command::MicMute, "mic_mute"),
            (Command::DocumentSearch("cơ sở dữ liệu"), "document_search"),
        ] {
            let v: serde_json::Value = serde_json::from_str(&command_payload(c)).unwrap();
            assert_eq!(v["v"], 1);
            assert_eq!(v["kind"], k);
            if let Command::DocumentSearch(query) = c {
                assert_eq!(v["body"], query);
            }
        }
    }

    #[test]
    fn reads_island_accent() {
        assert_eq!(
            accent_from_config(r##"{"accent_color":"#ff7b72","font_scale":1.0}"##),
            Some(0xff7b72)
        );
        assert_eq!(accent_from_config(r#"{"accent_color":"red"}"#), None);
        assert_eq!(accent_from_config("{}"), None);
        assert_eq!(accent_from_config("oops"), None);
        // Island hiện tại lưu camelCase.
        assert_eq!(
            accent_from_config(r##"{"accentColor":"#38bdf8"}"##),
            Some(0x38bdf8)
        );
    }

    #[test]
    fn reads_island_font() {
        let f = font_from_config(
            r#"{"fontFamily":"Inter","fontScale":1.35,"fontWeight":700,"fontSharpness":"crisp"}"#,
        )
        .unwrap();
        assert_eq!(f.family, "Inter");
        assert_eq!(f.scale, 1.2);
        assert_eq!(f.label_weight(), 800);
        let f = font_from_config(r#"{"font_family":"  ","font_weight":100}"#).unwrap();
        assert_eq!(f, crate::theme::UiFont::new("", 1.0, 400));
        assert_eq!(f.family, "Segoe UI Variable Text");
        assert_eq!(f.sub_weight(), 300);
        assert!(font_from_config(r##"{"accentColor":"#fff000"}"##).is_none());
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
        assert!(!payload("a", "b", true).contains("ms"));
        let q: serde_json::Value = serde_json::from_str(&quiet_payload(2000)).unwrap();
        assert_eq!(q["kind"], "clip_quiet");
        assert_eq!(q["ms"], 2000);
    }

    #[test]
    fn parses_island_requests() {
        assert_eq!(
            parse_request(br#"{"v":1,"app":"DynamicIsland","kind":"snaplens"}"#),
            Some(Request::SnapLens)
        );
        assert_eq!(parse_request(br#"{"v":2,"kind":"snaplens"}"#), None);
        assert_eq!(parse_request(br#"{"v":1,"kind":"format_c"}"#), None);
        assert_eq!(parse_request(b"junk"), None);
    }

    #[test]
    fn magic_spells_pwhe() {
        assert_eq!(&(MAGIC as u32).to_be_bytes(), b"PWHE");
    }
}
