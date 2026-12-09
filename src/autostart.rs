//! "Khởi động cùng Windows": giá trị `PieWheel` trong
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (không cần quyền admin).

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: PCWSTR = w!("PieWheel");

/// Lệnh ghi vào registry: đường dẫn exe trong ngoặc kép (đường dẫn có dấu cách vẫn chạy).
pub fn command_for(exe: &str) -> String {
    format!("\"{exe}\"")
}

fn open(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    let mut key = HKEY::default();
    let r = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            access,
            None,
            &mut key,
            None,
        )
    };
    r.is_ok().then_some(key)
}

pub fn is_enabled() -> bool {
    let Some(key) = open(KEY_QUERY_VALUE) else {
        return false;
    };
    let found = unsafe { RegQueryValueExW(key, VALUE, None, None, None, None).is_ok() };
    unsafe {
        let _ = RegCloseKey(key);
    }
    found
}

pub fn set(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        return set_for(&exe);
    }
    let key = open(KEY_SET_VALUE).ok_or("Không mở được registry Run")?;
    let r = unsafe {
        match RegDeleteValueW(key, VALUE) {
            // Chưa từng bật → coi như xong.
            e if e.0 == 2 => windows::Win32::Foundation::ERROR_SUCCESS,
            e => e,
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    r.ok().map_err(|e| e.message())
}

/// Bật tự khởi động, trỏ tới `exe` (vd bản đã cài trong `%LOCALAPPDATA%\Programs`).
pub fn set_for(exe: &std::path::Path) -> Result<(), String> {
    let key = open(KEY_SET_VALUE).ok_or("Không mở được registry Run")?;
    let cmd = HSTRING::from(command_for(&exe.to_string_lossy()));
    let r = unsafe {
        // REG_SZ: UTF-16 kèm `\0` cuối.
        let bytes = std::slice::from_raw_parts(
            cmd.as_ptr() as *const u8,
            (cmd.len() + 1) * std::mem::size_of::<u16>(),
        );
        RegSetValueExW(key, VALUE, 0, REG_SZ, Some(bytes))
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    r.ok().map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted() {
        assert_eq!(
            command_for(r"C:\Program Files\PieWheel\piewheel.exe"),
            r#""C:\Program Files\PieWheel\piewheel.exe""#
        );
    }
}
