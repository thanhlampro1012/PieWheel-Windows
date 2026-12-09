//! Đọc danh sách file đang chọn trong cửa sổ File Explorer qua COM `IShellWindows`.
//!
//! Windows 11 có tab trong Explorer: nhiều tab dùng chung 1 HWND cửa sổ, nên phải tìm
//! đúng tab đang hiện (`ShellTabWindowClass` đầu tiên theo thứ tự z-order).

use std::path::PathBuf;
use windows::core::{w, Interface, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDispatch, IServiceProvider,
    CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    IFolderView, IShellBrowser, IShellItem, IShellItemArray, IShellWindows, IWebBrowserApp,
    SID_STopLevelBrowser, ShellWindows, SIGDN_FILESYSPATH, SVGIO_SELECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetClassNameW, IsWindowVisible};

/// Cửa sổ có phải File Explorer không.
pub fn is_explorer(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    class == "CabinetWClass" || class == "ExploreWClass"
}

/// Khởi tạo COM cho thread hiện tại (STA), tự huỷ khi ra khỏi scope.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn new() -> Self {
        let ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        ComGuard(ok)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn item_path(item: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Tab đang hiện của Explorer (Windows 11): con `ShellTabWindowClass` đang visible.
/// Windows 10 không có tab → `None`.
fn visible_tab(top: HWND) -> Option<HWND> {
    let mut after = HWND::default();
    let mut first = None;
    for _ in 0..64 {
        let h = unsafe { FindWindowExW(top, after, w!("ShellTabWindowClass"), None) }.ok()?;
        if h.0.is_null() {
            break;
        }
        first.get_or_insert(h);
        if unsafe { IsWindowVisible(h) }.as_bool() {
            return Some(h);
        }
        after = h;
    }
    first
}

/// Lấy view (IFolderView) của tab đang hiện trong cửa sổ Explorer `top`.
fn active_view(top: HWND) -> Result<IFolderView, String> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)
            .map_err(|e| format!("ShellWindows: {e}"))?;
        let active_tab = visible_tab(top);
        let count = windows.Count().unwrap_or(0);
        let mut fallback: Option<IFolderView> = None;
        for i in 0..count {
            let Ok(disp) = windows.Item(&VARIANT::from(i)) else {
                continue;
            };
            let disp: IDispatch = disp;
            let Ok(app) = disp.cast::<IWebBrowserApp>() else {
                continue;
            };
            let Ok(h) = app.HWND() else { continue };
            if h.0 != top.0 as isize {
                continue;
            }
            let Ok(sp) = app.cast::<IServiceProvider>() else {
                continue;
            };
            let Ok(browser) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else {
                continue;
            };
            let Ok(view) = browser.QueryActiveShellView() else {
                continue;
            };
            let Ok(fv) = view.cast::<IFolderView>() else {
                continue;
            };
            match (active_tab, browser.GetWindow()) {
                (Some(tab), Ok(bw)) if bw == tab => return Ok(fv),
                (None, _) => return Ok(fv),
                _ => {
                    if fallback.is_none() {
                        fallback = Some(fv);
                    }
                }
            }
        }
        fallback.ok_or_else(|| "Không tìm thấy cửa sổ Explorer".to_string())
    }
}

/// Thư mục đang mở trong Explorer `top`. Cần COM ([`ComGuard`]).
pub fn current_folder(top: HWND) -> Result<PathBuf, String> {
    let fv = active_view(top)?;
    unsafe {
        let item: IShellItem = fv
            .GetFolder()
            .map_err(|_| "Không đọc được thư mục hiện tại".to_string())?;
        item_path(&item).ok_or_else(|| "Thư mục ảo (không có đường dẫn)".to_string())
    }
}

/// Danh sách đường dẫn đang được chọn trong Explorer `top`.
/// Cần gọi trên thread đã khởi tạo COM ([`ComGuard`]).
pub fn selected_paths(top: HWND) -> Result<Vec<PathBuf>, String> {
    let fv = active_view(top)?;
    unsafe {
        let arr: IShellItemArray = fv
            .Items(SVGIO_SELECTION)
            .map_err(|_| "Chưa chọn file nào".to_string())?;
        let n = arr.GetCount().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            if let Some(p) = arr.GetItemAt(i).ok().and_then(|it| item_path(&it)) {
                out.push(p);
            }
        }
        if out.is_empty() {
            return Err("Chưa chọn file nào".into());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{BOOL, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, PostMessageW, WM_CLOSE};

    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l.0 as *mut Vec<HWND>);
        if is_explorer(h) {
            v.push(h);
        }
        BOOL(1)
    }

    /// Test tích hợp: mở Explorer chọn sẵn 1 file rồi đọc lại selection qua COM.
    /// Chạy tay: `cargo test -- --ignored explorer`.
    #[test]
    #[ignore]
    fn reads_selection_from_real_explorer() {
        let dir = std::env::temp_dir().join(format!("pw_explorer_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bài nộp thử.txt");
        std::fs::write(&file, b"x").unwrap();
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", file.display()))
            .spawn()
            .and_then(|mut c| c.wait())
            .unwrap();
        let _com = ComGuard::new();
        let mut found = None;
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let mut wins: Vec<HWND> = Vec::new();
            unsafe {
                let _ = EnumWindows(Some(collect), LPARAM(&mut wins as *mut _ as isize));
            }
            for h in wins {
                if let Ok(p) = selected_paths(h) {
                    if p.iter().any(|x| x == &file) {
                        found = Some(h);
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        if let Some(h) = found {
            unsafe {
                let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            found.is_some(),
            "không đọc được file đang chọn trong Explorer"
        );
    }
}
