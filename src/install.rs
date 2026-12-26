//! Cài đặt / gỡ cài đặt cho riêng người dùng hiện tại (không cần quyền admin).
//!
//! - Cài vào `%LOCALAPPDATA%\Programs\PieWheel\PieWheel.exe`.
//! - Shortcut Start Menu: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\PieWheel.lnk`.
//! - Mục gỡ cài đặt trong Settings → Apps: `HKCU\…\Uninstall\PieWheel` (gọi `--uninstall`).
//! - Bật "Khởi động cùng Windows" trỏ tới bản đã cài.
//!
//! Vẫn chỉ 1 file .exe: chạy file tải về → hỏi "Cài vào máy?", chọn No = chạy portable.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0,
    WPARAM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MessageBoxW, PostMessageW, IDYES, MB_ICONERROR, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, WM_CLOSE,
};

pub const EXE_NAME: &str = "PieWheel.exe";
/// Bản thứ 2 được mở khi đã có PieWheel chạy → nhờ bản đang chạy mở Studio.
pub const PW_ACTIVATE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 42;
const MUTEX: PCWSTR = w!("Local\\PieWheel_SingleInstance");
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PieWheel";
/// `CREATE_NO_WINDOW`: chạy `cmd.exe` không hiện cửa sổ đen.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn env_dir(var: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn install_dir() -> PathBuf {
    env_dir("LOCALAPPDATA").join("Programs").join("PieWheel")
}

pub fn installed_exe() -> PathBuf {
    install_dir().join(EXE_NAME)
}

pub fn shortcut_path() -> PathBuf {
    env_dir("APPDATA")
        .join("Microsoft\\Windows\\Start Menu\\Programs")
        .join("PieWheel.lnk")
}

/// So 2 đường dẫn Windows (không phân biệt hoa thường, `/` = `\`).
pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

/// Đang chạy chính bản đã cài?
pub fn is_installed_copy() -> bool {
    std::env::current_exe()
        .map(|e| same_path(&e, &installed_exe()))
        .unwrap_or(false)
}

pub fn is_installed() -> bool {
    installed_exe().exists()
}

/// Giữ mutex single-instance; `wait_ms` > 0 = chờ bản khác thoát (khi cài / cập nhật).
/// `None` = đang có bản khác chạy.
pub fn acquire_instance(wait_ms: u32) -> Option<HANDLE> {
    unsafe {
        let m = CreateMutexW(None, true, MUTEX).ok()?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Some(m);
        }
        let r = WaitForSingleObject(m, wait_ms);
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            Some(m)
        } else {
            let _ = CloseHandle(m);
            None
        }
    }
}

fn release_instance(m: HANDLE) {
    unsafe {
        let _ = ReleaseMutex(m);
        let _ = CloseHandle(m);
    }
}

/// Đã có PieWheel chạy: cho nó quyền đưa cửa sổ lên trước rồi nhờ nó mở Studio
/// (bấm mở app lần nữa không còn "không có gì xảy ra").
pub fn activate_running() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("PieWheelOverlay"), w!("PieWheel")) {
            let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
            let _ = PostMessageW(h, PW_ACTIVATE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Đóng PieWheel đang chạy (mọi phiên bản đều thoát khi nhận `WM_CLOSE`) rồi chờ nó thoát.
/// Gửi lại mỗi 250 ms: bản kia có thể vừa khởi động, chưa kịp tạo cửa sổ.
fn close_running(wait_ms: u32) -> bool {
    let step = 250;
    for _ in 0..=(wait_ms / step) {
        unsafe {
            if let Ok(h) = FindWindowW(w!("PieWheelOverlay"), w!("PieWheel")) {
                let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(m) = acquire_instance(step) {
            release_instance(m);
            return true;
        }
    }
    false
}

fn reg_key(path: &str) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(|e| e.message())?;
    }
    Ok(key)
}

fn set_sz(key: HKEY, name: &str, val: &str) {
    let v = HSTRING::from(val);
    unsafe {
        let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, (v.len() + 1) * 2);
        let _ = RegSetValueExW(key, &HSTRING::from(name), 0, REG_SZ, Some(bytes));
    }
}

fn set_dword(key: HKEY, name: &str, val: u32) {
    unsafe {
        let _ = RegSetValueExW(
            key,
            &HSTRING::from(name),
            0,
            REG_DWORD,
            Some(&val.to_le_bytes()),
        );
    }
}

/// Giá trị ghi vào mục Uninstall (tách riêng để test).
pub fn uninstall_values(exe: &Path, version: &str, size_kb: u32) -> Vec<(&'static str, String)> {
    let exe_s = exe.to_string_lossy().to_string();
    let dir = exe
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();
    vec![
        ("DisplayName", "PieWheel".into()),
        ("DisplayVersion", version.into()),
        ("Publisher", "PieWheel".into()),
        ("DisplayIcon", format!("{exe_s},0")),
        ("InstallLocation", dir),
        ("UninstallString", format!("\"{exe_s}\" --uninstall")),
        (
            "QuietUninstallString",
            format!("\"{exe_s}\" --uninstall --quiet"),
        ),
        (
            "URLInfoAbout",
            format!("https://github.com/{}", crate::update::REPO),
        ),
        ("EstimatedSize", size_kb.to_string()),
    ]
}

fn write_uninstall_entry(exe: &Path) -> Result<(), String> {
    let size_kb = std::fs::metadata(exe)
        .map(|m| (m.len() / 1024) as u32)
        .unwrap_or(0);
    let key = reg_key(UNINSTALL_KEY)?;
    for (name, val) in uninstall_values(exe, env!("CARGO_PKG_VERSION"), size_kb) {
        if name == "EstimatedSize" {
            set_dword(key, name, size_kb);
        } else {
            set_sz(key, name, &val);
        }
    }
    set_dword(key, "NoModify", 1);
    set_dword(key, "NoRepair", 1);
    unsafe {
        let _ = RegCloseKey(key);
    }
    Ok(())
}

fn create_shortcut(lnk: &Path, target: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        sl.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            sl.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        sl.SetDescription(w!("PieWheel — vòng tròn tiện ích"))?;
        let pf: IPersistFile = sl.cast()?;
        pf.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

/// Cài bản đang chạy vào máy. `close_other` = đóng PieWheel khác đang chạy trước khi chép
/// (false khi gọi từ menu khay: chính tiến trình này là bản đang chạy).
pub fn install(close_other: bool) -> Result<PathBuf, String> {
    let src = std::env::current_exe().map_err(|e| e.to_string())?;
    let dst = installed_exe();
    std::fs::create_dir_all(install_dir()).map_err(|e| e.to_string())?;
    if !same_path(&src, &dst) {
        if close_other && !close_running(8000) {
            return Err("PieWheel đang chạy, chưa tắt được".into());
        }
        // File cũ có thể còn bị khoá một lúc sau khi tiến trình thoát → thử lại vài lần.
        let mut last = String::new();
        let ok = (0..10).any(|_| match std::fs::copy(&src, &dst) {
            Ok(_) => true,
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(300));
                false
            }
        });
        if !ok {
            return Err(format!("Không chép được file: {last}"));
        }
    }
    let lnk = shortcut_path();
    if let Some(d) = lnk.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Err(e) = create_shortcut(&lnk, &dst) {
        crate::log_line(&format!("Cài đặt: không tạo được shortcut: {e}"));
    }
    write_uninstall_entry(&dst)?;
    crate::autostart::set_for(&dst)?;
    crate::log_line(&format!(
        "Đã cài v{} vào {}",
        env!("CARGO_PKG_VERSION"),
        dst.display()
    ));
    Ok(dst)
}

/// Chạy `exe` với tham số (tiến trình mới, không chờ).
pub fn launch(exe: &Path, args: &[&str]) -> Result<(), String> {
    std::process::Command::new(exe)
        .args(args)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn ask(text: &str) -> bool {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("PieWheel"),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        ) == IDYES
    }
}

pub fn info(text: &str, error: bool) {
    let icon = if error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("PieWheel"),
            icon | MB_SETFOREGROUND,
        );
    }
}

/// Câu hỏi khi chạy file tải về (chưa phải bản đã cài).
pub fn prompt_text(vi: bool, already: bool) -> &'static str {
    match (vi, already) {
        (true, false) => {
            "Cài PieWheel vào máy?\n\n\
             • Có trong Start Menu, gỡ được ở Settings → Apps\n\
             • Tự khởi động cùng Windows, tự cập nhật bản mới\n\n\
             Chọn No để chạy bản portable (không cài)."
        }
        (true, true) => {
            "Máy đã cài PieWheel.\n\nThay bản đã cài bằng file này?\n\
             Chọn No để chạy file này ở dạng portable."
        }
        (false, false) => {
            "Install PieWheel on this PC?\n\n\
             • Start Menu shortcut, uninstall from Settings → Apps\n\
             • Starts with Windows, updates itself\n\n\
             Choose No to run it portable (no install)."
        }
        (false, true) => {
            "PieWheel is already installed.\n\nReplace the installed copy with this file?\n\
             Choose No to run this file portable."
        }
    }
}

/// Lệnh `cmd.exe` tự xoá thư mục cài sau khi tiến trình hiện tại thoát.
/// Truyền đường dẫn qua biến môi trường `PW_RM_DIR` để tránh chèn lệnh qua ký tự đặc biệt.
fn build_self_delete_cmd(dir: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("cmd.exe");
    cmd.env("PW_RM_DIR", dir)
        .raw_arg(r#"/d /c ping -n 3 127.0.0.1 >nul & rd /s /q "%PW_RM_DIR%""#)
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn should_log_after_uninstall(wipe: bool) -> bool {
    !wipe
}

/// `--uninstall [--quiet]`: gỡ shortcut, mục Settings → Apps, tự khởi động, thư mục cài.
/// Trả về exit code.
pub fn uninstall(vi: bool, quiet: bool) -> i32 {
    let t = |v: &'static str, e: &'static str| if vi { v } else { e };
    if !quiet && !ask(t("Gỡ cài đặt PieWheel?", "Uninstall PieWheel?")) {
        return 0;
    }
    if !close_running(8000) {
        if !quiet {
            info(
                t(
                    "PieWheel đang chạy, chưa tắt được. Thoát PieWheel ở khay rồi thử lại.",
                    "PieWheel is still running. Quit it from the tray and try again.",
                ),
                true,
            );
        }
        return 2;
    }
    let _ = crate::autostart::set(false);
    let _ = std::fs::remove_file(shortcut_path());
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY));
    }
    let wipe = !quiet
        && ask(t(
            "Xoá luôn cài đặt cá nhân (profiles, config, nhật ký)?\n\nChọn No để giữ lại nếu sau này cài lại.",
            "Also delete your settings (profiles, config, logs)?\n\nChoose No to keep them for a reinstall.",
        ));
    if wipe {
        let _ = std::fs::remove_dir_all(crate::config::app_data_dir());
    }
    let dir = install_dir();
    let inside = std::env::current_exe()
        .map(|e| e.starts_with(&dir))
        .unwrap_or(false);
    if inside {
        // Không xoá được file .exe đang chạy → nhờ cmd xoá sau khi tiến trình này thoát.
        let _ = build_self_delete_cmd(&dir).spawn();
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
    if should_log_after_uninstall(wipe) {
        crate::log_line("Đã gỡ cài đặt PieWheel");
    }
    if !quiet {
        info(t("Đã gỡ PieWheel.", "PieWheel was uninstalled."), false);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_compare_loosely() {
        assert!(same_path(
            Path::new(r"C:\Users\A\AppData\Local\Programs\PieWheel\PieWheel.exe"),
            Path::new("c:/users/a/appdata/local/programs/piewheel/piewheel.EXE"),
        ));
        assert!(!same_path(Path::new(r"C:\a.exe"), Path::new(r"C:\b.exe")));
        assert!(installed_exe().ends_with(r"Programs\PieWheel\PieWheel.exe"));
        assert!(shortcut_path().ends_with(r"Start Menu\Programs\PieWheel.lnk"));
    }

    #[test]
    fn uninstall_entry_values() {
        let exe = Path::new(r"C:\Users\A\AppData\Local\Programs\PieWheel\PieWheel.exe");
        let v = uninstall_values(exe, "2.3.0", 720);
        let get = |k: &str| v.iter().find(|(n, _)| *n == k).map(|(_, s)| s.as_str());
        assert_eq!(get("DisplayVersion"), Some("2.3.0"));
        assert_eq!(
            get("UninstallString"),
            Some(r#""C:\Users\A\AppData\Local\Programs\PieWheel\PieWheel.exe" --uninstall"#)
        );
        assert_eq!(
            get("InstallLocation"),
            Some(r"C:\Users\A\AppData\Local\Programs\PieWheel")
        );
        assert!(get("QuietUninstallString")
            .unwrap()
            .ends_with("--uninstall --quiet"));
    }

    #[test]
    fn prompts_exist() {
        for vi in [true, false] {
            for already in [true, false] {
                assert!(prompt_text(vi, already).len() > 20);
            }
        }
    }

    #[test]
    fn self_delete_uses_env_var_and_wipe_skips_log() {
        let tricky = Path::new(r#"C:\Users\A & calc\AppData\Local\Programs\PieWheel"#);
        let cmd = build_self_delete_cmd(tricky);
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs
            .iter()
            .any(|(k, v)| *k == "PW_RM_DIR" && *v == Some(tricky.as_os_str())));
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        assert!(joined.contains("%PW_RM_DIR%"), "{joined}");
        assert!(!joined.contains("calc"), "{joined}");
        assert!(!should_log_after_uninstall(true));
        assert!(should_log_after_uninstall(false));
    }
}
