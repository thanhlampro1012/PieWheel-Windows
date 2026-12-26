//! Hook chuột/bàn phím cấp thấp (WH_MOUSE_LL / WH_KEYBOARD_LL).
//!
//! Hook phải trả về thật nhanh, nên nó chỉ đọc vài biến atomic, quyết định có "nuốt" sự kiện
//! hay không, rồi `PostMessage` về cửa sổ chính. Mọi logic nặng chạy ở message loop.

use crate::caps::{Caps, KeyAction, TimerAction};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CAPITAL, VK_ESCAPE, VK_MENU, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_EXTENDED, LLKHF_INJECTED, LLMHF_INJECTED, MSLLHOOKSTRUCT, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Mở vòng tròn. `lParam` = toạ độ con trỏ đóng gói (xem [`pack_point`]).
pub const PW_NUMBER: u32 = WM_APP + 65;
pub const PW_OPEN: u32 = WM_APP + 1;
/// Thả nút kích hoạt → chạy hành động đang trỏ.
pub const PW_RELEASE: u32 = WM_APP + 2;
/// Hủy (Esc / click trái).
pub const PW_CANCEL: u32 = WM_APP + 3;
/// Cuộn chuột khi vòng tròn đang mở. `wParam` = delta (i16).
pub const PW_WHEEL: u32 = WM_APP + 4;
/// Vừa nhấn CapsLock → message loop đặt timer `caps::HOLD_MS`.
pub const PW_CAPS_ARM: u32 = WM_APP + 5;
/// Cửa sổ foreground vừa đổi hoặc đổi kích thước → cập nhật cache fullscreen / app loại trừ ngoài hook.
pub const PW_FG_CHANGED: u32 = WM_APP + 8;

/// Ngưỡng kéo chuột phải (pixel) để chuyển từ click phải thường sang mở vòng chọn.
pub const FLICK_THRESHOLD: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Source {
    Mouse = 1,
    Key = 2,
    Caps = 3,
    Flick = 4,
}

/// Máy trạng thái thuần cho "Vẩy chuột phải" (tách riêng để kiểm thử đơn vị mọi chuyển trạng thái).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RightFlickState {
    origin: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlickEvent {
    Pass,
    Swallow,
    OpenAt(i32, i32),
    ReplayClick,
}

impl RightFlickState {
    pub const fn new() -> Self {
        Self { origin: None }
    }

    pub fn is_armed(&self) -> bool {
        self.origin.is_some()
    }

    pub fn on_rdown(
        &mut self,
        x: i32,
        y: i32,
        enabled: bool,
        can_open: bool,
        excluded: bool,
    ) -> FlickEvent {
        if enabled && can_open && !excluded {
            self.origin = Some((x, y));
            FlickEvent::Swallow
        } else {
            FlickEvent::Pass
        }
    }

    /// Khi kéo vượt `FLICK_THRESHOLD`, luôn xóa `origin` ngay (kể cả khi `try_open` thất bại sau đó)
    /// để không bao giờ kẹt trạng thái hoặc gửi nhầm click phải.
    pub fn on_move(&mut self, x: i32, y: i32) -> FlickEvent {
        let Some((ox, oy)) = self.origin else {
            return FlickEvent::Pass;
        };
        let dx = (x - ox) as f32;
        let dy = (y - oy) as f32;
        if dx.hypot(dy) >= FLICK_THRESHOLD {
            self.origin = None;
            FlickEvent::OpenAt(ox, oy)
        } else {
            FlickEvent::Pass
        }
    }

    pub fn on_rup(&mut self) -> FlickEvent {
        if self.origin.take().is_some() {
            FlickEvent::ReplayClick
        } else {
            FlickEvent::Pass
        }
    }
}

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
static KEY_HOOK: AtomicIsize = AtomicIsize::new(0);
static FG_EVENT_HOOK: AtomicIsize = AtomicIsize::new(0);
static LOC_EVENT_HOOK: AtomicIsize = AtomicIsize::new(0);
static FG_REFRESH_PENDING: AtomicBool = AtomicBool::new(false);
/// Cache trạng thái cửa sổ foreground — chỉ đọc atomic trong LL hook, không gọi Win32 chặn.
static FG_FULLSCREEN: AtomicBool = AtomicBool::new(false);
static FG_RIGHT_FLICK_EXCLUDED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static SOURCE: AtomicU8 = AtomicU8::new(0);
/// Chế độ "chạm nhanh": vòng tròn giữ nguyên mở, click trái để chọn.
static STICKY: AtomicBool = AtomicBool::new(false);
/// Đã nuốt sự kiện nhấn → phải nuốt luôn sự kiện thả tương ứng.
static NUMBER_KEYS: AtomicU8 = AtomicU8::new(0);
static SWALLOW_LUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_RUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_QUP: AtomicBool = AtomicBool::new(false);

pub static CFG_RIGHT_FLICK: AtomicBool = AtomicBool::new(false);
thread_local! {
    static FLICK: std::cell::Cell<RightFlickState> = const { std::cell::Cell::new(RightFlickState::new()) };
}
pub static CFG_CAPS: AtomicBool = AtomicBool::new(true);
pub static CFG_ALT_RIGHT: AtomicBool = AtomicBool::new(false);
pub static CFG_ALT_Q: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Hook LL chạy trên chính thread đã cài nó (thread chính) → thread_local là đủ.
    static CAPS: RefCell<Caps> = RefCell::new(Caps::default());
}
pub static CFG_FULLSCREEN_GUARD: AtomicBool = AtomicBool::new(true);

const VK_Q: u32 = 0x51;
/// Phím ảo chưa gán (0xE8) — bấm giả để chặn Alt mở thanh menu của app (giống "menu mask key").
const VK_MASK: u16 = 0xE8;

/// Đóng gói toạ độ màn hình (có thể âm) vào LPARAM.
pub fn pack_point(x: i32, y: i32) -> isize {
    (((y as u16 as u32) << 16) | (x as u16 as u32)) as isize
}

pub fn unpack_point(l: isize) -> (i32, i32) {
    let v = l as u32;
    (
        (v & 0xffff) as u16 as i16 as i32,
        (v >> 16) as u16 as i16 as i32,
    )
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Đánh dấu vòng tròn đã đóng (gọi từ message loop).
pub fn set_inactive() {
    ACTIVE.store(false, Ordering::Release);
    SOURCE.store(0, Ordering::Release);
    STICKY.store(false, Ordering::Release);
}

/// Chuyển sang chế độ chạm nhanh (thả quá nhanh khi chưa hất).
pub fn set_sticky() {
    STICKY.store(true, Ordering::Release);
}

fn sticky() -> bool {
    STICKY.load(Ordering::Acquire)
}

/// Dùng cho chế độ self-test: mở vòng tròn mà không cần hook.
pub fn set_active(src: Source) {
    ACTIVE.store(true, Ordering::Release);
    SOURCE.store(src as u8, Ordering::Release);
}

pub fn source() -> u8 {
    SOURCE.load(Ordering::Acquire)
}

fn source_is(src: Source) -> bool {
    SOURCE.load(Ordering::Acquire) == src as u8
}

fn post(msg: u32, w: usize, l: isize) {
    let h = MAIN_HWND.load(Ordering::Acquire);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), msg, WPARAM(w), LPARAM(l));
        }
    }
}

fn alt_down() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU.0 as i32) < 0 }
}

/// Cập nhật cache trạng thái foreground (gọi từ thread nền / UI ngoài LL hook).
pub fn set_foreground_state(fullscreen: bool, right_flick_excluded: bool) {
    FG_FULLSCREEN.store(fullscreen, Ordering::Relaxed);
    FG_RIGHT_FLICK_EXCLUDED.store(right_flick_excluded, Ordering::Relaxed);
}

/// Xác nhận đã nhận `PW_FG_CHANGED` để cho phép đợt cập nhật kế tiếp.
pub fn ack_foreground_refresh() {
    FG_REFRESH_PENDING.store(false, Ordering::Release);
}

/// Có được phép mở vòng tròn lúc này không (chỉ đọc atomic — 0 Win32 call trong LL hook).
pub fn can_open_now() -> bool {
    !is_active()
        && !(CFG_FULLSCREEN_GUARD.load(Ordering::Relaxed)
            && FG_FULLSCREEN.load(Ordering::Relaxed))
}

/// Thử mở vòng tròn; trả về `true` nếu đã mở (=> nuốt sự kiện).
fn try_open(src: Source, x: i32, y: i32) -> bool {
    if !can_open_now() {
        return false;
    }
    set_active(src);
    post(PW_OPEN, src as usize, pack_point(x, y));
    true
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if info.flags & LLMHF_INJECTED == 0 {
            let msg = wparam.0 as u32;
            match msg {
                WM_RBUTTONDOWN if is_active() && sticky() => {
                    post(PW_CANCEL, 0, 0);
                    SWALLOW_RUP.store(true, Ordering::Release);
                    return LRESULT(1);
                }
                WM_RBUTTONDOWN
                    if CFG_ALT_RIGHT.load(Ordering::Relaxed)
                        && alt_down()
                        && try_open(Source::Mouse, info.pt.x, info.pt.y) =>
                {
                    SWALLOW_RUP.store(true, Ordering::Release);
                    return LRESULT(1);
                }
                WM_RBUTTONUP if SWALLOW_RUP.swap(false, Ordering::AcqRel) => {
                    if is_active()
                        && (source_is(Source::Mouse) || source_is(Source::Flick))
                        && !sticky()
                    {
                        post(PW_RELEASE, 0, 0);
                    }
                    return LRESULT(1);
                }
                WM_RBUTTONDOWN => {
                    let mut st = FLICK.get();
                    let ev = st.on_rdown(
                        info.pt.x,
                        info.pt.y,
                        CFG_RIGHT_FLICK.load(Ordering::Relaxed),
                        can_open_now(),
                        FG_RIGHT_FLICK_EXCLUDED.load(Ordering::Relaxed),
                    );
                    FLICK.set(st);
                    if ev == FlickEvent::Swallow {
                        return LRESULT(1);
                    }
                }
                WM_MOUSEMOVE if FLICK.get().is_armed() => {
                    let mut st = FLICK.get();
                    let ev = st.on_move(info.pt.x, info.pt.y);
                    FLICK.set(st);
                    if let FlickEvent::OpenAt(ox, oy) = ev {
                        // Chỉ mở vòng tròn ở trạng thái xem trước/hover — KHÔNG bắn PW_NUMBER ngay;
                        // người dùng vẫn giữ chuột phải để đổi cánh, về tâm hủy, mở vòng phụ và thả để chạy.
                        if try_open(Source::Flick, ox, oy) {
                            SWALLOW_RUP.store(true, Ordering::Release);
                            return LRESULT(1);
                        }
                    }
                }
                WM_RBUTTONUP if FLICK.get().is_armed() => {
                    let mut st = FLICK.get();
                    let ev = st.on_rup();
                    FLICK.set(st);
                    if ev == FlickEvent::ReplayClick {
                        use windows::Win32::UI::Input::KeyboardAndMouse::{
                            INPUT_MOUSE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
                        };
                        let clicks =
                            [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP].map(|dwflags| INPUT {
                                r#type: INPUT_MOUSE,
                                Anonymous: INPUT_0 {
                                    mi: MOUSEINPUT {
                                        dwFlags: dwflags,
                                        ..Default::default()
                                    },
                                },
                            });
                        SendInput(&clicks, std::mem::size_of::<INPUT>() as i32);
                        return LRESULT(1);
                    }
                }
                WM_MOUSEWHEEL if is_active() => {
                    let delta = (info.mouseData >> 16) as u16 as i16;
                    post(PW_WHEEL, delta as u16 as usize, 0);
                    return LRESULT(1);
                }
                WM_LBUTTONDOWN if is_active() => {
                    // Chạm nhanh: click trái = chọn cánh đang trỏ; ngược lại = hủy.
                    // Giữ CapsLock: click trái cũng = chọn (tiện khi dùng touchpad).
                    let select = sticky() || source_is(Source::Caps);
                    post(if select { PW_RELEASE } else { PW_CANCEL }, 0, 0);
                    SWALLOW_LUP.store(true, Ordering::Release);
                    return LRESULT(1);
                }
                WM_LBUTTONUP if SWALLOW_LUP.swap(false, Ordering::AcqRel) => {
                    return LRESULT(1);
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if info.flags & LLKHF_INJECTED == Default::default() {
            let msg = wparam.0 as u32;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if (0x31..=0x38).contains(&info.vkCode) {
                let index = info.vkCode - 0x31;
                let mask = 1u8 << index;
                if up && NUMBER_KEYS.fetch_and(!mask, Ordering::Relaxed) & mask != 0 {
                    return LRESULT(1);
                }
                if down && (is_active() || NUMBER_KEYS.load(Ordering::Relaxed) & mask != 0) {
                    if NUMBER_KEYS.fetch_or(mask, Ordering::Relaxed) & mask == 0 {
                        post(PW_NUMBER, index as usize, 0);
                    }
                    return LRESULT(1);
                }
            }
            if CFG_CAPS.load(Ordering::Relaxed) {
                let act = CAPS.with(|c| {
                    let mut c = c.try_borrow_mut().ok()?;
                    Some(if info.vkCode == VK_CAPITAL.0 as u32 {
                        if down {
                            c.on_caps_down()
                        } else if up {
                            c.on_caps_up()
                        } else {
                            KeyAction::Pass
                        }
                    } else if down {
                        c.on_other_key_down()
                    } else {
                        KeyAction::Pass
                    })
                });
                match act.unwrap_or(KeyAction::Pass) {
                    KeyAction::Pass => {}
                    KeyAction::Swallow => return LRESULT(1),
                    KeyAction::SwallowArm => {
                        post(PW_CAPS_ARM, 0, 0);
                        return LRESULT(1);
                    }
                    KeyAction::SwallowToggle => {
                        send_caps_toggle();
                        return LRESULT(1);
                    }
                    KeyAction::SwallowRelease => {
                        if is_active() && source_is(Source::Caps) {
                            post(PW_RELEASE, 0, 0);
                        }
                        return LRESULT(1);
                    }
                    KeyAction::ToggleThenReplay => {
                        replay_after_caps(info, up);
                        return LRESULT(1);
                    }
                }
            }
            if info.vkCode == VK_Q {
                if down {
                    if SWALLOW_QUP.load(Ordering::Acquire) {
                        return LRESULT(1); // auto-repeat khi đang giữ Q
                    }
                    if is_active() && source_is(Source::Key) && sticky() {
                        // Chạm nhanh Alt+Q lần 2 = chọn cánh đang trỏ.
                        post(PW_RELEASE, 0, 0);
                        SWALLOW_QUP.store(true, Ordering::Release);
                        return LRESULT(1);
                    }
                    if CFG_ALT_Q.load(Ordering::Relaxed) && alt_down() {
                        let mut pt = Default::default();
                        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                        if try_open(Source::Key, pt.x, pt.y) {
                            SWALLOW_QUP.store(true, Ordering::Release);
                            return LRESULT(1);
                        }
                    }
                }
                if up && SWALLOW_QUP.swap(false, Ordering::AcqRel) {
                    if is_active() && source_is(Source::Key) && !sticky() {
                        post(PW_RELEASE, 0, 0);
                    }
                    return LRESULT(1);
                }
            } else if info.vkCode == VK_RETURN.0 as u32 && down && is_active() && sticky() {
                post(PW_RELEASE, 0, 0);
                return LRESULT(1);
            } else if info.vkCode == VK_ESCAPE.0 as u32 && down && is_active() {
                post(PW_CANCEL, 0, 0);
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// Gửi 1 lần bấm CapsLock (bật/tắt chữ HOA). Hook bỏ qua phím giả lập nên không bị lặp.
pub fn send_caps_toggle() {
    let inputs = [
        key_input(VK_CAPITAL.0, 0, Default::default()),
        key_input(VK_CAPITAL.0, 0, KEYEVENTF_KEYUP),
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Bật/tắt chữ HOA rồi gửi lại đúng phím vừa bị nuốt, giữ nguyên thứ tự gõ.
fn replay_after_caps(info: &KBDLLHOOKSTRUCT, up: bool) {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if info.flags & LLKHF_EXTENDED == LLKHF_EXTENDED {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let inputs = [
        key_input(VK_CAPITAL.0, 0, Default::default()),
        key_input(VK_CAPITAL.0, 0, KEYEVENTF_KEYUP),
        key_input(info.vkCode as u16, info.scanCode as u16, flags),
    ];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Hết thời gian giữ CapsLock (gọi từ message loop).
pub fn caps_timer(can_open: bool) -> TimerAction {
    CAPS.with(|c| {
        c.try_borrow_mut()
            .map(|mut c| c.on_timer(can_open))
            .unwrap_or(TimerAction::Nothing)
    })
}

/// Vòng tròn đóng bằng click/Esc trong khi vẫn giữ CapsLock.
pub fn caps_wheel_closed() {
    CAPS.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            c.on_wheel_closed();
        }
    });
}

/// Gửi 1 lần bấm phím "câm" để Alt không kích hoạt thanh menu của app đích.
pub fn send_mask_key() {
    let mk = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(VK_MASK),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [mk(Default::default()), mk(KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn winevent_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let relevant = event == EVENT_SYSTEM_FOREGROUND
        || (event == EVENT_SYSTEM_MOVESIZEEND
            && !hwnd.0.is_null()
            && hwnd == GetForegroundWindow());
    if relevant && !FG_REFRESH_PENDING.swap(true, Ordering::AcqRel) {
        post(PW_FG_CHANGED, 0, 0);
    }
}

pub fn install(main: HWND) -> Result<(), String> {
    MAIN_HWND.store(main.0 as isize, Ordering::Release);
    unsafe {
        let hmod = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0)
            .map_err(|e| format!("Mouse hook: {e}"))?;
        MOUSE_HOOK.store(m.0 as isize, Ordering::Release);
        let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), hmod, 0)
            .map_err(|e| format!("Keyboard hook: {e}"))?;
        KEY_HOOK.store(k.0 as isize, Ordering::Release);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let fg = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(winevent_proc),
            0,
            0,
            flags,
        );
        FG_EVENT_HOOK.store(fg.0 as isize, Ordering::Release);
        let loc = SetWinEventHook(
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MOVESIZEEND,
            None,
            Some(winevent_proc),
            0,
            0,
            flags,
        );
        LOC_EVENT_HOOK.store(loc.0 as isize, Ordering::Release);
    }
    Ok(())
}

pub fn uninstall() {
    for h in [&MOUSE_HOOK, &KEY_HOOK] {
        let v = h.swap(0, Ordering::AcqRel);
        if v != 0 {
            unsafe {
                let _ = UnhookWindowsHookEx(HHOOK(v as *mut _));
            }
        }
    }
    for h in [&FG_EVENT_HOOK, &LOC_EVENT_HOOK] {
        let v = h.swap(0, Ordering::AcqRel);
        if v != 0 {
            unsafe {
                let _ = UnhookWinEvent(HWINEVENTHOOK(v as *mut _));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_packing_handles_negative() {
        for (x, y) in [(0, 0), (1920, 1080), (-1280, 300), (-5, -7), (3839, 2159)] {
            assert_eq!(unpack_point(pack_point(x, y)), (x, y));
        }
    }

    #[test]
    fn right_flick_state_transitions_and_exclusion() {
        let mut st = RightFlickState::new();
        // Tắt hoặc app thuộc danh sách loại trừ (vd Blender/Figma) → bỏ qua hoàn toàn.
        assert_eq!(st.on_rdown(100, 100, false, true, false), FlickEvent::Pass);
        assert_eq!(st.on_rdown(100, 100, true, true, true), FlickEvent::Pass);
        assert_eq!(st.on_rdown(100, 100, true, false, false), FlickEvent::Pass);
        assert!(!st.is_armed());

        // Click phải ngắn (< 40px) → phát lại click phải bình thường.
        assert_eq!(st.on_rdown(100, 100, true, true, false), FlickEvent::Swallow);
        assert!(st.is_armed());
        assert_eq!(st.on_move(120, 110), FlickEvent::Pass);
        assert_eq!(st.on_rup(), FlickEvent::ReplayClick);
        assert!(!st.is_armed());

        // Vẩy >= 40px → mở vòng tròn tại điểm gốc (preview/hover), đồng thời reset trạng thái sạch sẽ
        // để kể cả khi `try_open` thất bại cũng không kẹt hay lặp mở lại ở lần move tiếp theo.
        assert_eq!(st.on_rdown(200, 200, true, true, false), FlickEvent::Swallow);
        assert_eq!(st.on_move(240, 200), FlickEvent::OpenAt(200, 200));
        assert!(!st.is_armed());
        assert_eq!(st.on_move(300, 200), FlickEvent::Pass);
        assert_eq!(st.on_rup(), FlickEvent::Pass);
    }

    #[test]
    fn cached_fullscreen_guard_blocks_without_win32_in_hook() {
        set_inactive();
        CFG_FULLSCREEN_GUARD.store(true, Ordering::Relaxed);
        set_foreground_state(true, false);
        assert!(!can_open_now());
        set_foreground_state(false, false);
        assert!(can_open_now());
        set_foreground_state(false, false);
    }
}
