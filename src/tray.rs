//! Icon khay hệ thống (tray) với menu tối giản: phiên bản, Studio, config.json, Thoát.

use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR,
    NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics,
    LoadIconW, SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, SM_CXSMICON, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAY: u32 = WM_APP + 10;
pub const CMD_QUIT: usize = 1001;
pub const CMD_CONFIG: usize = 1002;
pub const CMD_STUDIO: usize = 1003;
pub const CMD_LOG: usize = 1004;
pub const CMD_EXPORT: usize = 1005;
pub const CMD_IMPORT: usize = 1006;
pub const CMD_SUBMITTED: usize = 1007;
pub const CMD_UPDATE: usize = 1008;
pub const CMD_APPLOG: usize = 1009;
pub const CMD_INSTALL: usize = 1010;
pub const CMD_ABOUT: usize = 1012;
pub const CMD_TUTORIAL: usize = 1011;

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

/// Mở thư mục bằng Explorer.
pub fn open_folder(path: &std::path::Path) {
    let path: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            windows::core::PCWSTR(path.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Hộp thoại chọn file `.json` (lưu hoặc mở).
pub fn file_dialog(owner: HWND, save: bool, title: &str) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut buf = [0u16; 1024];
    if save {
        let name: Vec<u16> = "PieWheel_profiles.json".encode_utf16().collect();
        buf[..name.len()].copy_from_slice(&name);
    }
    let filter: Vec<u16> = "JSON (*.json)\0*.json\0\0".encode_utf16().collect();
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: windows::core::PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: windows::core::PCWSTR(title.as_ptr()),
        lpstrDefExt: w!("json"),
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if !ok.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]).into())
}

/// Xuất profile hiện có ra file `.json` để sao lưu / chia sẻ.
pub fn export_profiles(owner: HWND, vi: bool) {
    let title = if vi {
        "Xuất profiles"
    } else {
        "Export profiles"
    };
    let Some(path) = file_dialog(owner, true, title) else {
        return;
    };
    let cfg = crate::config::load_config();
    match crate::profiles::export(&path, &cfg.profiles) {
        Ok(()) => balloon(owner, title, &path.to_string_lossy(), false),
        Err(e) => balloon(owner, title, &e, true),
    }
}

pub fn confirm_import(list: &[crate::profiles::Profile], vi: bool) -> bool {
    crate::profiles::import_warning(list, vi).is_none_or(|text| crate::install::ask(&text))
}

/// Nhập profile từ file `.json` (thay danh sách hiện tại). `true` = đã đổi cấu hình.
pub fn import_profiles(owner: HWND, vi: bool) -> bool {
    let title = if vi {
        "Nhập profiles"
    } else {
        "Import profiles"
    };
    let Some(path) = file_dialog(owner, false, title) else {
        return false;
    };
    match crate::profiles::import(&path) {
        Ok(list) if !confirm_import(&list, vi) => false,
        Ok(list) => {
            let mut cfg = crate::config::load_config();
            let names = list
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            cfg.profiles = list;
            cfg.active_profile = 0;
            match crate::config::save_config(&cfg) {
                Ok(()) => {
                    balloon(owner, title, &names, false);
                    true
                }
                Err(e) => {
                    balloon(owner, title, &e, true);
                    false
                }
            }
        }
        Err(e) => {
            balloon(owner, title, &e, true);
            false
        }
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

/// Icon PieWheel hiện tại (theo màu accent); tạo lại khi accent đổi.
static ICON: std::sync::Mutex<Option<(u32, isize)>> = std::sync::Mutex::new(None);

fn icon() -> HICON {
    let accent = crate::theme::accent_rgb();
    let Ok(mut cur) = ICON.lock() else {
        return HICON::default();
    };
    if let Some((a, h)) = *cur {
        if a == accent {
            return HICON(h as *mut _);
        }
    }
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    let Some(new) = crate::appicon::create(size, accent) else {
        return unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() };
    };
    if let Some((_, old)) = cur.replace((accent, new.0 as isize)) {
        unsafe {
            let _ = DestroyIcon(HICON(old as *mut _));
        }
    }
    new
}

/// Cập nhật icon tray (vd sau khi đổi màu accent theo Island).
pub fn refresh_icon(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON;
    d.hIcon = icon();
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

pub fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = icon();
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
        let tour = if vi {
            w!("Hướng dẫn sử dụng")
        } else {
            w!("Quick tour")
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_TUTORIAL, tour);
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
        let has_dir = crate::submit_pro::last_folder(&crate::submit_pro::log_path()).is_some();
        let dir_label = if vi {
            w!("Mở thư mục _DaNop (lần nộp gần nhất)")
        } else {
            w!("Open _DaNop folder (last submit)")
        };
        let flags = if has_dir {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(menu, flags, CMD_SUBMITTED, dir_label);
        let (ex, im) = if vi {
            (w!("Xuất profiles…"), w!("Nhập profiles…"))
        } else {
            (w!("Export profiles…"), w!("Import profiles…"))
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXPORT, ex);
        let _ = AppendMenuW(menu, MF_STRING, CMD_IMPORT, im);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let (up, applog) = if vi {
            (w!("Kiểm tra bản mới…"), w!("Nhật ký PieWheel (báo lỗi)"))
        } else {
            (w!("Check for updates…"), w!("PieWheel log (bug reports)"))
        };
        let _ = AppendMenuW(menu, MF_STRING, CMD_UPDATE, up);
        if !crate::install::is_installed_copy() {
            let inst = if vi {
                w!("Cài đặt vào máy…")
            } else {
                w!("Install on this PC…")
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_INSTALL, inst);
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_ABOUT,
            if vi {
                w!("Giới thiệu và kết nối Island")
            } else {
                w!("About and Island connection")
            },
        );
        let _ = AppendMenuW(menu, MF_STRING, CMD_APPLOG, applog);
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
