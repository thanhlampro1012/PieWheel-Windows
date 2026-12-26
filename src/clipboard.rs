//! Đọc/ghi clipboard dạng chữ + gửi Ctrl+C / Ctrl+V (pattern từ Dynamic-Island-Windows).

use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_APPS, VK_C, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP, VK_MENU, VK_NEXT, VK_PRIOR, VK_RIGHT,
    VK_RWIN, VK_SHIFT, VK_SNAPSHOT, VK_UP, VK_V, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};

const CF_UNICODETEXT: u32 = 13;
/// Giới hạn đọc 4 MB chữ để tránh treo khi clipboard quá lớn.
const MAX_UNITS: usize = 2 * 1024 * 1024;

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Mở clipboard, thử lại vài lần vì app khác có thể đang giữ nó.
fn open() -> Option<Guard> {
    for _ in 0..12 {
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return Some(Guard);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    None
}

pub fn read_text() -> Option<String> {
    unsafe {
        let _g = open()?;
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        if handle.is_invalid() {
            return None;
        }
        let hg = HGLOBAL(handle.0);
        let ptr = GlobalLock(hg) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while len < MAX_UNITS && *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(hg);
        Some(text)
    }
}

/// Ghi chữ thuần vào clipboard (xoá mọi định dạng khác như HTML/RTF).
pub fn write_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else {
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        let Some(_g) = open() else {
            let _ = GlobalFree(hmem);
            return false;
        };
        if EmptyClipboard().is_err() {
            let _ = GlobalFree(hmem);
            return false;
        }
        // Thành công → hệ thống sở hữu vùng nhớ, không được free.
        if SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_err() {
            let _ = GlobalFree(hmem);
            return false;
        }
        true
    }
}

/// Phím "mở rộng" (mũi tên, Home/End, Ins/Del, Win phải, media…) cần cờ
/// `KEYEVENTF_EXTENDEDKEY`, nếu không vài app hiểu nhầm thành phím số bên phải.
fn is_extended(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_RWIN
            | VK_LWIN
            | VK_APPS
            | VK_SNAPSHOT
            | VK_MEDIA_PLAY_PAUSE
            | VK_MEDIA_NEXT_TRACK
            | VK_MEDIA_PREV_TRACK
            | VK_MEDIA_STOP
            | VK_VOLUME_UP
            | VK_VOLUME_DOWN
            | VK_VOLUME_MUTE
    )
}

fn key(vk: VIRTUAL_KEY, mut flags: KEYBD_EVENT_FLAGS) -> INPUT {
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// Gửi tổ hợp phím: nhấn lần lượt `mods`, bấm `vk`, rồi nhả theo thứ tự ngược.
pub fn send_combo(mods: &[VIRTUAL_KEY], vk: VIRTUAL_KEY) {
    let up = KEYEVENTF_KEYUP;
    let mut inputs: Vec<INPUT> = mods.iter().map(|m| key(*m, Default::default())).collect();
    inputs.push(key(vk, Default::default()));
    inputs.push(key(vk, up));
    inputs.extend(mods.iter().rev().map(|m| key(*m, up)));
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn send_ctrl(vk: VIRTUAL_KEY) {
    send_combo(&[VK_CONTROL], vk);
}

/// Chờ người dùng nhả Alt/Shift/Ctrl/Win (tối đa ~1s) để Ctrl+C không biến thành Ctrl+Alt+C.
pub fn wait_modifiers_released() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1000) {
        let held = [VK_MENU, VK_SHIFT, VK_CONTROL, VK_LWIN, VK_RWIN]
            .iter()
            .any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
        if !held {
            return;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Copy đoạn đang bôi đen ở cửa sổ đang focus. `None` nếu không có gì được chọn.
pub fn copy_selection() -> Option<String> {
    let seq = unsafe { GetClipboardSequenceNumber() };
    send_ctrl(VK_C);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        std::thread::sleep(Duration::from_millis(20));
        if unsafe { GetClipboardSequenceNumber() } != seq {
            // Cho app nguồn ghi xong mọi định dạng.
            std::thread::sleep(Duration::from_millis(30));
            return read_text();
        }
    }
    None
}

/// Số thứ tự thay đổi hiện tại của clipboard Windows (tăng mỗi khi app nào đó ghi).
pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Ghi chữ vào clipboard và trả về `sequence_number` ngay sau khi ghi.
pub fn write_text_seq(text: &str) -> Option<u32> {
    write_text(text).then(sequence_number)
}

/// Chỉ khôi phục clipboard cũ khi có dữ liệu cũ và chưa có app/người dùng nào copy đè lên.
pub fn should_restore(expected_seq: u32, current_seq: u32, prior: Option<&str>) -> bool {
    prior.is_some() && expected_seq == current_seq
}

/// Khôi phục chữ clipboard cũ nếu clipboard vẫn đang giữ đúng chuỗi tạm (`expected_seq`).
pub fn restore_if_unchanged(expected_seq: u32, prior: Option<&str>) -> bool {
    let current = sequence_number();
    if let Some(prev) = prior.filter(|_| should_restore(expected_seq, current, prior)) {
        write_text(prev)
    } else {
        false
    }
}

/// Ghi chữ vào clipboard rồi dán vào cửa sổ đang focus.
pub fn paste_text(text: &str) -> bool {
    if !write_text(text) {
        return false;
    }
    std::thread::sleep(Duration::from_millis(30));
    send_ctrl(VK_V);
    true
}

/// Ghi chữ tạm, gửi Ctrl+V, chờ app đích dán xong (`delay_ms`) rồi khôi phục clipboard cũ nếu chưa đổi.
pub fn paste_and_restore(text: &str, prior: Option<&str>, delay_ms: u64) -> bool {
    let Some(seq) = write_text_seq(text) else {
        return false;
    };
    std::thread::sleep(Duration::from_millis(30));
    send_ctrl(VK_V);
    if prior.is_some() {
        std::thread::sleep(Duration::from_millis(delay_ms));
        restore_if_unchanged(seq, prior);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_keys_flagged() {
        let flags = |vk| unsafe { key(vk, Default::default()).Anonymous.ki.dwFlags };
        assert!(flags(VK_LEFT).contains(KEYEVENTF_EXTENDEDKEY));
        assert!(flags(VK_MEDIA_PLAY_PAUSE).contains(KEYEVENTF_EXTENDEDKEY));
        assert!(!flags(VK_C).contains(KEYEVENTF_EXTENDEDKEY));
        let up = unsafe { key(VK_UP, KEYEVENTF_KEYUP).Anonymous.ki.dwFlags };
        assert!(up.contains(KEYEVENTF_KEYUP) && up.contains(KEYEVENTF_EXTENDEDKEY));
    }

    #[test]
    fn clipboard_restore_guard() {
        assert!(should_restore(42, 42, Some("old text")));
        // Người dùng vừa copy thứ khác trong lúc chờ → không ghi đè mất.
        assert!(!should_restore(42, 43, Some("old text")));
        // Trước đó clipboard không có chữ → không cần khôi phục.
        assert!(!should_restore(42, 42, None));
    }
}
