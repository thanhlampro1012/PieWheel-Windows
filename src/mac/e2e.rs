//! Kiểm thử E2E trên máy Mac thật (`--e2e=<thư mục kết quả>`), CI chạy sau khi cấp quyền:
//! OCR (Vision), clipboard, nộp bài, cửa sổ Cài đặt (điền + Lưu + chụp ảnh),
//! và nếu có quyền Trợ năng: snap / đặt vị trí cửa sổ TextEdit thật + Text Tools.
//! Kết quả ghi vào `<dir>/e2e.txt`; thoát mã 1 nếu có bước FAIL.

use super::ffi::*;
use super::{app, draw, settings, sys};
use crate::layout::{Place, Rect, Side};
use crate::macplan::MacAction;
use crate::textops::TextMode;
use crate::theme::Rgba;
use std::path::{Path, PathBuf};
use std::time::Duration;

thread_local! {
    static DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Chạy E2E sau khi run loop đã chạy (cửa sổ cần run loop để hiện).
pub fn schedule(dir: PathBuf) {
    DIR.with(|d| *d.borrow_mut() = Some(dir));
    unsafe {
        let t = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + 1.0,
            0.0,
            0,
            0,
            fire,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
    }
}

extern "C" fn fire(_t: *mut std::ffi::c_void, _i: *mut std::ffi::c_void) {
    let dir = DIR
        .with(|d| d.borrow().clone())
        .unwrap_or_else(sys::temp_dir);
    let code = run(&dir);
    std::process::exit(code);
}

struct Report {
    lines: Vec<String>,
    fails: usize,
}

impl Report {
    fn pass(&mut self, name: &str, detail: &str) {
        self.lines.push(format!("PASS {name}: {detail}"));
    }
    fn fail(&mut self, name: &str, detail: &str) {
        self.fails += 1;
        self.lines.push(format!("FAIL {name}: {detail}"));
    }
    fn skip(&mut self, name: &str, detail: &str) {
        self.lines.push(format!("SKIP {name}: {detail}"));
    }
    fn check(&mut self, name: &str, ok: bool, detail: &str) {
        if ok {
            self.pass(name, detail)
        } else {
            self.fail(name, detail)
        }
    }
}

/// Ảnh chữ đen trên nền trắng (để OCR).
fn text_image(s: &str) -> CGImageRef {
    let (w, h) = (900usize, 160usize);
    unsafe {
        let cs = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, w * 4, cs, 1);
        CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
        CGContextBeginPath(ctx);
        CGContextAddEllipseInRect(ctx, CGRect::new(-5000.0, -5000.0, 10000.0, 10000.0));
        CGContextDrawPath(ctx, 0);
        CGContextTranslateCTM(ctx, 0.0, h as f64);
        CGContextScaleCTM(ctx, 1.0, -1.0);
        draw::text(
            ctx,
            s,
            w as f32 / 2.0,
            h as f32 / 2.0,
            w as f32,
            48.0,
            true,
            Rgba::hex(0, 1.0),
        );
        let img = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
        img
    }
}

fn wait_for<T>(ms: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let steps = ms / 100;
    for _ in 0..steps.max(1) {
        if let Some(v) = f() {
            return Some(v);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

fn near(a: &Rect, b: &Rect, tol: i32) -> bool {
    // App có thể làm tròn / giới hạn kích thước tối thiểu → so cạnh trái/trên và bề rộng.
    (a.left - b.left).abs() <= tol
        && (a.top - b.top).abs() <= tol
        && (a.width() - b.width()).abs() <= tol
}

fn run(dir: &Path) -> i32 {
    let _ = std::fs::create_dir_all(dir);
    let mut r = Report {
        lines: Vec::new(),
        fails: 0,
    };

    // 1. OCR bằng Vision.
    let img = text_image("PieWheel OCR 2026");
    let text = sys::ocr(img);
    unsafe { CGImageRelease(img) };
    r.check(
        "ocr",
        text.contains("PieWheel") && text.contains("2026"),
        &format!("{text:?}"),
    );

    // 2. Clipboard tiếng Việt.
    let sample = "Xin chào PieWheel ✓ đ";
    sys::set_clipboard_text(sample);
    let back = sys::clipboard_text();
    r.check("clipboard", back == sample, &format!("{back:?}"));

    // 3. Nộp bài.
    let sub = dir.join("submit");
    let _ = std::fs::remove_dir_all(&sub);
    let _ = std::fs::create_dir_all(&sub);
    let f = sub.join("bai tap.docx");
    let _ = std::fs::write(&f, b"noi dung");
    let cfg = crate::config::AppConfig {
        mssv: "SV001".into(),
        ho_ten: "Nguyễn Văn A".into(),
        ..Default::default()
    };
    match crate::submit_pro::submit_all(
        &cfg,
        std::slice::from_ref(&f),
        sys::now(),
        &sub.join("log.json"),
    ) {
        Ok(res) => r.check(
            "submit",
            res.final_path.ends_with("SV001_NguyenVanA.docx") && res.final_path.exists(),
            &res.final_path.to_string_lossy(),
        ),
        Err(e) => r.fail("submit", &e),
    }

    // 4. Cửa sổ Cài đặt: chụp ảnh → điền → Lưu → config + app đã nhận.
    let cur = app::current_config().unwrap_or_default();
    settings::open(cur);
    r.check(
        "settings-snapshot",
        settings::e2e_snapshot(&dir.join("settings.png")),
        "settings.png",
    );
    settings::e2e_fill_and_save("SV123", "Trần Thị B", "https://example.com");
    let saved = crate::config::load_config();
    let has_row = saved.profiles.get(saved.active_profile).is_some_and(|p| {
        p.actions
            .iter()
            .any(|a| a.label == "E2E" && a.value == "https://example.com")
    });
    r.check(
        "settings-save",
        saved.mssv == "SV123" && saved.ho_ten == "Trần Thị B" && has_row,
        &format!(
            "mssv={:?} ho_ten={:?} row={has_row}",
            saved.mssv, saved.ho_ten
        ),
    );
    let live = app::current_config().map(|c| c.mssv).unwrap_or_default();
    r.check("settings-apply", live == "SV123", &live);

    // 4b. Ghi chú nhanh (ghi file thật trong thư mục dữ liệu E2E) + mic (input volume thật).
    let _ = std::fs::remove_file(app::notes_path());
    let line = crate::macplan::note_entry("E2E ghi chú ✓", sys::now()).unwrap_or_default();
    let ok = app::append_note(&line);
    let body = std::fs::read_to_string(app::notes_path()).unwrap_or_default();
    r.check(
        "quick-note",
        ok && body.contains("E2E ghi chú ✓"),
        &format!("{body:?}"),
    );
    match sys::osascript("input volume of (get volume settings)")
        .and_then(|s| s.trim().parse::<u8>().ok())
    {
        None => r.skip("mic", "máy không có thiết bị thu âm"),
        Some(cur) => {
            let (new, _) = crate::macplan::mic_toggle(cur, Some(40));
            let _ = sys::osascript(&format!("set volume input volume {new}"));
            let got = sys::osascript("input volume of (get volume settings)").unwrap_or_default();
            let _ = sys::osascript(&format!("set volume input volume {cur}"));
            r.check(
                "mic",
                got.trim().parse::<u8>().ok() == Some(new),
                &format!("{cur} → {new}, đọc lại {got}"),
            );
        }
    }

    // 4c. HUD "Island" ở giữa mép trên màn hình chính.
    super::hud::set_enabled(true);
    let shown = super::hud::show("PieWheel", "E2E · Đã nộp SV001_NguyenVanA.docx");
    let fr = super::hud::visible_frame();
    let snap = super::hud::snapshot(&dir.join("hud.png"));
    let centered = unsafe {
        let screen: Id = send(cls("NSScreen"), "mainScreen");
        let sf = send_rect(screen, "frame");
        let vis = send_rect(screen, "visibleFrame");
        fr.is_some_and(|f| {
            let mid = f.origin.x + f.size.width / 2.0;
            (mid - (sf.origin.x + sf.size.width / 2.0)).abs() < 2.0
                && f.origin.y + f.size.height <= vis.origin.y + vis.size.height
                && f.origin.y + f.size.height > vis.origin.y + vis.size.height - 20.0
        })
    };
    super::hud::close();
    r.check(
        "island-hud",
        shown && snap && centered && super::hud::visible_frame().is_none(),
        &format!("frame={fr:?} png={snap}"),
    );

    // 5. Cửa sổ thật (cần quyền Trợ năng).
    if !sys::ax_trusted(false) {
        r.skip("window/text", "chưa có quyền Accessibility");
    } else {
        let doc = dir.join("e2e_note.txt");
        let _ = std::fs::write(&doc, "xin chào pie");
        let _ = std::process::Command::new("/usr/bin/open")
            .args(["-a", "TextEdit"])
            .arg(&doc)
            .status();
        // Main thread đang bận chạy test → NSWorkspace không cập nhật app phía trước; tìm PID qua pgrep.
        let target = wait_for(10_000, || {
            let o = std::process::Command::new("/usr/bin/pgrep")
                .args(["-x", "TextEdit"])
                .output()
                .ok()?;
            let pid: i32 = String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()?
                .trim()
                .parse()
                .ok()?;
            sys::window_frame(pid).map(|_| sys::Target {
                pid,
                bundle: "com.apple.TextEdit".into(),
                name: "TextEdit".into(),
            })
        });
        match target {
            None => r.fail("textedit", "TextEdit không lên trước"),
            Some(t) => {
                let _ = wait_for(4000, || sys::window_frame(t.pid));
                for (name, act) in [
                    ("snap-left", MacAction::Snap(Side::Left)),
                    ("place-center", MacAction::Place(Place::Center)),
                    ("third-right", MacAction::Place(Place::Third(Side::Right))),
                    ("maximize", MacAction::Maximize),
                ] {
                    match app::window_action(act, t.pid, true) {
                        Some(want) => {
                            // Chờ tới 2 s cho app resize xong (runner chậm có lúc > 400 ms).
                            let got = wait_for(2000, || {
                                sys::window_frame(t.pid).filter(|g| near(g, &want, 12))
                            })
                            .or_else(|| sys::window_frame(t.pid))
                            .unwrap_or_default();
                            r.check(
                                name,
                                near(&got, &want, 12),
                                &format!("muốn {want:?}, được {got:?}"),
                            );
                        }
                        None => r.fail(name, "không đặt được khung"),
                    }
                }
                // Text Tools: chọn hết (⌘A) → HOA/thường → đọc lại chữ trong TextEdit.
                sys::post_keys(0x00, crate::macplan::FLAG_COMMAND);
                std::thread::sleep(Duration::from_millis(300));
                let out = app::text_job(TextMode::ToggleCase, true);
                // TextEdit cập nhật cây AX hơi trễ sau khi dán → đợi tối đa 4 s.
                let now = wait_for(4000, || {
                    sys::focused_text(t.pid).filter(|s| s.contains("XIN CHÀO PIE"))
                })
                .or_else(|| sys::focused_text(t.pid))
                .unwrap_or_default();
                r.check(
                    "text-toggle-case",
                    out.as_deref() == Some("XIN CHÀO PIE") && now.contains("XIN CHÀO PIE"),
                    &format!("paste={out:?} doc={now:?}"),
                );
                let _ = std::process::Command::new("/usr/bin/pkill")
                    .args(["-x", "TextEdit"])
                    .status();
            }
        }
    }

    let summary = format!(
        "{}\n{} bước, {} FAIL\n",
        r.lines.join("\n"),
        r.lines.len(),
        r.fails
    );
    let _ = std::fs::write(dir.join("e2e.txt"), &summary);
    crate::log_line(&format!("macOS E2E:\n{summary}"));
    if r.fails == 0 {
        0
    } else {
        1
    }
}
