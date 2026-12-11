//! "Island" HUD trên macOS: viên tối ở giữa mép trên màn hình (giống HUD của Dynamic Island bên
//! Windows) hiện kết quả thao tác của PieWheel: nộp bài, OCR, ghi chú, mic…
//! Cửa sổ chỉ tạo khi có thông báo, tự ẩn sau 2,4 s rồi giải phóng (không tốn RAM lúc nghỉ).
//! Tắt trong Cài đặt → dùng thông báo hệ thống (Notification Center).

use super::ffi::*;
use crate::theme;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static ENABLED: AtomicBool = AtomicBool::new(true);
static QUEUE: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

const H: f64 = 36.0;
const SHOW_SECS: f64 = 2.4;

extern "C" {
    fn CFRunLoopWakeUp(rl: *mut c_void);
}

thread_local! {
    /// (panel, timer ẩn) đang hiện.
    static CUR: RefCell<Option<(Id, *mut c_void)>> = const { RefCell::new(None) };
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Gọi được từ mọi luồng: đưa vào hàng đợi, main run loop hiện ngay.
pub fn post(title: &str, body: &str) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push((title.to_string(), body.to_string()));
    }
    unsafe {
        let t = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent(),
            0.0,
            0,
            0,
            drain,
            std::ptr::null_mut(),
        );
        let main = CFRunLoopGetMain();
        CFRunLoopAddTimer(main, t, kCFRunLoopCommonModes);
        CFRelease(t);
        CFRunLoopWakeUp(main);
    }
}

extern "C" fn drain(_t: *mut c_void, _i: *mut c_void) {
    let last = QUEUE.lock().ok().and_then(|mut q| {
        let l = q.pop();
        q.clear();
        l
    });
    if let Some((title, body)) = last {
        show(&title, &body);
    }
}

fn ns_color(c: theme::Rgba) -> Id {
    unsafe {
        send4(
            cls("NSColor"),
            "colorWithSRGBRed:green:blue:alpha:",
            c.r as f64,
            c.g as f64,
            c.b as f64,
            c.a as f64,
        )
    }
}

unsafe fn text_label(s: &str, size: f64, bold: bool, color: theme::Rgba) -> (Id, f64) {
    let l: Id = send1(cls("NSTextField"), "labelWithString:", ns_string(s));
    let f: Id = send1(
        cls("NSFont"),
        if bold {
            "boldSystemFontOfSize:"
        } else {
            "systemFontOfSize:"
        },
        size,
    );
    let _: () = send1(l, "setFont:", f);
    let _: () = send1(l, "setTextColor:", ns_color(color));
    let _: () = send1(l, "setLineBreakMode:", 4usize); // truncate tail
    let sz: CGSize = send(l, "fittingSize");
    (l, sz.width.ceil())
}

/// Hiện HUD ngay (luồng chính). Trả về `true` nếu đã hiện.
pub fn show(title: &str, body: &str) -> bool {
    close();
    let panel = autorelease(|| unsafe {
        let (tl, tw) = text_label(title, 12.0, true, theme::accent());
        let (bl, bw0) = text_label(body, 13.0, false, theme::Rgba::hex(0xcdd9e5, 1.0));
        let bw = bw0.min(560.0);
        let w = 18.0 + 8.0 + tw + 10.0 + bw + 20.0;

        let screen: Id = send(cls("NSScreen"), "mainScreen");
        if screen.is_null() {
            return NIL;
        }
        let fr = send_rect(screen, "frame");
        let vis = send_rect(screen, "visibleFrame");
        let top = vis.origin.y + vis.size.height;
        let rect = CGRect::new(fr.origin.x + (fr.size.width - w) / 2.0, top - H - 6.0, w, H);
        let panel: Id = send4(
            send(cls("NSPanel"), "alloc"),
            "initWithContentRect:styleMask:backing:defer:",
            rect,
            1usize << 7, // nonactivating, không viền
            2usize,
            NO,
        );
        let _: () = send1(panel, "setReleasedWhenClosed:", NO);
        let _: () = send1(panel, "setOpaque:", NO);
        let _: () = send1(
            panel,
            "setBackgroundColor:",
            send::<Id>(cls("NSColor"), "clearColor"),
        );
        let _: () = send1(panel, "setLevel:", 25isize); // status bar
        let _: () = send1(panel, "setIgnoresMouseEvents:", YES);
        let _: () = send1(panel, "setHasShadow:", YES);
        // Mọi Space + cạnh app toàn màn hình.
        let _: () = send1(
            panel,
            "setCollectionBehavior:",
            (1usize << 0) | (1usize << 8),
        );

        let content: Id = send(panel, "contentView");
        let _: () = send1(content, "setWantsLayer:", YES);
        let layer: Id = send(content, "layer");
        let bg: Id = ns_color(theme::Rgba::hex(0x22272e, 0.96));
        let _: () = send1(
            layer,
            "setBackgroundColor:",
            send::<*const c_void>(bg, "CGColor"),
        );
        let _: () = send1(layer, "setCornerRadius:", H / 2.0);
        let border: Id = ns_color(theme::Rgba::hex(0x444c56, 1.0));
        let _: () = send1(
            layer,
            "setBorderColor:",
            send::<*const c_void>(border, "CGColor"),
        );
        let _: () = send1(layer, "setBorderWidth:", 1.0f64);

        // Chấm màu nhấn · tiêu đề · nội dung.
        let dot: Id = send1(
            send(cls("NSView"), "alloc"),
            "initWithFrame:",
            CGRect::new(16.0, (H - 8.0) / 2.0, 8.0, 8.0),
        );
        let _: () = send1(dot, "setWantsLayer:", YES);
        let dl: Id = send(dot, "layer");
        let _: () = send1(
            dl,
            "setBackgroundColor:",
            send::<*const c_void>(ns_color(theme::accent()), "CGColor"),
        );
        let _: () = send1(dl, "setCornerRadius:", 4.0f64);
        let _: () = send1(content, "addSubview:", dot);
        let _: () = send(dot, "release");

        let lh = 18.0;
        let _: () = send1(tl, "setFrame:", CGRect::new(32.0, (H - lh) / 2.0, tw, lh));
        let _: () = send1(content, "addSubview:", tl);
        let _: () = send1(
            bl,
            "setFrame:",
            CGRect::new(32.0 + tw + 10.0, (H - lh) / 2.0 - 0.5, bw, lh),
        );
        let _: () = send1(content, "addSubview:", bl);
        let _: () = send(panel, "orderFrontRegardless");
        panel
    });
    if panel.is_null() {
        return false;
    }
    let timer = unsafe {
        let t = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + SHOW_SECS,
            0.0,
            0,
            0,
            on_hide,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
        t
    };
    CUR.with(|c| *c.borrow_mut() = Some((panel, timer)));
    true
}

extern "C" fn on_hide(_t: *mut c_void, _i: *mut c_void) {
    close();
}

/// Ẩn + giải phóng HUD đang hiện.
pub fn close() {
    if let Some((panel, timer)) = CUR.with(|c| c.borrow_mut().take()) {
        unsafe {
            CFRunLoopTimerInvalidate(timer);
            CFRelease(timer);
            let _: () = send(panel, "close");
            let _: () = send(panel, "release");
        }
    }
}

/// Đang hiện? (E2E)
pub fn visible_frame() -> Option<CGRect> {
    CUR.with(|c| {
        c.borrow()
            .as_ref()
            .map(|(p, _)| unsafe { send_rect(*p, "frame") })
    })
}

/// Chụp nội dung HUD ra PNG (E2E).
pub fn snapshot(path: &std::path::Path) -> bool {
    let Some(panel) = CUR.with(|c| c.borrow().as_ref().map(|(p, _)| *p)) else {
        return false;
    };
    autorelease(|| unsafe {
        let view: Id = send(panel, "contentView");
        let b = send_rect(view, "bounds");
        let rep: Id = send1(view, "bitmapImageRepForCachingDisplayInRect:", b);
        if rep.is_null() {
            return false;
        }
        let _: () = send2(view, "cacheDisplayInRect:toBitmapImageRep:", b, rep);
        let data: Id = send2(rep, "representationUsingType:properties:", 4usize, NIL);
        if data.is_null() {
            return false;
        }
        let ok: Bool = send2(
            data,
            "writeToFile:atomically:",
            ns_string(&path.to_string_lossy()),
            YES,
        );
        ok != NO
    })
}
