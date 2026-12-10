//! Thao tác Win32 lên cửa sổ đích: ghim nổi, độ mờ, snap trái/phải, kiểm tra fullscreen.

use crate::layout::{self, Rect, Side};
use std::cell::RefCell;
use std::collections::HashSet;
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetForegroundWindow, GetLayeredWindowAttributes, GetWindowLongW,
    GetWindowRect, GetWindowTextW, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos, ShowWindow,
    WindowFromPoint, GA_ROOT, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE, WS_EX_LAYERED, WS_EX_TOPMOST,
};

thread_local! {
    /// Các cửa sổ mà PieWheel tự bật WS_EX_LAYERED (để gỡ ra khi về 100%).
    static LAYERED_BY_US: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

fn to_rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Cửa sổ thuộc shell (desktop, taskbar) — không thao tác lên chúng.
fn is_shell_window(hwnd: HWND) -> bool {
    is_ignored_class(&class_name(hwnd))
}

/// Desktop / taskbar / thanh Dynamic Island: không phải "cửa sổ đích" để snap / ghim / làm mờ.
fn is_ignored_class(class: &str) -> bool {
    matches!(
        class,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "DynamicRustNativeIsland"
    )
}

/// Cửa sổ gốc dưới con trỏ; `None` nếu là desktop/taskbar hoặc cửa sổ của chính PieWheel.
pub fn target_at(x: i32, y: i32, own: HWND) -> Option<HWND> {
    unsafe {
        let child = WindowFromPoint(POINT { x, y });
        if child.0.is_null() {
            return None;
        }
        let root = GetAncestor(child, GA_ROOT);
        let root = if root.0.is_null() { child } else { root };
        if root == own || is_shell_window(root) || !IsWindowVisible(root).as_bool() {
            return None;
        }
        Some(root)
    }
}

pub fn is_valid(hwnd: HWND) -> bool {
    unsafe { IsWindow(hwnd).as_bool() }
}

/// Đưa cửa sổ đích lên foreground (trước khi gửi phím tắt cho nó).
pub fn focus(hwnd: HWND) {
    unsafe {
        if GetForegroundWindow() == hwnd {
            return;
        }
        crate::hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Phóng to (đang phóng to thì trả về kích thước cũ).
pub fn toggle_maximize(hwnd: HWND) {
    unsafe {
        let cmd = if IsZoomed(hwnd).as_bool() {
            SW_RESTORE
        } else {
            windows::Win32::UI::WindowsAndMessaging::SW_MAXIMIZE
        };
        let _ = ShowWindow(hwnd, cmd);
    }
}

pub fn minimize(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
    }
}

pub fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn monitor_info(mon: HMONITOR) -> Option<MONITORINFO> {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(mon, &mut mi).as_bool().then_some(mi) }
}

/// Cửa sổ foreground có đang phủ kín màn hình không (game/phim fullscreen).
pub fn foreground_is_fullscreen() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || is_shell_window(fg) {
            return false;
        }
        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() {
            return false;
        }
        let Some(mi) = monitor_info(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST)) else {
            return false;
        };
        // Fullscreen thật (game/phim) phủ cả rcMonitor và không phải trạng thái maximize thường.
        to_rect(wr).covers(&to_rect(mi.rcMonitor)) && !IsZoomed(fg).as_bool()
    }
}

fn ex_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 }
}

pub fn is_topmost(hwnd: HWND) -> bool {
    ex_style(hwnd) & WS_EX_TOPMOST.0 != 0
}

/// Bật/tắt Always on Top. Trả về trạng thái mới (true = đang ghim).
pub fn toggle_pin(hwnd: HWND) -> bool {
    let pin = !is_topmost(hwnd);
    unsafe {
        let after = if pin { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(
            hwnd,
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        // Viền sáng mỏng báo hiệu (Windows 11; Windows 10 bỏ qua lỗi).
        let border: u32 = if pin {
            crate::gdi::colorref(crate::theme::accent()).0
        } else {
            0xFFFF_FFFF // DWMWA_COLOR_DEFAULT
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
    pin
}

/// Độ mờ hiện tại (%) của cửa sổ.
pub fn opacity_percent(hwnd: HWND) -> u8 {
    if ex_style(hwnd) & WS_EX_LAYERED.0 == 0 {
        return 100;
    }
    let mut alpha = 255u8;
    let mut flags = Default::default();
    unsafe {
        if GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_err()
            || flags & LWA_ALPHA != LWA_ALPHA
        {
            return 100;
        }
    }
    alpha_to_percent(alpha)
}

pub fn alpha_to_percent(alpha: u8) -> u8 {
    ((alpha as u32 * 100 + 127) / 255) as u8
}

pub fn percent_to_alpha(p: u8) -> u8 {
    ((p.min(100) as u32 * 255 + 50) / 100) as u8
}

/// Tính độ mờ mới sau `steps` nấc cuộn (dương = rõ hơn), làm tròn về bội số `step`.
pub fn next_opacity(cur: u8, steps: i32, step: u8, min: u8) -> u8 {
    let step = step.clamp(1, 50) as i32;
    let min = min.clamp(10, 100) as i32;
    let snapped = ((cur as i32 + step / 2) / step) * step;
    (snapped + steps * step).clamp(min, 100) as u8
}

/// Đặt độ mờ (%) cho cửa sổ.
pub fn set_opacity(hwnd: HWND, percent: u8) {
    let key = hwnd.0 as isize;
    let style = ex_style(hwnd);
    unsafe {
        if percent >= 100 {
            if LAYERED_BY_US.with(|s| s.borrow_mut().remove(&key)) {
                SetWindowLongW(hwnd, GWL_EXSTYLE, (style & !WS_EX_LAYERED.0) as i32);
            } else if style & WS_EX_LAYERED.0 != 0 {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            return;
        }
        if style & WS_EX_LAYERED.0 == 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (style | WS_EX_LAYERED.0) as i32);
            LAYERED_BY_US.with(|s| s.borrow_mut().insert(key));
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), percent_to_alpha(percent), LWA_ALPHA);
    }
}

unsafe extern "system" fn enum_monitor(
    mon: HMONITOR,
    _hdc: HDC,
    _rc: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<Rect>);
    if let Some(mi) = monitor_info(mon) {
        list.push(to_rect(mi.rcWork));
    }
    BOOL(1)
}

fn all_work_areas() -> Vec<Rect> {
    let mut list: Vec<Rect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor),
            LPARAM(&mut list as *mut Vec<Rect> as isize),
        );
    }
    list
}

/// Snap cửa sổ sang trái/phải theo chu kỳ trong `layout::next_snap`.
pub fn snap(hwnd: HWND, side: Side) {
    move_frame(hwnd, |frame, work| {
        layout::next_snap(side, frame, work, &all_work_areas())
    });
}

/// Đặt cửa sổ vào vị trí cố định (1/3, 2/3, giữa) trên màn hình đang chứa nó.
pub fn place(hwnd: HWND, p: layout::Place) {
    move_frame(hwnd, |_, work| layout::place(work, p));
}

/// Đổi khung nhìn thấy của cửa sổ thành `target(khung hiện tại, vùng làm việc)`.
fn move_frame(hwnd: HWND, target: impl FnOnce(&Rect, &Rect) -> Rect) {
    unsafe {
        if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_err() {
            return;
        }
        // Khung nhìn thấy (bỏ viền resize vô hình của Windows 10/11).
        let mut fr = wr;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut fr as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        );
        let (ml, mt, mr, mb) = (
            fr.left - wr.left,
            fr.top - wr.top,
            wr.right - fr.right,
            wr.bottom - fr.bottom,
        );
        let Some(mi) = monitor_info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) else {
            return;
        };
        let t = target(&to_rect(fr), &to_rect(mi.rcWork));
        let (x, y, w, h) = (
            t.left - ml,
            t.top - mt,
            t.width() + ml + mr,
            t.height() + mt + mb,
        );
        // Gọi 2 lần: lần đầu có thể bị app tự co giãn khi qua màn hình khác DPI.
        for _ in 0..2 {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_is_not_a_target() {
        assert!(is_ignored_class("DynamicRustNativeIsland"));
        assert!(is_ignored_class("Shell_TrayWnd"));
        assert!(!is_ignored_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn opacity_steps() {
        assert_eq!(next_opacity(100, -1, 10, 30), 90);
        assert_eq!(next_opacity(90, 1, 10, 30), 100);
        assert_eq!(next_opacity(100, 1, 10, 30), 100);
        assert_eq!(next_opacity(30, -1, 10, 30), 30);
        assert_eq!(next_opacity(73, -1, 10, 30), 60);
        assert_eq!(next_opacity(100, -20, 10, 30), 30);
    }

    #[test]
    fn alpha_percent_roundtrip() {
        for p in (30..=100).step_by(10) {
            assert_eq!(alpha_to_percent(percent_to_alpha(p)), p);
        }
    }
}
