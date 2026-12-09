//! Floating Reference Pin: ghim vùng ảnh vừa khoanh nổi trên mọi cửa sổ.
//! Kéo để di chuyển · lăn chuột zoom 50–200% · Shift + lăn chỉnh độ mờ ·
//! double-click / chuột phải / Esc để đóng. Ghim được nhiều ảnh cùng lúc.

use crate::capture::{Dib, Image};
use crate::{gdi, theme};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, SetStretchBltMode, StretchBlt, HALFTONE, PAINTSTRUCT,
    SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetWindowRect,
    LoadCursorW, RegisterClassExW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, HTCAPTION,
    HTCLIENT, HWND_TOPMOST, IDC_SIZEALL, LWA_ALPHA, SWP_NOACTIVATE, SW_SHOWNOACTIVATE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCRBUTTONUP, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 2.0;
pub const ALPHA_MIN: u8 = 20;
const MK_SHIFT: usize = 0x0004;

struct Pin {
    hwnd: HWND,
    dib: Dib,
    zoom: f32,
    /// Độ đậm (%).
    alpha: u8,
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
                return LRESULT(HTCAPTION as isize);
            }
            return r;
        }
        WM_NCLBUTTONDBLCLK | WM_NCRBUTTONUP => {
            close(hwnd);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            close(hwnd);
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            wheel(hwnd, wparam);
            return LRESULT(0);
        }
        WM_DESTROY => {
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
    let Some(dib) = Dib::from_image(img) else {
        return false;
    };
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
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
            return false;
        };
        PINS.with(|p| {
            p.borrow_mut().push(Pin {
                hwnd,
                dib,
                zoom: 1.0,
                alpha: 100,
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
            w: 40,
            h: 30,
            bgra: vec![200; 40 * 30 * 4],
        };
        assert!(show(&img, (-5000, -5000)));
        assert_eq!(count(), 1);
        let h = PINS.with(|p| p.borrow()[0].hwnd);
        close(h);
        assert_eq!(count(), 0);
    }
}
