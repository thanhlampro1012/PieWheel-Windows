//! Nhận diện loại app của cửa sổ đích để cánh 6h tự đổi hành động theo ngữ cảnh.

#[cfg(windows)]
use crate::explorer;
#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HWND};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    /// File Explorer → Nộp bài.
    Explorer,
    /// Chrome / Edge / Cốc Cốc / Firefox… → Copy link tab.
    Browser,
    /// VS Code (và bản fork) → Format document.
    Code,
    /// App khác → Kính lúp.
    Other,
}

/// Phân loại theo tên file `.exe` (không phân biệt hoa/thường).
pub fn classify(exe: &str) -> AppKind {
    let exe = exe.to_ascii_lowercase();
    match exe.as_str() {
        "explorer.exe" => AppKind::Explorer,
        // `browser.exe` = Cốc Cốc (rất phổ biến ở Việt Nam).
        "chrome.exe" | "msedge.exe" | "brave.exe" | "firefox.exe" | "opera.exe" | "vivaldi.exe"
        | "browser.exe" | "arc.exe" | "zen.exe" => AppKind::Browser,
        "code.exe" | "code - insiders.exe" | "vscodium.exe" | "cursor.exe" | "windsurf.exe" => {
            AppKind::Code
        }
        _ => AppKind::Other,
    }
}

/// Tên file `.exe` của process sở hữu cửa sổ.
#[cfg(windows)]
pub fn exe_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_string)
    }
}

#[cfg(windows)]
pub fn detect(hwnd: HWND) -> AppKind {
    // Explorer nhận theo class cửa sổ (process explorer.exe còn sở hữu cả taskbar/desktop).
    if explorer::is_explorer(hwnd) {
        return AppKind::Explorer;
    }
    match exe_name(hwnd).map(|n| classify(&n)) {
        Some(AppKind::Explorer) | None => AppKind::Other,
        Some(k) => k,
    }
}

/// Bỏ đuôi tên trình duyệt khỏi tiêu đề cửa sổ ("Trang X - Google Chrome" → "Trang X").
pub fn page_title(window_title: &str) -> String {
    const SUFFIXES: [&str; 8] = [
        " - Google Chrome",
        " - Microsoft\u{200b} Edge",
        " - Microsoft Edge",
        " — Mozilla Firefox",
        " - Mozilla Firefox",
        " - Brave",
        " - Cốc Cốc",
        " - Opera",
    ];
    let mut t = window_title.trim();
    for s in SUFFIXES {
        if let Some(rest) = t.strip_suffix(s) {
            t = rest;
            break;
        }
    }
    t.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_known_apps() {
        assert_eq!(classify("chrome.exe"), AppKind::Browser);
        assert_eq!(classify("MSEDGE.EXE"), AppKind::Browser);
        assert_eq!(classify("browser.exe"), AppKind::Browser);
        assert_eq!(classify("Code.exe"), AppKind::Code);
        assert_eq!(classify("Code - Insiders.exe"), AppKind::Code);
        assert_eq!(classify("explorer.exe"), AppKind::Explorer);
        assert_eq!(classify("WINWORD.EXE"), AppKind::Other);
    }

    #[test]
    fn strips_browser_suffix() {
        assert_eq!(page_title("GitHub - Google Chrome"), "GitHub");
        assert_eq!(
            page_title("Docs - Personal - Microsoft Edge"),
            "Docs - Personal"
        );
        assert_eq!(page_title("Bài giảng - Cốc Cốc"), "Bài giảng");
        assert_eq!(page_title("Notepad"), "Notepad");
    }

    #[cfg(windows)]
    #[test]
    fn exe_name_of_own_window() {
        // Cửa sổ không tồn tại → None, không panic.
        assert_eq!(exe_name(HWND(std::ptr::null_mut())), None);
    }

    #[cfg(windows)]
    #[test]
    fn taskbar_belongs_to_explorer() {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        // Máy CI có thể không có taskbar → bỏ qua.
        if let Ok(tb) = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) } {
            let name = exe_name(tb).unwrap().to_ascii_lowercase();
            assert_eq!(name, "explorer.exe");
            // Taskbar không phải cửa sổ File Explorer → không thành "Nộp bài".
            assert_eq!(detect(tb), AppKind::Other);
        }
    }
}
