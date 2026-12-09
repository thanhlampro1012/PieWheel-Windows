//! Icon khay hệ thống (tray) với menu tối giản: phiên bản, Studio, config.json, Thoát.

use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR,
    NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, SetForegroundWindow,
    TrackPopupMenu, IDI_APPLICATION, MF_GRAYED, MF_SEPARATOR, MF_STRING, SW_SHOWNORMAL,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAY: u32 = WM_APP + 10;
pub const CMD_QUIT: usize = 1001;
pub const CMD_CONFIG: usize = 1002;
pub const CMD_STUDIO: usize = 1003;
pub const CMD_LOG: usize = 1004;

fn copy_wide(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().collect();
    let n = w.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&w[..n]);
    dst[n] = 0;
}

/// Hiện thông báo balloon / toast cạnh khay hệ thống.
pub fn balloon(hwnd: HWND, title: &str, body: &str, error: bool) {
    let mut d = data(hwnd);
    d.uFlags = NIF_INFO;
    copy_wide(&mut d.szInfoTitle, title);
    copy_wide(&mut d.szInfo, body);
    d.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

/// Mở file cấu hình bằng Notepad.
pub fn open_config() {
    open_in_notepad(crate::config::config_file_path());
}

/// Mở file chữ bằng Notepad (chưa có file thì Notepad hỏi tạo mới).
pub fn open_in_notepad(path: &std::path::Path) {
    let path: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("notepad.exe"),
            windows::core::PCWSTR(path.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

pub fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() };
    copy_wide(&mut d.szTip, "PieWheel — Giữ CapsLock để mở");
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
    }
}

pub fn remove(hwnd: HWND) {
    let d = data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
    }
}

/// Hiện menu chuột phải; trả về lệnh được chọn (0 nếu đóng menu).
pub fn show_menu(hwnd: HWND, vi: bool) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let title: Vec<u16> = format!("PieWheel v{}\0", env!("CARGO_PKG_VERSION"))
            .encode_utf16()
            .collect();
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            windows::core::PCWSTR(title.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let studio = if vi {
            w!("Studio — cài đặt…")
        } else {
            w!("Studio — settings…")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_STUDIO, studio);
        let cfg_label = if vi {
            w!("Mở config.json")
        } else {
            w!("Open config.json")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_CONFIG, cfg_label);
        let log_label = if vi {
            w!("Nhật ký nộp bài")
        } else {
            w!("Submission log")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_LOG, log_label);
        let quit = if vi { w!("Thoát") } else { w!("Quit") };
        let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, quit);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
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
        cmd.0 as usize
    }
}
