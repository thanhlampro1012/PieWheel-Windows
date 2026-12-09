//! Báo bản mới: đọc `tag_name` của release mới nhất trên GitHub.
//!
//! - Dùng WinHTTP có sẵn trong Windows (không thêm crate), chạy ở thread riêng.
//! - Chỉ gửi 1 request GET không kèm thông tin người dùng (User-Agent "PieWheel").
//! - Tự động tối đa 1 lần/ngày, mỗi phiên bản chỉ báo 1 lần; tắt được trong Studio.
//! - Không tự tải / cài: chỉ báo, người dùng bấm menu khay để mở trang Releases.

use std::ffi::c_void;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const REPO: &str = "thanhlampro1012/PieWheel-Windows";
/// Kết quả kiểm tra gửi về thread chính (lParam = `Box<Outcome>`).
pub const PW_UPDATE: u32 = WM_APP + 40;
const DAY: u64 = 24 * 60 * 60;

pub fn releases_url() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

/// `"v2.1.0"` / `"2.1"` → (2, 1, 0). Bỏ hậu tố `-beta`, `+build`.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>());
    let major = it.next()?.ok()?;
    let minor = it.next().unwrap_or(Ok(0)).ok()?;
    let patch = it.next().unwrap_or(Ok(0)).ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Lấy `tag_name` từ JSON của API `releases/latest`.
pub fn tag_from_json(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let t = v.get("tag_name")?.as_str()?.trim();
    (!t.is_empty() && t.len() <= 32).then(|| t.to_string())
}

/// Đến hạn kiểm tra tự động chưa (`now` = giây Unix).
pub fn due(enabled: bool, last_check: u64, now: u64) -> bool {
    enabled && now.saturating_sub(last_check) >= DAY
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct Outcome {
    /// `Ok(tag)` = tag release mới nhất; `Err` = lỗi mạng / API.
    pub latest: Result<String, String>,
    /// Người dùng bấm "Kiểm tra bản mới" (báo cả khi đã mới nhất / lỗi).
    pub manual: bool,
}

/// Kiểm tra ở thread riêng rồi gửi `PW_UPDATE` về cửa sổ chính.
pub fn spawn_check(main: isize, manual: bool) {
    std::thread::spawn(move || {
        let out = Box::new(Outcome {
            latest: fetch_latest_tag(),
            manual,
        });
        let raw = Box::into_raw(out);
        unsafe {
            if PostMessageW(
                HWND(main as *mut _),
                PW_UPDATE,
                WPARAM(0),
                LPARAM(raw as isize),
            )
            .is_err()
            {
                drop(Box::from_raw(raw));
            }
        }
    });
}

/// Đóng handle WinHTTP khi ra khỏi phạm vi.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_latest_tag() -> Result<String, String> {
    unsafe {
        let session = Handle(WinHttpOpen(
            w!("PieWheel"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("WinHttpOpen".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000);
        let conn = Handle(WinHttpConnect(
            session.0,
            w!("api.github.com"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if conn.0.is_null() {
            return Err("WinHttpConnect".into());
        }
        let path = HSTRING::from(format!("/repos/{REPO}/releases/latest"));
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("WinHttpOpenRequest".into());
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n"
            .encode_utf16()
            .collect();
        WinHttpSendRequest(req.0, Some(&headers), None, 0, 0, 0).map_err(|e| e.to_string())?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|e| e.to_string())?;
        let mut status = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        // Đọc tối đa 256 KB (JSON release thường ~5–20 KB).
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut got = 0u32;
            WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut got,
            )
            .map_err(|e| e.to_string())?;
            if got == 0 {
                break;
            }
            body.extend_from_slice(&buf[..got as usize]);
            if body.len() > 262_144 {
                return Err("response too large".into());
            }
        }
        tag_from_json(&String::from_utf8_lossy(&body)).ok_or_else(|| "no tag_name".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v2.1.0"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.1"), Some((2, 1, 0)));
        assert_eq!(parse_version("V3.0.1-beta.2"), Some((3, 0, 1)));
        assert_eq!(parse_version("latest"), None);
        assert!(is_newer("v2.1.1", "2.1.0"));
        assert!(is_newer("v2.10.0", "2.9.9"));
        assert!(!is_newer("v2.1.0", "2.1.0"));
        assert!(!is_newer("v2.0.9", "2.1.0"));
        assert!(!is_newer("garbage", "2.1.0"));
    }

    #[test]
    fn json_tag() {
        assert_eq!(
            tag_from_json(r#"{"tag_name":"v2.2.0","name":"x"}"#).as_deref(),
            Some("v2.2.0")
        );
        assert_eq!(tag_from_json(r#"{"message":"Not Found"}"#), None);
        assert_eq!(tag_from_json("<html>"), None);
    }

    #[test]
    fn daily_schedule() {
        assert!(due(true, 0, 100_000));
        assert!(!due(true, 100_000, 100_000 + 3600));
        assert!(due(true, 100_000, 100_000 + DAY));
        assert!(!due(false, 0, 100_000));
    }

    /// Gọi API thật — chạy tay: `cargo test update -- --ignored`.
    #[test]
    #[ignore]
    fn live_fetch() {
        let tag = fetch_latest_tag().unwrap();
        assert!(parse_version(&tag).is_some(), "{tag}");
    }
}
