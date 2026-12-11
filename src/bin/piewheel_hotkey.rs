//! `piewheel-hotkey` (macOS): process nghe phím nóng siêu nhẹ cho chế độ "ẩn icon thanh menu".
//!
//! App PieWheel (AppKit, ~7 MB) nghỉ 20 s thì giao lại việc nghe phím cho helper này rồi thoát.
//! Helper chỉ dùng CoreFoundation + CoreGraphics event tap (không AppKit) → RAM nghỉ < 6 MB.
//! Bấm phím nóng → chạy lại PieWheel (`--from-helper`), PieWheel mở vòng tròn ngay; helper thoát.
//!
//! Dùng: `piewheel-hotkey <combo> <đường dẫn binary PieWheel> [--data=<thư mục>]`
//! combo: `Alt+Q` | `Alt+Space` | `Ctrl+Alt+Space` | ``Alt+` ``.

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::process::Command;

    type CFRef = *mut c_void;

    const KEY_DOWN: u32 = 10;
    const TAP_DISABLED_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_USER: u32 = 0xFFFF_FFFF;
    const FIELD_KEYCODE: u32 = 9;
    const FIELD_AUTOREPEAT: u32 = 8;
    const FLAG_SHIFT: u64 = 0x0002_0000;
    const FLAG_CONTROL: u64 = 0x0004_0000;
    const FLAG_ALT: u64 = 0x0008_0000;
    const FLAG_COMMAND: u64 = 0x0010_0000;

    type TapCallback = extern "C" fn(CFRef, u32, CFRef, *mut c_void) -> CFRef;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            mask: u64,
            callback: TapCallback,
            info: *mut c_void,
        ) -> CFRef;
        fn CGEventTapEnable(tap: CFRef, enable: bool);
        fn CGEventGetIntegerValueField(event: CFRef, field: u32) -> i64;
        fn CGEventGetFlags(event: CFRef) -> u64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFMachPortCreateRunLoopSource(alloc: CFRef, port: CFRef, order: isize) -> CFRef;
        fn CFRunLoopGetCurrent() -> CFRef;
        fn CFRunLoopAddSource(rl: CFRef, src: CFRef, mode: CFRef);
        fn CFRunLoopRun();
        static kCFRunLoopCommonModes: CFRef;
    }

    struct State {
        tap: CFRef,
        key: i64,
        flags: u64,
        app: String,
        data: Option<String>,
    }

    static mut STATE: Option<State> = None;

    /// `"Ctrl+Alt+Space"` → (mã phím macOS, cờ modifier).
    pub fn parse_combo(s: &str) -> Option<(i64, u64)> {
        let mut flags = 0;
        let mut key = None;
        for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
            match part.as_str() {
                "alt" | "option" | "opt" => flags |= FLAG_ALT,
                "ctrl" | "control" => flags |= FLAG_CONTROL,
                "shift" => flags |= FLAG_SHIFT,
                "cmd" | "command" => flags |= FLAG_COMMAND,
                "q" => key = Some(12),
                "space" => key = Some(49),
                "`" => key = Some(50),
                _ => return None,
            }
        }
        Some((key?, flags))
    }

    extern "C" fn on_event(_proxy: CFRef, kind: u32, event: CFRef, _info: *mut c_void) -> CFRef {
        // SAFETY: chỉ truy cập trên luồng run loop chính.
        let st = unsafe { (*std::ptr::addr_of!(STATE)).as_ref() };
        let Some(st) = st else { return event };
        unsafe {
            if kind == TAP_DISABLED_TIMEOUT || kind == TAP_DISABLED_USER {
                CGEventTapEnable(st.tap, true);
                return event;
            }
            if kind != KEY_DOWN {
                return event;
            }
            let code = CGEventGetIntegerValueField(event, FIELD_KEYCODE);
            let mods =
                CGEventGetFlags(event) & (FLAG_SHIFT | FLAG_CONTROL | FLAG_ALT | FLAG_COMMAND);
            if code != st.key
                || mods != st.flags
                || CGEventGetIntegerValueField(event, FIELD_AUTOREPEAT) != 0
            {
                return event;
            }
        }
        // Phím nóng → chạy PieWheel mở vòng tròn ngay, nuốt phím, helper thoát.
        let mut cmd = Command::new(&st.app);
        cmd.arg("--from-helper");
        if let Some(d) = &st.data {
            cmd.arg(format!("--data={d}"));
        }
        let ok = cmd.spawn().is_ok();
        std::process::exit(if ok { 0 } else { 3 });
    }

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().collect();
        let (Some(combo), Some(app)) = (args.get(1), args.get(2)) else {
            eprintln!("dùng: piewheel-hotkey <combo> <binary PieWheel> [--data=…]");
            return 2;
        };
        let Some((key, flags)) = parse_combo(combo) else {
            eprintln!("combo không hợp lệ: {combo}");
            return 2;
        };
        let data = args
            .iter()
            .find_map(|a| a.strip_prefix("--data="))
            .map(str::to_string);
        unsafe {
            // Session tap, chèn đầu, có quyền sửa/nuốt sự kiện (cần quyền Accessibility).
            let tap = CGEventTapCreate(1, 0, 0, 1 << KEY_DOWN, on_event, std::ptr::null_mut());
            if tap.is_null() {
                eprintln!("không tạo được event tap (thiếu quyền Accessibility)");
                return 4;
            }
            STATE = Some(State {
                tap,
                key,
                flags,
                app: app.clone(),
                data,
            });
            let src = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
            CFRunLoopAddSource(CFRunLoopGetCurrent(), src, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            CFRunLoopRun();
        }
        0
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn combos() {
            assert_eq!(super::parse_combo("Alt+Q"), Some((12, super::FLAG_ALT)));
            assert_eq!(
                super::parse_combo("Ctrl+Alt+Space"),
                Some((49, super::FLAG_ALT | super::FLAG_CONTROL))
            );
            assert_eq!(super::parse_combo("Alt+`"), Some((50, super::FLAG_ALT)));
            assert_eq!(super::parse_combo("Alt+Z"), None);
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(imp::run());
}
