//! Thao tác hệ thống trên macOS: cửa sổ (Accessibility), phím tắt, clipboard, chụp màn hình,
//! OCR (Vision), AppleScript, thông báo.

use super::ffi::*;
use crate::layout::Rect;
use crate::macplan;
use std::path::{Path, PathBuf};
use std::process::Command;

/// App đang ở trước (đích của thao tác).
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub pid: i32,
    pub bundle: String,
    pub name: String,
}

pub fn frontmost() -> Option<Target> {
    autorelease(|| unsafe {
        let ws: Id = send(cls("NSWorkspace"), "sharedWorkspace");
        let app: Id = send(ws, "frontmostApplication");
        if app.is_null() {
            return None;
        }
        let pid: i32 = send(app, "processIdentifier");
        if pid == std::process::id() as i32 {
            return None;
        }
        Some(Target {
            pid,
            bundle: from_ns_string(send(app, "bundleIdentifier")),
            name: from_ns_string(send(app, "localizedName")),
        })
    })
}

/// Chiều cao màn hình chính (để đổi toạ độ Cocoa ↔ Quartz).
pub fn main_height() -> f64 {
    unsafe { CGDisplayBounds(CGMainDisplayID()).size.height }
}

/// Vị trí con trỏ (Quartz: gốc trên-trái màn hình chính).
pub fn cursor() -> (f64, f64) {
    unsafe {
        let e = CGEventCreate(std::ptr::null());
        if e.is_null() {
            return (0.0, 0.0);
        }
        let p = CGEventGetLocation(e);
        CFRelease(e);
        (p.x, p.y)
    }
}

/// Vùng làm việc (bỏ menu bar + Dock) mọi màn hình, toạ độ Quartz.
pub fn work_areas() -> Vec<Rect> {
    autorelease(|| unsafe {
        let mh = main_height();
        let screens: Id = send(cls("NSScreen"), "screens");
        let n: usize = send(screens, "count");
        (0..n)
            .map(|i| {
                let s: Id = send1(screens, "objectAtIndex:", i);
                let f = send_rect(s, "visibleFrame");
                macplan::cocoa_to_quartz(f.origin.x, f.origin.y, f.size.width, f.size.height, mh)
            })
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

/// Đã được cấp quyền Trợ năng chưa; `prompt` = hiện hộp thoại xin quyền của hệ thống.
pub fn ax_trusted(prompt: bool) -> bool {
    unsafe {
        if !prompt {
            return AXIsProcessTrusted();
        }
        let keys = [kAXTrustedCheckOptionPrompt as CFTypeRef];
        let vals = [kCFBooleanTrue];
        let d = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            vals.as_ptr(),
            1,
            &kCFTypeDictionaryKeyCallBacks as *const _ as *const _,
            &kCFTypeDictionaryValueCallBacks as *const _ as *const _,
        );
        let ok = AXIsProcessTrustedWithOptions(d);
        CFRelease(d);
        ok
    }
}

/// Cửa sổ đang focus của app `pid` (cần `CFRelease`).
fn focused_window(pid: i32) -> Option<AXUIElementRef> {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return None;
        }
        let attr = cf_string("AXFocusedWindow");
        let mut win: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(app, attr, &mut win);
        CFRelease(attr);
        CFRelease(app);
        (err == 0 && !win.is_null()).then_some(win)
    }
}

fn ax_get<T: Default>(win: AXUIElementRef, name: &str, ty: u32) -> Option<T> {
    unsafe {
        let attr = cf_string(name);
        let mut v: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(win, attr, &mut v);
        CFRelease(attr);
        if err != 0 || v.is_null() {
            return None;
        }
        let mut out = T::default();
        let ok = AXValueGetValue(v, ty, &mut out as *mut T as *mut _);
        CFRelease(v);
        ok.then_some(out)
    }
}

fn ax_set<T>(win: AXUIElementRef, name: &str, ty: u32, val: &T) -> bool {
    unsafe {
        let attr = cf_string(name);
        let v = AXValueCreate(ty, val as *const T as *const _);
        let err = AXUIElementSetAttributeValue(win, attr, v);
        CFRelease(v);
        CFRelease(attr);
        err == 0
    }
}

/// Khung cửa sổ đang focus của `pid` (Quartz).
pub fn window_frame(pid: i32) -> Option<Rect> {
    let w = focused_window(pid)?;
    let p: Option<CGPoint> = ax_get(w, "AXPosition", AX_POINT);
    let s: Option<CGSize> = ax_get(w, "AXSize", AX_SIZE);
    unsafe { CFRelease(w) };
    let (p, s) = (p?, s?);
    Some(Rect::new(
        p.x.round() as i32,
        p.y.round() as i32,
        (p.x + s.width).round() as i32,
        (p.y + s.height).round() as i32,
    ))
}

/// Đặt khung cửa sổ đang focus của `pid`.
pub fn set_window_frame(pid: i32, r: Rect) -> bool {
    let Some(w) = focused_window(pid) else {
        return false;
    };
    let pos = CGPoint {
        x: r.left as f64,
        y: r.top as f64,
    };
    let size = CGSize {
        width: r.width() as f64,
        height: r.height() as f64,
    };
    // Đặt vị trí → kích thước → vị trí lần nữa (app có thể tự giới hạn kích thước khi đổi màn hình).
    let a = ax_set(w, "AXPosition", AX_POINT, &pos);
    let b = ax_set(w, "AXSize", AX_SIZE, &size);
    ax_set(w, "AXPosition", AX_POINT, &pos);
    unsafe { CFRelease(w) };
    a || b
}

pub fn minimize(pid: i32) -> bool {
    let Some(w) = focused_window(pid) else {
        return false;
    };
    unsafe {
        let attr = cf_string("AXMinimized");
        let err = AXUIElementSetAttributeValue(w, attr, kCFBooleanTrue);
        CFRelease(attr);
        CFRelease(w);
        err == 0
    }
}

// ---------------------------------------------------------------------------
// Phím, clipboard, lệnh
// ---------------------------------------------------------------------------

/// Gửi tổ hợp phím (keycode + cờ) tới app đang focus.
pub fn post_keys(code: u16, flags: u64) {
    post_key(code, flags, true);
    post_key(code, flags, false);
}

/// Gửi 1 sự kiện nhấn / thả phím.
pub fn post_key(code: u16, flags: u64, down: bool) {
    unsafe {
        let e = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
        if e.is_null() {
            return;
        }
        CGEventSetFlags(e, flags);
        CGEventPost(0, e); // kCGHIDEventTap
        CFRelease(e);
    }
}

pub fn post_combo(s: &str) -> bool {
    match macplan::mac_combo(s) {
        Some((code, flags)) => {
            post_keys(code, flags);
            true
        }
        None => false,
    }
}

pub fn clipboard_text() -> String {
    Command::new("/usr/bin/pbpaste")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn set_clipboard_text(s: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .env("LANG", "en_US.UTF-8")
        .stdin(std::process::Stdio::piped())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(s.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

/// Chạy AppleScript, trả về stdout (bỏ xuống dòng cuối).
pub fn osascript(script: &str) -> Option<String> {
    let o = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
}

/// Chuỗi AppleScript (đặt trong ngoặc kép).
pub fn as_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Thông báo góc màn hình.
/// Thông báo kết quả: HUD "Island" ở mép trên (mặc định) hoặc Notification Center.
pub fn notify(title: &str, body: &str) {
    if super::hud::enabled() {
        super::hud::post(title, body);
        return;
    }
    let script = format!(
        "display notification {} with title {}",
        as_quote(body),
        as_quote(title)
    );
    let _ = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .spawn();
}

/// `open …` (URL, file, thư mục, app).
pub fn open(args: &[&str]) -> bool {
    Command::new("/usr/bin/open")
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// SnapLens: chụp vùng → QR + OCR
// ---------------------------------------------------------------------------

/// Cho người dùng kéo chọn 1 vùng (Esc = hủy) → file PNG tạm.
pub fn capture_region(dir: &Path) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(dir);
    let p = dir.join("snaplens.png");
    let _ = std::fs::remove_file(&p);
    let ok = Command::new("/usr/sbin/screencapture")
        .args(["-i", "-x"])
        .arg(&p)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    (ok && p.exists()).then_some(p)
}

/// Chụp vùng → copy thẳng ảnh vào clipboard.
pub fn capture_region_to_clipboard() -> bool {
    Command::new("/usr/sbin/screencapture")
        .args(["-i", "-c", "-x"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Đọc PNG → CGImage (cần `CGImageRelease`).
pub fn load_image(path: &Path) -> Option<CGImageRef> {
    unsafe {
        let url = cf_file_url(path);
        let src = CGImageSourceCreateWithURL(url, std::ptr::null());
        CFRelease(url);
        if src.is_null() {
            return None;
        }
        let img = CGImageSourceCreateImageAtIndex(src, 0, std::ptr::null());
        CFRelease(src);
        (!img.is_null()).then_some(img)
    }
}

/// Pixel BGRA của ảnh (để dò QR bằng `qr.rs`).
pub fn bgra(img: CGImageRef) -> (usize, usize, Vec<u8>) {
    unsafe {
        let (w, h) = (CGImageGetWidth(img), CGImageGetHeight(img));
        let mut buf = vec![0u8; w * h * 4];
        let cs = CGColorSpaceCreateDeviceRGB();
        // kCGImageAlphaPremultipliedFirst (2) | kCGBitmapByteOrder32Little (0x2000) = BGRA.
        let ctx = CGBitmapContextCreate(buf.as_mut_ptr() as *mut _, w, h, 8, w * 4, cs, 0x2002);
        if !ctx.is_null() {
            CGContextDrawImage(ctx, CGRect::new(0.0, 0.0, w as f64, h as f64), img);
            CGContextRelease(ctx);
        }
        CGColorSpaceRelease(cs);
        (w, h, buf)
    }
}

extern "C" {
    fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;
}

/// Vision chỉ nạp khi OCR lần đầu (không link sẵn → app nghỉ nhẹ hơn).
fn load_vision() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        dlopen(
            c"/System/Library/Frameworks/Vision.framework/Vision".as_ptr(),
            1, // RTLD_LAZY
        );
    });
}

/// OCR bằng Vision (tiếng Việt + Anh), mỗi dòng 1 câu. Không có chữ → chuỗi rỗng.
pub fn ocr(img: CGImageRef) -> String {
    load_vision();
    autorelease(|| unsafe {
        let req: Id = send(send(cls("VNRecognizeTextRequest"), "alloc"), "init");
        if req.is_null() {
            return String::new();
        }
        let _: () = send1(req, "setRecognitionLevel:", 0isize); // Accurate
        let _: () = send1(req, "setUsesLanguageCorrection:", YES);
        let langs: Id = send2(
            cls("NSArray"),
            "arrayWithObjects:count:",
            [ns_string("vi-VN"), ns_string("en-US")].as_ptr(),
            2usize,
        );
        let _: () = send1(req, "setRecognitionLanguages:", langs);
        let dict: Id = send(cls("NSDictionary"), "dictionary");
        let handler: Id = send2(
            send(cls("VNImageRequestHandler"), "alloc"),
            "initWithCGImage:options:",
            img,
            dict,
        );
        let reqs: Id = send1(cls("NSArray"), "arrayWithObject:", req);
        let mut err: Id = NIL;
        let ok: Bool = send2(handler, "performRequests:error:", reqs, &mut err as *mut Id);
        let mut out = Vec::new();
        if ok != NO {
            let results: Id = send(req, "results");
            let n: usize = if results.is_null() {
                0
            } else {
                send(results, "count")
            };
            for i in 0..n {
                let obs: Id = send1(results, "objectAtIndex:", i);
                let cands: Id = send1(obs, "topCandidates:", 1usize);
                let c: usize = send(cands, "count");
                if c > 0 {
                    let best: Id = send1(cands, "objectAtIndex:", 0usize);
                    out.push(from_ns_string(send(best, "string")));
                }
            }
        }
        let _: () = send(handler, "release");
        let _: () = send(req, "release");
        out.join("\n")
    })
}

/// Thư mục tạm riêng của app.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("PieWheel")
}

#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const std::ffi::c_char,
}
extern "C" {
    fn time(t: *mut i64) -> i64;
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
}

/// Giờ địa phương hiện tại.
pub fn now() -> crate::zipstore::DosTime {
    unsafe {
        let t = time(std::ptr::null_mut());
        let mut tm: Tm = std::mem::zeroed();
        localtime_r(&t, &mut tm);
        crate::zipstore::DosTime {
            year: (tm.year + 1900) as u16,
            month: (tm.mon + 1) as u16,
            day: tm.mday as u16,
            hour: tm.hour as u16,
            minute: tm.min as u16,
            second: tm.sec.min(59) as u16,
        }
    }
}

/// File đang chọn trong cửa sổ Finder phía trước.
pub fn finder_selection() -> Option<Vec<PathBuf>> {
    let out = osascript(
        "tell application \"Finder\"\nset out to \"\"\nrepeat with f in (get selection)\n\
         set out to out & POSIX path of (f as alias) & linefeed\nend repeat\nreturn out\nend tell",
    )?;
    Some(
        out.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect(),
    )
}

/// Chữ trong ô đang focus của app `pid` (AXValue) — dùng cho E2E.
pub fn focused_text(pid: i32) -> Option<String> {
    unsafe {
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return None;
        }
        let attr = cf_string("AXFocusedUIElement");
        let mut el: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(app, attr, &mut el);
        CFRelease(attr);
        CFRelease(app);
        if err != 0 || el.is_null() {
            return None;
        }
        let attr = cf_string("AXValue");
        let mut v: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(el, attr, &mut v);
        CFRelease(attr);
        CFRelease(el);
        if err != 0 || v.is_null() {
            return None;
        }
        let out = (CFGetTypeID(v) == CFStringGetTypeID()).then(|| from_cf_string(v));
        CFRelease(v);
        out
    }
}

/// Đặt chuỗi trong nháy đơn cho `/bin/sh`.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
