//! Ghi lại sự cố vào `%APPDATA%\PieWheel\piewheel.log` để người dùng gửi khi báo lỗi.
//!
//! - Panic của Rust (release dùng `panic = "abort"`, hook vẫn chạy trước khi thoát).
//! - Lỗi bộ nhớ / lệnh không hợp lệ (access violation…) qua vectored exception handler,
//!   kèm module + offset (vd `USER32.dll+0x246B2`) để tra đúng chỗ.
//!   Handler chỉ ghi log rồi trả lại cho Windows xử lý như bình thường.

use std::sync::atomic::{AtomicU32, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, HMODULE, NTSTATUS};
use windows::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

/// Tối đa số lần ghi lỗi SEH mỗi phiên (tránh làm đầy log nếu lỗi lặp).
const MAX_SEH_LOGS: u32 = 3;
static SEH_LOGGED: AtomicU32 = AtomicU32::new(0);
/// `EXCEPTION_CONTINUE_SEARCH`: để Windows xử lý tiếp.
const CONTINUE_SEARCH: i32 = 0;

/// Mã lỗi nghiêm trọng đáng ghi (các mã khác như C++ exception của DLL hệ thống bỏ qua).
fn is_fatal(code: NTSTATUS) -> bool {
    const ILLEGAL_INSTRUCTION: i32 = 0xC000_001Du32 as i32;
    const INT_DIVIDE_BY_ZERO: i32 = 0xC000_0094u32 as i32;
    const STACK_OVERFLOW: i32 = 0xC000_00FDu32 as i32;
    const IN_PAGE_ERROR: i32 = 0xC000_0006u32 as i32;
    code == EXCEPTION_ACCESS_VIOLATION
        || matches!(
            code.0,
            ILLEGAL_INSTRUCTION | INT_DIVIDE_BY_ZERO | STACK_OVERFLOW | IN_PAGE_ERROR
        )
}

/// `địa chỉ` → `"USER32.dll+0x246B2"` (không tìm được module → địa chỉ thô).
pub fn module_offset(addr: usize) -> String {
    unsafe {
        let mut m = HMODULE::default();
        let ok = GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(addr as *const u16),
            &mut m,
        );
        if ok.is_err() || m.is_invalid() {
            return format!("0x{addr:X}");
        }
        let mut buf = [0u16; 260];
        let n = GetModuleFileNameW(m, &mut buf) as usize;
        let path = String::from_utf16_lossy(&buf[..n]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("?");
        format!("{name}+0x{:X}", addr.wrapping_sub(m.0 as usize))
    }
}

unsafe extern "system" fn on_exception(info: *mut EXCEPTION_POINTERS) -> i32 {
    let Some(rec) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) else {
        return CONTINUE_SEARCH;
    };
    if !is_fatal(rec.ExceptionCode) || SEH_LOGGED.fetch_add(1, Ordering::Relaxed) >= MAX_SEH_LOGS {
        return CONTINUE_SEARCH;
    }
    let mut msg = format!(
        "SỰ CỐ: exception 0x{:08X} tại {} (v{})",
        rec.ExceptionCode.0 as u32,
        module_offset(rec.ExceptionAddress as usize),
        env!("CARGO_PKG_VERSION")
    );
    if rec.ExceptionCode == EXCEPTION_ACCESS_VIOLATION && rec.NumberParameters >= 2 {
        let op = match rec.ExceptionInformation[0] {
            0 => "đọc",
            1 => "ghi",
            _ => "thực thi",
        };
        msg.push_str(&format!(
            ", {op} địa chỉ 0x{:X}",
            rec.ExceptionInformation[1]
        ));
    }
    crate::log_line(&msg);
    CONTINUE_SEARCH
}

/// Gọi 1 lần đầu `main`.
pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        crate::log_line(&format!(
            "SỰ CỐ: panic ở thread '{}' (v{}): {info}",
            thread.name().unwrap_or("?"),
            env!("CARGO_PKG_VERSION")
        ));
    }));
    unsafe {
        // first = 0 → chạy sau các handler khác (không chen trước handler của hệ thống).
        let _ = AddVectoredExceptionHandler(0, Some(on_exception));
    }
}

/// Dev: `--crash-test=panic|av` để kiểm tra log hoạt động (KHÔNG dùng khi bình thường).
pub fn crash_test(kind: &str) -> ! {
    match kind {
        "av" => unsafe {
            let p = std::hint::black_box(8usize) as *const u32;
            let v = std::ptr::read_volatile(p);
            std::process::exit(v as i32);
        },
        _ => panic!("crash-test: panic có chủ đích"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_module_of_address() {
        // Địa chỉ của chính hàm này nằm trong file .exe test.
        let s = module_offset(names_module_of_address as *const () as usize);
        assert!(s.to_ascii_lowercase().contains(".exe+0x"), "{s}");
        assert!(module_offset(0x10).starts_with("0x"));
        assert!(is_fatal(EXCEPTION_ACCESS_VIOLATION));
        assert!(!is_fatal(NTSTATUS(0xE06D7363u32 as i32))); // C++ exception
    }
}
