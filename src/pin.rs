//! Floating Reference Pin: ghim vùng ảnh vừa khoanh nổi trên mọi cửa sổ.
//! Kéo để di chuyển · lăn chuột zoom 50–200% · Shift + lăn chỉnh độ mờ ·
//! rê chuột hiện nút "OCR" / bấm Ctrl+C / chuột phải để Copy chữ OCR ·
//! double-click / Esc để đóng. Ghim được nhiều ảnh cùng lúc.

use crate::capture::{Dib, Image};
use crate::{actions, clipboard, config, gdi, ocr, qr, theme, worker};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DeleteObject, EndPaint, InvalidateRect, ScreenToClient, SetStretchBltMode,
    StretchBlt, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HALFTONE, HFONT, PAINTSTRUCT,
    SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, VK_C, VK_CONTROL,
    VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetClientRect, GetCursorPos, GetWindowRect, KillTimer, LoadCursorW, PostMessageW,
    RegisterClassExW, SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow,
    TrackPopupMenu, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_SIZEALL, LWA_ALPHA, MF_STRING,
    SWP_NOACTIVATE, SW_SHOWNOACTIVATE, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCMOUSEMOVE, WM_NCRBUTTONUP, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 2.0;
pub const ALPHA_MIN: u8 = 20;
const MK_SHIFT: usize = 0x0004;
const WM_NCMOUSELEAVE: u32 = 0x02A2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const PW_PIN_OCR_DONE: u32 = WM_APP + 55;
const TIMER_BADGE_CLEAR: usize = 1;
const CMD_COPY_OCR: usize = 1;
const CMD_CLOSE: usize = 2;

struct Pin {
    hwnd: HWND,
    dib: Dib,
    font: HFONT,
    zoom: f32,
    /// Độ đậm (%).
    alpha: u8,
    /// Văn bản OCR đã nhận dạng (nếu có sẵn từ SnapLens Card hoặc sau lần Copy OCR đầu tiên).
    ocr_text: Option<String>,
    ocr_running: bool,
    hovered: bool,
    tracking: bool,
    copied_until: Option<Instant>,
    vi: bool,
}

impl Drop for Pin {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font);
        }
    }
}

/// Khung nút nổi nhỏ "OCR" ở góc trên-phải ảnh ghim (ẩn khi ảnh quá bé).
pub fn copy_button_rect(client: RECT) -> Option<RECT> {
    if client.right < 88 || client.bottom < 36 {
        return None;
    }
    let pad = 6;
    let (w, h) = (56, 22);
    Some(gdi::rect(
        client.right - pad - w,
        pad,
        client.right - pad,
        pad + h,
    ))
}

fn trigger_copy_ocr(hwnd: HWND) {
    enum Task {
        Instant(String, bool),
        Recognize(Image, bool),
        Busy,
    }
    let task = with_pin(hwnd, |p| {
        if let Some(text) = p.ocr_text.as_ref().filter(|t| !t.trim().is_empty()) {
            return Task::Instant(text.clone(), p.vi);
        }
        if p.ocr_running {
            return Task::Busy;
        }
        let Some(img) = p.dib.crop(gdi::rect(0, 0, p.dib.w, p.dib.h)) else {
            return Task::Busy;
        };
        p.ocr_running = true;
        Task::Recognize(img, p.vi)
    });
    match task {
        Some(Task::Instant(text, vi)) => {
            clipboard::write_text(&text);
            flash_copied(hwnd, vi);
        }
        Some(Task::Recognize(img, vi)) => {
            let target = hwnd.0 as isize;
            let submitted = worker::query().try_submit(move || {
                let res = match qr::decode_bgra(img.w, img.h, &img.bgra) {
                    Some(t) => Ok(t),
                    None => ocr::recognize(&img).map(|o| o.text),
                };
                let raw = Box::into_raw(Box::new(res));
                unsafe {
                    if PostMessageW(
                        HWND(target as *mut _),
                        PW_PIN_OCR_DONE,
                        WPARAM(0),
                        LPARAM(raw as isize),
                    )
                    .is_err()
                    {
                        drop(Box::from_raw(raw));
                    }
                }
            });
            if !submitted {
                with_pin(hwnd, |p| p.ocr_running = false);
                let main = actions::main_hwnd();
                if main != 0 {
                    actions::notify(
                        main,
                        "SnapLens",
                        if vi {
                            "Đang bận xử lý OCR, thử lại sau giây lát."
                        } else {
                            "OCR worker busy, please retry in a moment."
                        }
                        .into(),
                        true,
                    );
                }
            }
        }
        _ => {}
    }
}

fn flash_copied(hwnd: HWND, vi: bool) {
    with_pin(hwnd, |p| {
        p.copied_until = Some(Instant::now() + Duration::from_millis(1200));
    });
    unsafe {
        SetTimer(hwnd, TIMER_BADGE_CLEAR, 1250, None);
        let _ = InvalidateRect(hwnd, None, false);
    }
    crate::island::event(
        "SnapLens Pin",
        if vi {
            "Đã copy chữ OCR"
        } else {
            "OCR text copied"
        },
    );
}

fn show_context_menu(hwnd: HWND) {
    let vi = with_pin(hwnd, |p| p.vi).unwrap_or(true);
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            close(hwnd);
            return;
        };
        let copy_label = if vi {
            w!("Copy chữ (OCR)\tCtrl+C")
        } else {
            w!("Copy OCR text\tCtrl+C")
        };
        let close_label = if vi {
            w!("Đóng ảnh ghim\tEsc")
        } else {
            w!("Close pinned image\tEsc")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_COPY_OCR, copy_label);
        let _ = AppendMenuW(menu, MF_STRING, CMD_CLOSE, close_label);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        match cmd.0 as usize {
            CMD_COPY_OCR => trigger_copy_ocr(hwnd),
            CMD_CLOSE => close(hwnd),
            _ => {}
        }
    }
}

thread_local! {
    static PINS: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
}

pub fn count() -> usize {
    PINS.with(|p| p.try_borrow().map(|v| v.len()).unwrap_or(1))
}

fn with_pin<R>(hwnd: HWND, f: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    PINS.with(|p| {
        let mut v = p.try_borrow_mut().ok()?;
        v.iter_mut().find(|x| x.hwnd == hwnd).map(f)
    })
}

/// Bước zoom kế tiếp (nhân/chia 1.1, kẹp 50–200%, bắt dính 100%).
pub fn next_zoom(z: f32, up: bool) -> f32 {
    let n = if up { z * 1.1 } else { z / 1.1 };
    let n = n.clamp(ZOOM_MIN, ZOOM_MAX);
    if (n - 1.0).abs() < 0.04 {
        1.0
    } else {
        n
    }
}

pub fn next_alpha(a: u8, up: bool) -> u8 {
    if up {
        a.saturating_add(10).min(100)
    } else {
        a.saturating_sub(10).max(ALPHA_MIN)
    }
}

fn apply_alpha(hwnd: HWND, alpha: u8) {
    let a = (alpha as u32 * 255 / 100) as u8;
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a, LWA_ALPHA);
    }
}

fn close(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn wheel(hwnd: HWND, wparam: WPARAM) {
    let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
    let up = delta > 0;
    if wparam.0 & MK_SHIFT != 0 {
        if let Some(a) = with_pin(hwnd, |p| {
            p.alpha = next_alpha(p.alpha, up);
            p.alpha
        }) {
            apply_alpha(hwnd, a);
        }
        return;
    }
    let Some((old, new, w, h)) = with_pin(hwnd, |p| {
        let old = p.zoom;
        p.zoom = next_zoom(p.zoom, up);
        (old, p.zoom, p.dib.w, p.dib.h)
    }) else {
        return;
    };
    if (old - new).abs() < f32::EPSILON {
        return;
    }
    // Zoom quanh con trỏ: điểm dưới chuột đứng yên.
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let ratio = new / old;
        let left = c.x - ((c.x - r.left) as f32 * ratio).round() as i32;
        let top = c.y - ((c.y - r.top) as f32 * ratio).round() as i32;
        let (nw, nh) = (
            (w as f32 * new).round().max(8.0) as i32,
            (h as f32 * new).round().max(8.0) as i32,
        );
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, left, top, nw, nh, SWP_NOACTIVATE);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut c = RECT::default();
            let _ = GetClientRect(hwnd, &mut c);
            with_pin(hwnd, |p| {
                SetStretchBltMode(dc, HALFTONE);
                let _ = StretchBlt(
                    dc,
                    0,
                    0,
                    c.right,
                    c.bottom,
                    p.dib.dc(),
                    0,
                    0,
                    p.dib.w,
                    p.dib.h,
                    SRCCOPY,
                );
                let show_copied = p.copied_until.is_some_and(|t| Instant::now() < t);
                if p.hovered || show_copied || p.ocr_running {
                    if let Some(btn) = copy_button_rect(c) {
                        let fill = if show_copied {
                            theme::accent()
                        } else {
                            theme::BG
                        };
                        let fg = if show_copied {
                            theme::BG
                        } else {
                            theme::FG
                        };
                        gdi::round_rect(dc, btn, 8, Some(fill), theme::accent(), 1);
                        let label = if show_copied {
                            "✓ OK"
                        } else if p.ocr_running {
                            "…"
                        } else {
                            "OCR"
                        };
                        gdi::text(
                            dc,
                            label,
                            btn,
                            p.font,
                            fg,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                }
            });
            // Viền accent mảnh để phân biệt ảnh ghim với nội dung thật bên dưới.
            gdi::round_rect(dc, c, 0, None, theme::accent(), 2);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => return LRESULT(0),
        WM_NCHITTEST => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            if r.0 as u32 == HTCLIENT {
                let mut pt = POINT {
                    x: (lparam.0 & 0xffff) as u16 as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                let mut c = RECT::default();
                let _ = GetClientRect(hwnd, &mut c);
                if copy_button_rect(c).is_some_and(|b| gdi::contains(&b, pt.x, pt.y)) {
                    return LRESULT(HTCLIENT as isize);
                }
                return LRESULT(HTCAPTION as isize);
            }
            return r;
        }
        WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
            let mut need_paint = false;
            with_pin(hwnd, |p| {
                if !p.hovered {
                    p.hovered = true;
                    need_paint = true;
                }
                if !p.tracking {
                    let mut flags = TME_LEAVE;
                    if msg == WM_NCMOUSEMOVE {
                        flags |= TME_NONCLIENT;
                    }
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: flags,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    p.tracking = TrackMouseEvent(&mut t).is_ok();
                }
            });
            if need_paint {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            let still_inside = gdi::contains(&wr, pt.x, pt.y);
            let mut need_paint = false;
            with_pin(hwnd, |p| {
                p.tracking = false;
                if !still_inside && p.hovered {
                    p.hovered = false;
                    need_paint = true;
                }
            });
            if need_paint {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let mut c = RECT::default();
            let _ = GetClientRect(hwnd, &mut c);
            let x = (lparam.0 & 0xffff) as u16 as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
            if copy_button_rect(c).is_some_and(|b| gdi::contains(&b, x, y)) {
                trigger_copy_ocr(hwnd);
            }
            return LRESULT(0);
        }
        WM_NCLBUTTONDBLCLK => {
            close(hwnd);
            return LRESULT(0);
        }
        WM_NCRBUTTONUP | WM_RBUTTONUP => {
            show_context_menu(hwnd);
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                close(hwnd);
                return LRESULT(0);
            }
            if vk == VK_C.0 && GetKeyState(VK_CONTROL.0 as i32) < 0 {
                trigger_copy_ocr(hwnd);
                return LRESULT(0);
            }
        }
        WM_TIMER if wparam.0 == TIMER_BADGE_CLEAR => {
            let _ = KillTimer(hwnd, TIMER_BADGE_CLEAR);
            with_pin(hwnd, |p| p.copied_until = None);
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        PW_PIN_OCR_DONE => {
            if lparam.0 != 0 {
                let res = Box::from_raw(lparam.0 as *mut Result<String, String>);
                let vi = with_pin(hwnd, |p| {
                    p.ocr_running = false;
                    p.vi
                })
                .unwrap_or(true);
                match *res {
                    Ok(t) if !t.trim().is_empty() => {
                        clipboard::write_text(&t);
                        with_pin(hwnd, |p| p.ocr_text = Some(t));
                        flash_copied(hwnd, vi);
                    }
                    Ok(_) => {
                        let main = actions::main_hwnd();
                        if main != 0 {
                            actions::notify(
                                main,
                                "SnapLens Pin",
                                if vi {
                                    "Không nhận ra chữ nào trên ảnh ghim."
                                } else {
                                    "No text found in pinned image."
                                }
                                .into(),
                                false,
                            );
                        }
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                    Err(e) => {
                        let main = actions::main_hwnd();
                        if main != 0 {
                            actions::notify(main, "SnapLens Pin", e, true);
                        }
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            wheel(hwnd, wparam);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_BADGE_CLEAR);
            let removed = PINS.with(|p| {
                let mut v = p.try_borrow_mut().ok()?;
                let i = v.iter().position(|x| x.hwnd == hwnd)?;
                Some(v.remove(i))
            });
            drop(removed);
            crate::schedule_idle_trim();
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Ghim ảnh tại toạ độ màn hình `at` (góc trên-trái, pixel vật lý). Gọi trên thread chính.
pub fn show(img: &Image, at: (i32, i32)) -> bool {
    show_with_text(img, at, None)
}

/// Ghim ảnh kèm sẵn chữ OCR (nếu vừa chạy SnapLens) để bấm "OCR" / Ctrl+C copy tức thì.
pub fn show_with_text(img: &Image, at: (i32, i32), ocr_text: Option<String>) -> bool {
    let Some(dib) = Dib::from_image(img) else {
        return false;
    };
    let vi = config::load_config().is_vi();
    let font = gdi::font(12, true);
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            let _ = DeleteObject(font);
            return false;
        };
        let class = w!("PieWheelPin");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            class,
            w!("PieWheel Pin"),
            WS_POPUP,
            at.0,
            at.1,
            dib.w,
            dib.h,
            None,
            None,
            hinst,
            None,
        ) else {
            let _ = DeleteObject(font);
            return false;
        };
        PINS.with(|p| {
            p.borrow_mut().push(Pin {
                hwnd,
                dib,
                font,
                zoom: 1.0,
                alpha: 100,
                ocr_text,
                ocr_running: false,
                hovered: false,
                tracking: false,
                copied_until: None,
                vi,
            })
        });
        apply_alpha(hwnd, 100);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_are_clamped_and_snap() {
        let mut z = 1.0;
        for _ in 0..20 {
            z = next_zoom(z, true);
        }
        assert_eq!(z, ZOOM_MAX);
        for _ in 0..40 {
            z = next_zoom(z, false);
        }
        assert_eq!(z, ZOOM_MIN);
        assert_eq!(next_zoom(1.0 / 1.1, true), 1.0);
    }

    #[test]
    fn alpha_steps() {
        assert_eq!(next_alpha(100, true), 100);
        assert_eq!(next_alpha(100, false), 90);
        assert_eq!(next_alpha(25, false), ALPHA_MIN);
    }

    #[test]
    fn pin_window_lifecycle() {
        let img = Image {
            w: 120,
            h: 60,
            bgra: vec![200; 120 * 60 * 4],
        };
        assert!(copy_button_rect(gdi::rect(0, 0, 120, 60)).is_some());
        assert!(copy_button_rect(gdi::rect(0, 0, 40, 20)).is_none());
        assert!(show_with_text(&img, (-5000, -5000), Some("hello ocr".into())));
        assert_eq!(count(), 1);
        let (h, cached) = PINS.with(|p| (p.borrow()[0].hwnd, p.borrow()[0].ocr_text.clone()));
        assert_eq!(cached.as_deref(), Some("hello ocr"));
        close(h);
        assert_eq!(count(), 0);
    }
}
