//! Các hành động chậm (COM Explorer, clipboard, file I/O) chạy trên thread phụ
//! để thread chính (hook + render) không bị khựng. Kết quả báo về qua `PW_NOTIFY`.

use crate::capture::Image;
use crate::card::CardData;
use crate::config::AppConfig;
use crate::textops::{self, TextMode};
use crate::zipstore::DosTime;
use crate::{clipboard, context, explorer, ocr, qr, submit, submit_pro, table, window_ops};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_F, VK_L, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Thông báo cho người dùng. `lParam` = `Box<Notice>` (bên nhận phải `Box::from_raw`).
pub const PW_NOTIFY: u32 = WM_APP + 6;

/// Hiện thẻ kết quả. `lParam` = `Box<CardData>`.
pub const PW_CARD: u32 = WM_APP + 7;

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn set_main_hwnd(h: HWND) {
    MAIN_HWND.store(h.0 as isize, Ordering::Relaxed);
}

pub fn main_hwnd() -> isize {
    MAIN_HWND.load(Ordering::Relaxed)
}

pub struct Notice {
    pub title: String,
    pub body: String,
    pub error: bool,
}

pub(crate) fn notify(main: isize, title: &str, body: String, error: bool) {
    let n = Box::new(Notice {
        title: title.to_string(),
        body,
        error,
    });
    let raw = Box::into_raw(n);
    unsafe {
        if PostMessageW(
            HWND(main as *mut _),
            PW_NOTIFY,
            WPARAM(0),
            LPARAM(raw as isize),
        )
        .is_err()
        {
            drop(Box::from_raw(raw));
        }
    }
}

/// Read only the active text selection without replacing clipboard formats or sending Ctrl+C.
pub(crate) fn selected_query(target: isize) -> Option<String> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let _com = explorer::ComGuard::new();
    unsafe {
        if GetForegroundWindow().0 as isize != target {
            return None;
        }
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let el = uia.GetFocusedElement().ok()?;
        if el.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let text: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let range = text.GetSelection().ok()?.GetElement(0).ok()?;
        let value = range.GetText(4096).ok()?.to_string();
        (GetForegroundWindow().0 as isize == target)
            .then(|| value.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

pub fn spawn_document_search(
    main: isize,
    target: Option<isize>,
    selected: Option<String>,
    vi: bool,
) {
    let _ = crate::worker::aux().try_submit(move || {
        let query = selected
            .or_else(|| {
                target
                    .filter(|_| crate::island::running())
                    .and_then(|target| {
                        // A slow accessibility provider must not delay opening the search box
                        // or leak OS threads: run on bounded query worker pool.
                        let (send, recv) = std::sync::mpsc::channel();
                        if !crate::worker::query().try_submit(move || {
                            let _ = send.send(selected_query(target));
                        }) {
                            return None;
                        }
                        recv.recv_timeout(std::time::Duration::from_millis(150))
                            .ok()
                            .flatten()
                    })
            })
            .unwrap_or_default();
        if !crate::island::command(
            HWND(main as *mut _),
            crate::island::Command::DocumentSearch(&query),
        ) {
            notify(
                main,
                tr(vi, "Tìm tài liệu", "Find documents"),
                tr(
                    vi,
                    "Hãy mở bản Dynamic Island có hỗ trợ tìm tài liệu.",
                    "Open a version of Dynamic Island that supports document search.",
                )
                .into(),
                true,
            );
        }
    });
}

fn tr(vi: bool, v: &'static str, e: &'static str) -> &'static str {
    if vi {
        v
    } else {
        e
    }
}

pub fn now() -> DosTime {
    let t = unsafe { GetLocalTime() };
    DosTime {
        year: t.wYear,
        month: t.wMonth,
        day: t.wDay,
        hour: t.wHour,
        minute: t.wMinute,
        second: t.wSecond,
    }
}

/// Tên nộp bài xem trước (để hiện trên cánh 6h). `None` nếu chưa cài MSSV.
pub fn submit_preview(cfg: &AppConfig) -> Option<String> {
    if cfg.mssv.trim().is_empty() && cfg.submit_template.contains("{MSSV}") {
        return None;
    }
    let name = textops::render_template(&cfg.submit_template, &cfg.mssv, &cfg.ho_ten);
    (!name.is_empty()).then_some(name)
}

/// Đọc nhanh các file đang chọn trong Explorer và tạo sublabel xem trước (tên đích + dung lượng / cảnh báo).
pub fn submit_preview_for_explorer(explorer_hwnd: isize, cfg: &AppConfig) -> Option<String> {
    let _com = explorer::ComGuard::new();
    let paths = explorer::selected_paths(HWND(explorer_hwnd as *mut _)).ok()?;
    submit_pro::preview_for_paths(cfg, &paths).map(|p| p.sublabel(cfg.is_vi()))
}

/// Đặt tên nộp bài cho các file đang chọn trong cửa sổ Explorer `explorer_hwnd`.
pub fn spawn_submit(main: isize, explorer_hwnd: isize, cfg: AppConfig) {
    std::thread::spawn(move || {
        let vi = cfg.is_vi();
        let title = tr(vi, "Nộp bài", "Submit");
        let Some(base) = submit_preview(&cfg) else {
            notify(
                main,
                title,
                tr(
                    vi,
                    "Chưa cài MSSV / Họ tên. Chuột phải icon PieWheel ở khay → Mở cấu hình.",
                    "MSSV / name not set. Right-click the tray icon → Open settings.",
                )
                .to_string(),
                true,
            );
            return;
        };
        let _com = explorer::ComGuard::new();
        let paths = match explorer::selected_paths(HWND(explorer_hwnd as *mut _)) {
            Ok(p) => p,
            Err(e) => return notify(main, title, e, true),
        };
        // Mẫu riêng của thư mục môn học (nếu có) + điền {ThuMuc}/{N}.
        let base = match paths.first().and_then(|p| p.parent()) {
            Some(dir) => {
                let t = submit_pro::template_for(&cfg.folder_templates, &cfg.submit_template, dir);
                let named = if t == cfg.submit_template {
                    base
                } else {
                    textops::render_template(t, &cfg.mssv, &cfg.ho_ten)
                };
                submit_pro::finalize(&named, dir)
            }
            None => base,
        };
        if let Some(p) = submit_pro::check(&paths, cfg.submit_max_mb) {
            return notify(main, title, p.message(vi), true);
        }
        let when = now();
        match submit::submit(&paths, &base, cfg.submit_mode, when) {
            Ok(r) => {
                let _ = submit_pro::append_log(
                    &submit_pro::log_path(),
                    submit_pro::LogEntry {
                        time: when.stamp(),
                        from: paths
                            .iter()
                            .map(|p| p.to_string_lossy().to_string())
                            .collect(),
                        to: r.final_path.to_string_lossy().to_string(),
                        archived: r.archived.as_ref().map(|a| a.to_string_lossy().to_string()),
                    },
                );
                let path_str = r.final_path.to_string_lossy().to_string();
                let copied = clipboard::write_text(&path_str);
                let name = r
                    .final_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let mut body = format!("→ {name}");
                if r.archived.is_some() {
                    body.push_str(tr(
                        vi,
                        "\nBài cũ đã cất vào _DaNop/",
                        "\nOld file moved to _DaNop/",
                    ));
                }
                if copied {
                    body.push_str(tr(
                        vi,
                        "\nĐã copy đường dẫn: Ctrl+V → Enter ở hộp thoại Upload",
                        "\nPath copied: Ctrl+V → Enter in the upload dialog",
                    ));
                }
                notify(main, title, body, false);
            }
            Err(e) => notify(main, title, e, true),
        }
    });
}

/// Chạy chế độ Text Tools lên cửa sổ đang focus (giữ nguyên clipboard cũ sau khi dán xong).
pub fn spawn_text(main: isize, mode: TextMode, vi: bool) {
    std::thread::spawn(move || {
        clipboard::wait_modifiers_released();
        // Copy/dán tạm + khôi phục clipboard → nhờ Island không ghi vào lịch sử Clip.
        crate::island::clip_quiet(2600);
        let title = mode.label(vi);
        if mode == TextMode::PlainPaste {
            match clipboard::read_text() {
                Some(t) if !t.is_empty() => {
                    clipboard::paste_text(&t);
                }
                _ => notify(
                    main,
                    title,
                    tr(vi, "Clipboard không có chữ để dán", "Clipboard has no text").into(),
                    true,
                ),
            }
            return;
        }
        let prior = clipboard::read_text();
        let seq_before = clipboard::sequence_number();
        let Some(sel) = clipboard::copy_selection().filter(|s| !s.is_empty()) else {
            notify(
                main,
                title,
                tr(vi, "Chưa bôi đen đoạn chữ nào", "No text selected").into(),
                true,
            );
            return;
        };
        let seq_after_copy = clipboard::sequence_number();
        let out = match mode {
            TextMode::ToggleCase => Some(textops::toggle_case(&sel)),
            TextMode::RemoveAccents => Some(textops::remove_accents(&sel)),
            TextMode::FormatJson => textops::format_json(&sel),
            TextMode::PlainPaste => None,
        };
        match out {
            Some(t) => {
                // Chờ 220ms cho app đích nhận xong Ctrl+V rồi mới khôi phục clipboard cũ.
                clipboard::paste_and_restore(&t, prior.as_deref(), 220);
            }
            None => {
                if seq_after_copy != seq_before {
                    clipboard::restore_if_unchanged(seq_after_copy, prior.as_deref());
                }
                notify(
                    main,
                    title,
                    tr(
                        vi,
                        "Đoạn chọn không phải JSON hợp lệ",
                        "Selection is not valid JSON",
                    )
                    .into(),
                    true,
                );
            }
        }
    });
}

/// Chuỗi copy từ thanh địa chỉ có phải link không (kể cả trang nội bộ `edge://`, `file:///`).
pub fn looks_like_link(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && !s.contains(char::is_whitespace)
        && (textops::is_url(s)
            || ["file:", "chrome:", "edge:", "about:", "coccoc:", "brave:"]
                .iter()
                .any(|p| s.starts_with(p)))
}

/// Cánh 6h trên trình duyệt: copy link của tab đang mở (Ctrl+L → Ctrl+C → Esc).
pub fn spawn_browser_link(main: isize, target: isize, vi: bool, markdown: bool) {
    std::thread::spawn(move || {
        let hwnd = HWND(target as *mut _);
        clipboard::wait_modifiers_released();
        window_ops::focus(hwnd);
        std::thread::sleep(std::time::Duration::from_millis(60));
        clipboard::send_combo(&[VK_CONTROL], VK_L);
        std::thread::sleep(std::time::Duration::from_millis(120));
        let copied = clipboard::copy_selection();
        clipboard::send_combo(&[], VK_ESCAPE);
        let title = tr(vi, "Copy link", "Copy link");
        match copied.filter(|u| looks_like_link(u)) {
            Some(url) => {
                let page = context::page_title(&window_ops::title(hwnd));
                if markdown {
                    let md = markdown_link(&page, url.trim());
                    clipboard::write_text(&md);
                    return notify(
                        main,
                        tr(vi, "Đã copy link Markdown", "Markdown link copied"),
                        md,
                        false,
                    );
                }
                let body = if page.is_empty() {
                    url.trim().to_string()
                } else {
                    format!(
                        "{page}
{}",
                        url.trim()
                    )
                };
                notify(main, tr(vi, "Đã copy link", "Link copied"), body, false);
            }
            None => notify(
                main,
                title,
                tr(
                    vi,
                    "Không lấy được link từ thanh địa chỉ",
                    "Couldn't read the address bar",
                )
                .into(),
                true,
            ),
        }
    });
}

/// `[tiêu đề](url)` — thoát `[` `]` trong tiêu đề.
pub fn markdown_link(title: &str, url: &str) -> String {
    let t = if title.trim().is_empty() {
        url
    } else {
        title.trim()
    };
    let t = t.replace('[', "\\[").replace(']', "\\]");
    format!("[{t}]({url})")
}

/// Gửi tổ hợp phím cho cửa sổ đích (đưa nó lên foreground trước).
pub fn spawn_keys(target: isize, mods: Vec<VIRTUAL_KEY>, vk: VIRTUAL_KEY) {
    std::thread::spawn(move || {
        clipboard::wait_modifiers_released();
        window_ops::focus(HWND(target as *mut _));
        std::thread::sleep(std::time::Duration::from_millis(60));
        clipboard::send_combo(&mods, vk);
    });
}

/// Chạy hành động tự định nghĩa của profile (`keys` / `url` / `open` / `run`).
pub fn spawn_custom(
    main: isize,
    target: Option<isize>,
    explorer_target: bool,
    act: crate::profiles::CustomAction,
    vi: bool,
) {
    std::thread::spawn(move || {
        let fail = |msg: String| notify(main, &act.label, msg, true);
        match act.kind.as_str() {
            "keys" => {
                let Some((mods, vk)) = crate::profiles::parse_keys(&act.value) else {
                    return fail(format!(
                        "{}: {}",
                        tr(vi, "Tổ hợp phím không hợp lệ", "Invalid key combo"),
                        act.value
                    ));
                };
                clipboard::wait_modifiers_released();
                if let Some(t) = target {
                    window_ops::focus(HWND(t as *mut _));
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                clipboard::send_combo(&mods, vk);
            }
            "url" | "open" => {
                let r = unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        &windows::core::HSTRING::from(act.value.trim()),
                        None,
                        None,
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    )
                };
                // ShellExecute trả về > 32 khi thành công.
                if r.0 as isize <= 32 {
                    fail(format!(
                        "{}: {}",
                        tr(vi, "Không mở được", "Couldn't open"),
                        act.value
                    ));
                }
            }
            "run" => {
                let mut text = String::new();
                let mut file = String::new();
                if act.args.contains("{text}") {
                    clipboard::wait_modifiers_released();
                    if let Some(t) = target {
                        window_ops::focus(HWND(t as *mut _));
                        std::thread::sleep(std::time::Duration::from_millis(60));
                    }
                    crate::island::clip_quiet(2000);
                    let prior = clipboard::read_text();
                    let seq_before = clipboard::sequence_number();
                    text = clipboard::copy_selection().unwrap_or_default();
                    let seq_after = clipboard::sequence_number();
                    if seq_after != seq_before {
                        clipboard::restore_if_unchanged(seq_after, prior.as_deref());
                    }
                }
                if act.args.contains("{file}") && explorer_target {
                    if let Some(t) = target {
                        let _com = explorer::ComGuard::new();
                        if let Ok(p) = explorer::selected_paths(HWND(t as *mut _)) {
                            file = p
                                .first()
                                .map(|x| x.to_string_lossy().to_string())
                                .unwrap_or_default();
                        }
                    }
                }
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let prog = act.value.trim();
                let args = match crate::profiles::expand_args_safe(prog, &act.args, &text, &file, vi) {
                    Ok(a) => a,
                    Err(msg) => return fail(msg),
                };
                let r = std::process::Command::new(prog)
                    .raw_arg(args)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                if let Err(e) = r {
                    fail(format!("{}: {e}", act.value));
                }
            }
            other => fail(format!(
                "{}: \"{other}\"",
                tr(vi, "Loại hành động không hỗ trợ", "Unsupported action kind")
            )),
        }
    });
}

/// Cánh 6h trong VS Code: Format Document (Shift+Alt+F).
pub fn spawn_code_format(target: isize) {
    spawn_keys(target, vec![VK_SHIFT, VK_MENU], VK_F);
}

/// Explorer: copy đường dẫn file đang chọn (mỗi file 1 dòng); không chọn gì → thư mục hiện tại.
pub fn spawn_explorer_copy_path(main: isize, target: isize, vi: bool) {
    std::thread::spawn(move || {
        let _com = explorer::ComGuard::new();
        let top = HWND(target as *mut _);
        let paths = explorer::selected_paths(top)
            .or_else(|_| explorer::current_folder(top).map(|p| vec![p]));
        match paths {
            Ok(p) => {
                let text = p
                    .iter()
                    .map(|x| x.to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                clipboard::write_text(&text);
                notify(
                    main,
                    tr(vi, "Đã copy đường dẫn", "Path copied"),
                    text,
                    false,
                );
            }
            Err(e) => notify(main, "Copy path", e, true),
        }
    });
}

/// Explorer: mở Windows Terminal (không có thì PowerShell) tại thư mục đang xem.
pub fn spawn_explorer_terminal(main: isize, target: isize, vi: bool) {
    std::thread::spawn(move || {
        let _com = explorer::ComGuard::new();
        let dir = match explorer::current_folder(HWND(target as *mut _)) {
            Ok(d) => d,
            Err(e) => return notify(main, "Terminal", e, true),
        };
        let wt = std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(&dir)
            .spawn();
        if wt.is_err() {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
            if let Err(e) = std::process::Command::new("powershell.exe")
                .current_dir(&dir)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn()
            {
                notify(
                    main,
                    "Terminal",
                    format!("{}: {e}", tr(vi, "Không mở được", "Couldn't open")),
                    true,
                );
            }
        }
    });
}

/// SnapLens: đọc QR trước (nhanh, chính xác tuyệt đối), không có thì OCR.
/// Kết quả được copy sẵn vào clipboard và hiện thẻ cạnh con trỏ `at`.
/// Thẻ luôn có nút "Ghim ảnh" (ghim lại đúng chỗ `origin` của vùng chọn).
pub fn spawn_lens(main: isize, img: Image, at: (i32, i32), origin: (i32, i32), vi: bool) {
    std::thread::spawn(move || {
        let mut table = None;
        let mut is_qr = false;
        let found = match qr::decode_bgra(img.w, img.h, &img.bgra) {
            Some(t) => {
                is_qr = true;
                Ok((tr(vi, "Mã QR · đã copy", "QR code · copied"), t))
            }
            None => ocr::recognize(&img).map(|o| {
                table = table::build(&o.words);
                (tr(vi, "Văn bản · đã copy", "Text · copied"), o.text)
            }),
        };
        let (title, text, copied) = match found {
            Ok((title, text)) if !text.trim().is_empty() => {
                clipboard::write_text(&text);
                let lines = text.lines().count();
                let title = if lines > 1 {
                    format!("{title} · {lines} {}", tr(vi, "dòng", "lines"))
                } else {
                    title.to_string()
                };
                crate::island::event("SnapLens", &title);
                (title, text, true)
            }
            // Không có chữ (vd hình vẽ, công thức) → vẫn cho ghim ảnh.
            Ok(_) => (
                "SnapLens".to_string(),
                tr(
                    vi,
                    "Không nhận ra chữ hay mã QR nào — vẫn có thể ghim ảnh này lên màn hình.",
                    "No text or QR code found — you can still pin this image.",
                )
                .to_string(),
                false,
            ),
            Err(e) => ("SnapLens".to_string(), e, false),
        };
        let url = copied && textops::is_url(&text);
        let formatted = if copied && !url && !is_qr {
            crate::snaplens::suggest_format(&text)
        } else {
            None
        };
        let pin_ocr_text = copied.then(|| text.clone());
        let card = Box::new(CardData {
            title,
            translate: copied && !url,
            url,
            text,
            at,
            swatch: None,
            pin: Some((img, origin)),
            table,
            formatted,
            pin_ocr_text,
            remember: copied,
        });
        let raw = Box::into_raw(card);
        unsafe {
            if PostMessageW(
                HWND(main as *mut _),
                PW_CARD,
                WPARAM(0),
                LPARAM(raw as isize),
            )
            .is_err()
            {
                drop(Box::from_raw(raw));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_detection() {
        assert!(looks_like_link("https://github.com/a?b=1"));
        assert!(looks_like_link("edge://settings"));
        assert!(looks_like_link("file:///C:/x.pdf"));
        assert!(!looks_like_link("hello world"));
        assert!(!looks_like_link(""));
    }

    #[test]
    fn markdown_links() {
        assert_eq!(
            markdown_link("Bài [1] - DSA", "https://x.vn/a"),
            r"[Bài \[1\] - DSA](https://x.vn/a)"
        );
        assert_eq!(
            markdown_link(" ", "https://x.vn"),
            "[https://x.vn](https://x.vn)"
        );
    }
}
