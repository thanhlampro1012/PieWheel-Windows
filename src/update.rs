//! Báo bản mới: đọc `tag_name` của release mới nhất trên GitHub.
//!
//! - Dùng WinHTTP có sẵn trong Windows (không thêm crate), chạy ở thread riêng.
//! - Chỉ gửi 1 request GET không kèm thông tin người dùng (User-Agent "PieWheel").
//! - Tự động tối đa 1 lần/ngày; tắt được trong Studio ("Tự động cập nhật").
//! - Tự cập nhật: tải file `*-x64.exe` của release, so **kích thước + SHA-256** với
//!   `digest` GitHub công bố, rồi đổi tên exe đang chạy → `.old`, đặt bản mới vào chỗ cũ
//!   và khởi động lại (`--wait --updated=<tag>`). Lỗi ở bước nào thì giữ nguyên bản cũ.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const REPO: &str = "thanhlampro1012/PieWheel-Windows";
/// Kết quả kiểm tra gửi về thread chính (lParam = `Box<Outcome>`).
pub const PW_UPDATE: u32 = WM_APP + 40;
/// Tải xong bản mới (lParam = `Box<Staged>`).
pub const PW_UPDATE_READY: u32 = WM_APP + 41;
const DAY: u64 = 24 * 60 * 60;
/// Giới hạn kích thước file tải về (exe ~1 MB).
const MAX_EXE: usize = 64 * 1024 * 1024;

/// Phiên bản đang chạy. Dev: `--pretend-version=0.0.1` để thử luồng cập nhật.
pub fn current_version() -> String {
    std::env::args()
        .find_map(|a| a.strip_prefix("--pretend-version=").map(String::from))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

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

/// Thông tin release mới nhất.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    /// `browser_download_url` của file `*-x64.exe` (rỗng nếu release không có).
    pub url: String,
    /// SHA-256 (hex thường) GitHub tính sẵn cho file đó.
    pub sha256: Option<String>,
    pub size: u64,
}

impl Release {
    /// Đủ thông tin để tự cập nhật an toàn chưa.
    pub fn installable(&self) -> bool {
        crate::is_release_url(&self.url, REPO) && self.sha256.is_some() && self.size > 0
    }
}

/// Đọc JSON của API `releases/latest`.
pub fn release_from_json(body: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let tag = v.get("tag_name")?.as_str()?.trim();
    if tag.is_empty() || tag.len() > 32 {
        return None;
    }
    let mut rel = Release {
        tag: tag.to_string(),
        url: String::new(),
        sha256: None,
        size: 0,
    };
    let assets = v.get("assets").and_then(|a| a.as_array());
    if let Some(a) = assets.into_iter().flatten().find(|a| {
        a.get("name")
            .and_then(|n| n.as_str())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with("-x64.exe"))
    }) {
        rel.url = a
            .get("browser_download_url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .to_string();
        rel.size = a.get("size").and_then(|n| n.as_u64()).unwrap_or(0);
        rel.sha256 = a
            .get("digest")
            .and_then(|d| d.as_str())
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|h| h.to_ascii_lowercase());
    }
    Some(rel)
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

/// Ai yêu cầu kiểm tra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Hẹn giờ (1 lần/ngày).
    Auto,
    /// Người dùng bấm "Kiểm tra bản mới" (báo cả khi đã mới nhất / lỗi, hỏi trước khi cài).
    Manual,
    /// Dev `--update-now`: có bản mới là tải + cài luôn, không hỏi.
    Force,
}

pub struct Outcome {
    /// `Ok` = release mới nhất; `Err` = lỗi mạng / API.
    pub latest: Result<Release, String>,
    pub mode: Mode,
}

/// Bản mới đã tải + kiểm tra xong, nằm ở `path` chờ thay vào (giữ kèm `Release` để kiểm SHA-256 lại trước khi swap).
pub struct Staged {
    pub result: Result<(Release, PathBuf), String>,
    pub mode: Mode,
}

fn post_boxed<T>(main: isize, msg: u32, val: T) {
    let raw = Box::into_raw(Box::new(val));
    unsafe {
        if PostMessageW(HWND(main as *mut _), msg, WPARAM(0), LPARAM(raw as isize)).is_err() {
            drop(Box::from_raw(raw));
        }
    }
}

/// Kiểm tra ở thread riêng rồi gửi `PW_UPDATE` về cửa sổ chính.
pub fn spawn_check(main: isize, mode: Mode) {
    std::thread::spawn(move || {
        let latest = fetch_latest();
        post_boxed(main, PW_UPDATE, Outcome { latest, mode });
    });
}

/// Tải + kiểm tra bản mới ở thread riêng rồi gửi `PW_UPDATE_READY`.
pub fn spawn_download(main: isize, rel: Release, mode: Mode) {
    std::thread::spawn(move || {
        let result = download(&rel).map(|p| (rel, p));
        post_boxed(main, PW_UPDATE_READY, Staged { result, mode });
    });
}

/// `https://host/path?q` → (`host`, `/path?q`).
pub fn split_https(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    (!host.is_empty() && !host.contains(['@', ':'])).then(|| (host.to_string(), path.to_string()))
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    if st.is_err() {
        return String::new();
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// Kiểm tra file tải về có đúng là file GitHub công bố không.
pub fn verify(rel: &Release, data: &[u8]) -> Result<(), String> {
    if data.len() as u64 != rel.size {
        return Err(format!("sai kích thước ({} ≠ {})", data.len(), rel.size));
    }
    if !data.starts_with(b"MZ") {
        return Err("không phải file .exe".into());
    }
    let want = rel.sha256.as_deref().ok_or("release thiếu SHA-256")?;
    let got = sha256_hex(data);
    if got != want {
        return Err(format!("SHA-256 không khớp ({got})"));
    }
    Ok(())
}

/// Đường dẫn tạm của bản mới / bản cũ cạnh exe đang chạy.
pub fn staged_path(exe: &Path) -> PathBuf {
    exe.with_extension("new")
}

pub fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("old")
}

fn download(rel: &Release) -> Result<PathBuf, String> {
    if !rel.installable() {
        return Err("release thiếu file exe / SHA-256".into());
    }
    let (host, path) = split_https(&rel.url).ok_or("URL tải không hợp lệ")?;
    let data = http_get(&host, &path, false, MAX_EXE)?;
    verify(rel, &data)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let staged = staged_path(&exe);
    std::fs::write(&staged, &data)
        .map_err(|e| format!("không ghi được {}: {e}", staged.display()))?;
    Ok(staged)
}

/// Kiểm tra lại file `.new` trên đĩa (kích thước + MZ + SHA-256) ngay trước khi thay thế.
pub fn verify_file(rel: &Release, path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("không đọc được bản tải về: {e}"))?;
    if meta.len() > MAX_EXE as u64 {
        return Err("bản tải về vượt giới hạn kích thước".into());
    }
    let data = std::fs::read(path).map_err(|e| format!("không đọc được bản tải về: {e}"))?;
    verify(rel, &data)
}

fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    // Antivirus / indexer có thể giữ file vài giây ngay sau khi cài (os error 32) → thử lại.
    let mut r = std::fs::rename(from, to);
    for _ in 0..25 {
        if r.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        r = std::fs::rename(from, to);
    }
    r
}

/// Đổi bản đang chạy `exe` → `.old`, đưa `staged` vào chỗ của nó.
/// (Windows cho đổi tên file .exe đang chạy, chỉ không cho ghi đè / xoá.)
pub fn swap_in(exe: &Path, staged: &Path) -> Result<(), String> {
    let old = old_path(exe);
    let _ = std::fs::remove_file(&old);
    rename_retry(exe, &old).map_err(|e| format!("không đổi tên được bản cũ: {e}"))?;
    if let Err(e) = rename_retry(staged, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("không đặt được bản mới: {e}"));
    }
    Ok(())
}

/// Tự động hoàn tác `.old` → `.exe` nếu bản mới không khởi chạy được sau `swap_in`.
pub fn rollback(exe: &Path) -> Result<(), String> {
    let old = old_path(exe);
    if !old.exists() {
        return Err("không còn file .old để khôi phục".into());
    }
    let failed = exe.with_extension("failed");
    let _ = std::fs::remove_file(&failed);
    if exe.exists() {
        let _ = rename_retry(exe, &failed);
        if exe.exists() {
            let _ = std::fs::remove_file(exe);
        }
    }
    rename_retry(&old, exe).map_err(|e| format!("không khôi phục được bản cũ: {e}"))?;
    let _ = std::fs::remove_file(&failed);
    Ok(())
}

/// Kiểm tra lại SHA-256 của `staged`, tráo file, chạy `launch`, và tự rollback `.old` → `.exe` nếu chạy lỗi.
pub fn apply_and_launch<F>(exe: &Path, staged: &Path, rel: &Release, launch: F) -> Result<(), String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    if let Err(e) = verify_file(rel, staged) {
        let _ = std::fs::remove_file(staged);
        return Err(format!("kiểm tra lại bản tải về thất bại: {e}"));
    }
    if let Err(e) = swap_in(exe, staged) {
        let _ = std::fs::remove_file(staged);
        return Err(e);
    }
    if let Err(e) = launch(exe) {
        let rb = rollback(exe);
        return match rb {
            Ok(()) => Err(format!("không chạy được bản mới ({e}) — đã khôi phục bản cũ")),
            Err(re) => Err(format!("không chạy được bản mới ({e}); lỗi khôi phục: {re}")),
        };
    }
    Ok(())
}

/// Dọn file `.old` / `.new` còn sót (bản cũ đã thoát hẳn).
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
        let _ = std::fs::remove_file(staged_path(&exe));
    }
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

fn fetch_latest() -> Result<Release, String> {
    let body = http_get(
        "api.github.com",
        &format!("/repos/{REPO}/releases/latest"),
        true,
        262_144,
    )?;
    release_from_json(&String::from_utf8_lossy(&body)).ok_or_else(|| "no tag_name".into())
}

/// GET qua HTTPS (tự theo redirect, vd github.com → objects.githubusercontent.com).
fn http_get(host: &str, path: &str, json: bool, cap: usize) -> Result<Vec<u8>, String> {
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
        let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 10000, 30000);
        let conn = Handle(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if conn.0.is_null() {
            return Err("WinHttpConnect".into());
        }
        let path = HSTRING::from(path);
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
        let accept = if json {
            "Accept: application/vnd.github+json\r\n"
        } else {
            "Accept: application/octet-stream\r\n"
        };
        let headers: Vec<u16> = accept.encode_utf16().collect();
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
        let mut body = Vec::new();
        let mut buf = vec![0u8; 65536];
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
            if body.len() > cap {
                return Err("response too large".into());
            }
        }
        Ok(body)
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

    const SAMPLE: &str = r#"{"tag_name":"v2.3.0","assets":[
        {"name":"notes.txt","browser_download_url":"https://x/notes.txt","size":3},
        {"name":"PieWheel-Windows-v2.3.0-x64.exe","size":733696,
         "browser_download_url":"https://github.com/thanhlampro1012/PieWheel-Windows/releases/download/v2.3.0/PieWheel-Windows-v2.3.0-x64.exe",
         "digest":"sha256:A868EBA146DA6E432EC40DCFBA496AFC4D2063527EFF45D001C1E0F5FF509012"}]}"#;

    #[test]
    fn only_install_from_this_repos_github_releases() {
        let mut release = release_from_json(SAMPLE).unwrap();
        assert!(release.installable());
        for origin in [
            "http://github.com",
            "https://example.com",
            "https://github.com.example.com",
            "https://user@github.com",
            "https://github.com@host.test",
            "https://github.com:443",
        ] {
            release.url = format!("{origin}/{REPO}/releases/download/v1/app-x64.exe");
            assert!(!release.installable(), "{origin}");
        }
        for path in [
            "other/repo/releases/download/v1/app-x64.exe",
            "thanhlampro1012/PieWheel-Windows/releases/downloads/v1/app-x64.exe",
            "thanhlampro1012/PieWheel-Windows/releases/download/../app-x64.exe",
        ] {
            release.url = format!("https://github.com/{path}");
            assert!(!release.installable(), "{path}");
        }
    }

    #[test]
    fn json_release() {
        let r = release_from_json(SAMPLE).unwrap();
        assert_eq!(r.tag, "v2.3.0");
        assert!(r.url.ends_with("-x64.exe"));
        assert_eq!(r.size, 733696);
        assert_eq!(
            r.sha256.as_deref(),
            Some("a868eba146da6e432ec40dcfba496afc4d2063527eff45d001c1e0f5ff509012")
        );
        assert!(r.installable());
        // Release cũ không có digest → chỉ báo, không tự cài.
        let r = release_from_json(r#"{"tag_name":"v2.2.0","name":"x"}"#).unwrap();
        assert_eq!(r.tag, "v2.2.0");
        assert!(!r.installable());
        assert_eq!(release_from_json(r#"{"message":"Not Found"}"#), None);
        assert_eq!(release_from_json("<html>"), None);
    }

    #[test]
    fn urls() {
        assert_eq!(
            split_https("https://github.com/o/r/a.exe"),
            Some(("github.com".into(), "/o/r/a.exe".into()))
        );
        assert_eq!(
            split_https("https://example.com"),
            Some(("example.com".into(), "/".into()))
        );
        assert_eq!(split_https("http://github.com/x"), None);
        assert_eq!(split_https("https://user@evil.com/x"), None);
    }

    #[test]
    fn sha256_and_verify() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let data = b"MZ fake exe".to_vec();
        let mut rel = Release {
            tag: "v9.0.0".into(),
            url: "https://github.com/x.exe".into(),
            sha256: Some(sha256_hex(&data)),
            size: data.len() as u64,
        };
        assert!(verify(&rel, &data).is_ok());
        assert!(verify(&rel, b"MZ fake exE").is_err());
        assert!(verify(&rel, b"MZ").is_err());
        rel.sha256 = None;
        assert!(verify(&rel, &data).is_err());
    }

    #[test]
    fn swap_keeps_old_on_failure() {
        let dir = std::env::temp_dir().join(format!("pw_swap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("PieWheel.exe");
        std::fs::write(&exe, b"old").unwrap();
        // Không có file mới → báo lỗi, bản cũ vẫn nguyên chỗ.
        assert!(swap_in(&exe, &staged_path(&exe)).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        std::fs::write(staged_path(&exe), b"new").unwrap();
        swap_in(&exe, &staged_path(&exe)).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"old");
        assert!(!staged_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_rechecks_sha256_and_rolls_back_on_launch_failure() {
        let dir = std::env::temp_dir().join(format!("pw_rollback_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("PieWheel.exe");
        let staged = staged_path(&exe);
        let old_bytes = b"MZ old binary".to_vec();
        let new_bytes = b"MZ new binary".to_vec();
        let rel = Release {
            tag: "v9.9.9".into(),
            url: format!("https://github.com/{REPO}/releases/download/v9.9.9/PieWheel-x64.exe"),
            sha256: Some(sha256_hex(&new_bytes)),
            size: new_bytes.len() as u64,
        };

        // 1) File .new bị sửa/hỏng trước khi swap → bị từ chối, bản cũ không bị chạm vào.
        std::fs::write(&exe, &old_bytes).unwrap();
        std::fs::write(&staged, b"MZ tampered!!").unwrap();
        let err = apply_and_launch(&exe, &staged, &rel, |_| Ok(())).unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
        assert_eq!(std::fs::read(&exe).unwrap(), old_bytes);
        assert!(!staged.exists());

        // 2) File .new hợp lệ nhưng launch thất bại → tự rollback .old -> .exe.
        std::fs::write(&staged, &new_bytes).unwrap();
        let err = apply_and_launch(&exe, &staged, &rel, |_| Err("access denied".into())).unwrap_err();
        assert!(err.contains("đã khôi phục"), "{err}");
        assert_eq!(std::fs::read(&exe).unwrap(), old_bytes);
        assert!(!old_path(&exe).exists());

        // 3) Launch thành công → exe là bản mới.
        std::fs::write(&staged, &new_bytes).unwrap();
        apply_and_launch(&exe, &staged, &rel, |_| Ok(())).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), new_bytes);
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), old_bytes);

        let _ = std::fs::remove_dir_all(&dir);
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
        let rel = fetch_latest().unwrap();
        assert!(parse_version(&rel.tag).is_some(), "{}", rel.tag);
        assert!(rel.installable(), "{rel:?}");
        let (host, path) = split_https(&rel.url).unwrap();
        let data = http_get(&host, &path, false, MAX_EXE).unwrap();
        verify(&rel, &data).unwrap();
    }
}
