//! Smart Profiles & Custom Actions (v2.0).
//!
//! - Profile = tên + danh sách app (tên `.exe`) tự kích hoạt + các hành động tự định nghĩa.
//! - Không app nào khớp → dùng profile đang chọn (cuộn chuột ở tâm vòng tròn để đổi).
//! - Hành động tự định nghĩa hiện thành chip trên vòng phụ của cánh `slot`:
//!   `keys` (tổ hợp phím), `url`, `open` (file/thư mục), `run` (chạy lệnh ẩn console;
//!   `args` nhận `{text}` = chữ đang bôi đen, `{file}` = file đang chọn trong Explorer).
//!   Giá trị được escape để luôn là 1 tham số — nên dùng `powershell -File x.ps1 "{text}"`,
//!   tránh `-Command "... {text}"` (khi đó chữ bôi đen thành code PowerShell).
//! - Xuất / nhập `.json` để sao lưu hoặc chia sẻ cho bạn bè.

use crate::geometry::Slot;
use crate::keys::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct CustomAction {
    pub label: String,
    /// "12h" | "2h" | "3h" | "6h" | "9h" | "10h".
    pub slot: String,
    /// "keys" | "url" | "open" | "run".
    pub kind: String,
    /// Tổ hợp phím / URL / đường dẫn / chương trình.
    pub value: String,
    /// Tham số cho `run`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub args: String,
    /// `true` = thay luôn cánh chính ở `slot` (thả trên cánh là chạy hành động này)
    /// thay vì chỉ hiện thành chip ở vòng phụ.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Tên file `.exe` (vd `winword.exe`) → tự dùng profile này khi trỏ vào app đó.
    pub apps: Vec<String>,
    pub actions: Vec<CustomAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_search: Option<bool>,
}

impl Profile {
    pub fn has_document_search(&self) -> bool {
        self.document_search
            .unwrap_or_else(|| self.name.trim() == "Học tập")
    }
}

fn act(label: &str, slot: &str, kind: &str, value: &str) -> CustomAction {
    CustomAction {
        label: label.into(),
        slot: slot.into(),
        kind: kind.into(),
        value: value.into(),
        ..Default::default()
    }
}

fn apps(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Profile mẫu theo hệ điều hành đang chạy.
pub fn defaults() -> Vec<Profile> {
    if cfg!(target_os = "macos") {
        mac_defaults()
    } else {
        windows_defaults()
    }
}

/// Profile mẫu cho Windows (tên file `.exe`).
pub fn windows_defaults() -> Vec<Profile> {
    vec![
        Profile {
            name: "Học tập".into(),
            document_search: Some(true),
            apps: apps(&[
                "winword.exe",
                "powerpnt.exe",
                "onenote.exe",
                "acrord32.exe",
                "acrobat.exe",
                "sumatrapdf.exe",
            ]),
            actions: vec![
                act("Google Dịch", "6h", "url", "https://translate.google.com"),
                act("Máy tính", "3h", "run", "calc.exe"),
            ],
        },
        Profile {
            name: "Lập trình".into(),
            document_search: None,
            apps: apps(&[
                "code.exe",
                "cursor.exe",
                "windowsterminal.exe",
                "devenv.exe",
                "idea64.exe",
                "pycharm64.exe",
            ]),
            actions: vec![
                act("GitHub", "6h", "url", "https://github.com"),
                act("Task Manager", "3h", "keys", "Ctrl+Shift+Esc"),
            ],
        },
        Profile {
            name: "Thiết kế".into(),
            document_search: None,
            apps: apps(&["figma.exe", "photoshop.exe", "illustrator.exe", "canva.exe"]),
            actions: vec![
                act("Coolors", "6h", "url", "https://coolors.co"),
                act("Paint", "3h", "run", "mspaint.exe"),
            ],
        },
    ]
}

pub fn slot_of(s: &str) -> Option<Slot> {
    match s.trim().to_ascii_lowercase().as_str() {
        "12h" | "12" => Some(Slot::Pin),
        "2h" | "2" => Some(Slot::SnapLens),
        "3h" | "3" => Some(Slot::SnapRight),
        #[cfg(windows)]
        "island" => Some(Slot::Island),
        #[cfg(windows)]
        "history" => Some(Slot::History),
        "6h" | "6" => Some(Slot::Smart),
        "9h" | "9" => Some(Slot::SnapLeft),
        "10h" | "10" => Some(Slot::TextTools),
        _ => None,
    }
}

/// Hành động thay cánh chính `slot` của profile `profile` (hàng đầu tiên có `main`).
pub fn main_action(list: &[Profile], profile: usize, slot: Slot) -> Option<(usize, &CustomAction)> {
    list.get(profile)?
        .actions
        .iter()
        .enumerate()
        .find(|(_, a)| {
            a.main
                && slot_of(&a.slot) == Some(slot)
                && !blank(a)
                && KINDS.contains(&a.kind.as_str())
        })
}

/// Bật / tắt `main` cho hàng `row`; mỗi cánh chỉ giữ 1 hàng `main` (tắt các hàng cùng cánh).
pub fn toggle_main(actions: &mut [CustomAction], row: usize) {
    let Some(a) = actions.get(row) else {
        return;
    };
    let on = !a.main;
    let slot = slot_of(&a.slot);
    for (i, b) in actions.iter_mut().enumerate() {
        if i == row {
            b.main = on;
        } else if on && slot_of(&b.slot) == slot {
            b.main = false;
        }
    }
}

/// Sau khi đổi cánh của hàng `row`: nếu hàng đang `main` thì bỏ `main` ở hàng khác cùng cánh mới.
pub fn fix_main_after_slot_change(actions: &mut [CustomAction], row: usize) {
    if actions.get(row).is_some_and(|a| a.main) {
        let slot = slot_of(&actions[row].slot);
        for (i, b) in actions.iter_mut().enumerate() {
            if i != row && slot_of(&b.slot) == slot {
                b.main = false;
            }
        }
    }
}

/// Profile dùng cho lần mở này: app khớp trước, không thì profile đang chọn.
pub fn pick(profiles: &[Profile], active: usize, exe: Option<&str>) -> usize {
    if let Some(exe) = exe {
        let exe = exe.to_ascii_lowercase();
        if let Some(i) = profiles
            .iter()
            .position(|p| p.apps.iter().any(|a| a.trim().eq_ignore_ascii_case(&exe)))
        {
            return i;
        }
    }
    if profiles.is_empty() {
        0
    } else {
        active.min(profiles.len() - 1)
    }
}

/// Profile mẫu cho macOS (bundle id / tên app, phím ⌘).
pub fn mac_defaults() -> Vec<Profile> {
    vec![
        Profile {
            name: "Học tập".into(),
            document_search: None,
            apps: apps(&[
                "com.microsoft.Word",
                "com.microsoft.Powerpoint",
                "com.apple.iWork.Pages",
                "com.apple.Preview",
                "com.adobe.Reader",
            ]),
            actions: vec![
                act("Google Dịch", "6h", "url", "https://translate.google.com"),
                act("Máy tính", "3h", "open", "Calculator"),
            ],
        },
        Profile {
            name: "Lập trình".into(),
            document_search: None,
            apps: apps(&[
                "com.microsoft.VSCode",
                "com.todesktop.230313mzl4w4u92",
                "com.apple.Terminal",
                "com.googlecode.iterm2",
                "com.jetbrains.intellij",
            ]),
            actions: vec![
                act("GitHub", "6h", "url", "https://github.com"),
                act("Activity Monitor", "3h", "open", "Activity Monitor"),
            ],
        },
        Profile {
            name: "Thiết kế".into(),
            document_search: None,
            apps: apps(&[
                "com.figma.Desktop",
                "com.adobe.Photoshop",
                "com.adobe.illustrator",
            ]),
            actions: vec![
                act("Coolors", "6h", "url", "https://coolors.co"),
                act("Chụp màn hình", "3h", "keys", "Cmd+Shift+5"),
            ],
        },
    ]
}

/// Thứ tự cánh / loại khi bấm chip để đổi trong Studio.
#[cfg(windows)]
pub const SLOTS: [&str; 8] = ["12h", "2h", "3h", "6h", "island", "history", "9h", "10h"];
#[cfg(not(windows))]
pub const SLOTS: [&str; 6] = ["12h", "2h", "3h", "6h", "9h", "10h"];
pub const KINDS: [&str; 4] = ["keys", "url", "open", "run"];

/// Giá trị kế tiếp trong `list` (không khớp → phần tử đầu).
pub fn next_of(list: &[&str], cur: &str) -> String {
    let i = list.iter().position(|s| s.eq_ignore_ascii_case(cur.trim()));
    list[i.map_or(0, |i| (i + 1) % list.len())].to_string()
}

/// Gộp chương trình + tham số thành 1 dòng để sửa trong 1 ô: `"C:\a b\x.exe" -v`.
pub fn join_cmd(value: &str, args: &str) -> String {
    let v = value.trim();
    let v = if v.contains(' ') && !v.starts_with('"') {
        format!("\"{v}\"")
    } else {
        v.to_string()
    };
    match args.trim() {
        "" => v,
        a => format!("{v} {a}"),
    }
}

/// Tách ngược dòng lệnh → (chương trình, tham số). Chương trình là phần trong `"…"` đầu tiên,
/// hoặc tới `.exe` đầu tiên (đường dẫn có dấu cách vẫn đúng), hoặc tới dấu cách đầu tiên.
pub fn split_cmd(s: &str) -> (String, String) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        return match rest.find('"') {
            Some(end) => (
                rest[..end].trim().to_string(),
                rest[end + 1..].trim().to_string(),
            ),
            None => (rest.trim().to_string(), String::new()),
        };
    }
    // `to_ascii_lowercase` giữ nguyên vị trí byte → cắt `s` bằng chỉ số của `lower` an toàn.
    let lower = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(".exe") {
        let end = from + i + 4;
        if end == s.len() || s[end..].starts_with(' ') {
            return (s[..end].to_string(), s[end..].trim().to_string());
        }
        from = end;
    }
    match s.split_once(' ') {
        Some((a, b)) => (a.to_string(), b.trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

/// `"code.exe, cursor.exe; idea64.exe"` → danh sách tên app.
pub fn parse_apps(s: &str) -> Vec<String> {
    s.split([',', ';', '\n'])
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect()
}

fn blank(a: &CustomAction) -> bool {
    a.label.trim().is_empty() && a.value.trim().is_empty()
}

/// Kiểm tra trước khi lưu. Lỗi → (chỉ số profile, thông báo). Bỏ qua hàng trống.
#[cfg(any(not(windows), test))]
pub fn validate(list: &[Profile], vi: bool) -> Result<(), (usize, String)> {
    validate_fields(list, vi).map_err(|(profile, _, message)| (profile, message))
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidField {
    Name,
    Label(usize),
    Value(usize),
    Slot(usize),
    Kind(usize),
}

pub fn validate_fields(list: &[Profile], vi: bool) -> Result<(), (usize, InvalidField, String)> {
    let t = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    for (i, p) in list.iter().enumerate() {
        let name = p.name.trim();
        if name.is_empty() {
            return Err((
                i,
                InvalidField::Name,
                t("Profile chưa có tên", "Profile needs a name"),
            ));
        }
        for (j, a) in p.actions.iter().enumerate().filter(|(_, a)| !blank(a)) {
            let row = j + 1;
            let err = if a.label.trim().is_empty() {
                Some((InvalidField::Label(j), t("thiếu tên nút", "missing label")))
            } else if a.value.trim().is_empty() {
                Some((InvalidField::Value(j), t("thiếu giá trị", "missing value")))
            } else if slot_of(&a.slot).is_none() {
                Some((
                    InvalidField::Slot(j),
                    t("cánh không hợp lệ", "invalid slot"),
                ))
            } else if !KINDS.contains(&a.kind.as_str()) {
                Some((
                    InvalidField::Kind(j),
                    t("loại không hợp lệ", "invalid kind"),
                ))
            } else if a.kind == "keys" && parse_keys(&a.value).is_none() {
                Some((InvalidField::Value(j), t("tổ hợp phím sai", "invalid keys")))
            } else {
                None
            };
            if let Some((field, e)) = err {
                // Profile lỗi được chọn sẵn trong Studio → chỉ cần số hàng (chân trang hẹp).
                let r = if vi { "Hàng" } else { "Row" };
                return Err((i, field, format!("{r} {row}: {e}")));
            }
        }
    }
    Ok(())
}

/// `https://…`, `mailto:`, `ms-settings:display`, `spotify:` có scheme;
/// `github.com`, `localhost:3000` (sau `:` là số cổng) thì không.
pub fn has_scheme(v: &str) -> bool {
    let Some((head, rest)) = v.trim().split_once(':') else {
        return false;
    };
    let ok_head = head.len() >= 2
        && head.starts_with(|c: char| c.is_ascii_alphabetic())
        && head
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    ok_head && (!rest.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with("//"))
}

/// Chuẩn hóa để lưu: cắt khoảng trắng, bỏ hàng trống, URL thiếu scheme → thêm `https://`.
pub fn clean(list: &[Profile]) -> Vec<Profile> {
    list.iter()
        .map(|p| Profile {
            name: p.name.trim().to_string(),
            document_search: p.document_search,
            apps: parse_apps(&p.apps.join(",")),
            actions: p
                .actions
                .iter()
                .filter(|a| !blank(a))
                .map(|a| {
                    let mut a = CustomAction {
                        label: a.label.trim().to_string(),
                        slot: a.slot.trim().to_string(),
                        kind: a.kind.trim().to_string(),
                        value: a.value.trim().to_string(),
                        args: a.args.trim().to_string(),
                        main: a.main,
                    };
                    if a.kind == "url" && !has_scheme(&a.value) {
                        a.value = format!("https://{}", a.value);
                    }
                    a
                })
                .collect(),
        })
        .collect()
}

/// `"Ctrl+Shift+T"` → (phím bổ trợ, phím chính).
pub fn parse_keys(s: &str) -> Option<(Vec<VIRTUAL_KEY>, VIRTUAL_KEY)> {
    let parts: Vec<String> = s
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    let (last, mods) = parts.split_last()?;
    let mods = mods
        .iter()
        .map(|m| match m.as_str() {
            "ctrl" | "control" => Some(VK_CONTROL),
            "shift" => Some(VK_SHIFT),
            "alt" | "option" | "opt" => Some(VK_MENU),
            // Trên Mac phím `Win` chính là ⌘ Command.
            "win" | "windows" | "cmd" | "command" => Some(VK_LWIN),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let key = match last.as_str() {
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
            VIRTUAL_KEY(k.to_ascii_uppercase().as_bytes()[0] as u16)
        }
        k if k.starts_with('f') && k.len() <= 3 => {
            let n: u16 = k[1..].parse().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            VIRTUAL_KEY(VK_F1.0 + n - 1)
        }
        "enter" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pgup" | "pageup" => VK_PRIOR,
        "pgdn" | "pagedown" => VK_NEXT,
        "del" | "delete" => VK_DELETE,
        "ins" | "insert" => VK_INSERT,
        "backspace" => VK_BACK,
        "`" | "~" => VK_OEM_3,
        // Dấu câu: dùng tên (`Ctrl+Plus`) vì `+` là ký tự nối tổ hợp.
        "plus" | "=" => VK_OEM_PLUS,
        "minus" | "-" => VK_OEM_MINUS,
        "period" | "." => VK_OEM_PERIOD,
        "comma" | "," => VK_OEM_COMMA,
        "slash" | "/" => VK_OEM_2,
        "backslash" | "\\" => VK_OEM_5,
        "semicolon" | ";" => VK_OEM_1,
        "[" => VK_OEM_4,
        "]" => VK_OEM_6,
        "'" | "quote" => VK_OEM_7,
        "prtsc" | "printscreen" => VK_SNAPSHOT,
        "pause" => VK_PAUSE,
        "apps" | "menu" => VK_APPS,
        // Phím media / âm lượng (gửi toàn hệ thống, app nào đang phát nhạc cũng nhận).
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "medianext" => VK_MEDIA_NEXT_TRACK,
        "mediaprev" => VK_MEDIA_PREV_TRACK,
        "mediastop" => VK_MEDIA_STOP,
        "volup" => VK_VOLUME_UP,
        "voldown" => VK_VOLUME_DOWN,
        "volmute" | "mute" => VK_VOLUME_MUTE,
        _ => return None,
    };
    Some((mods, key))
}

/// Escape giá trị để nằm gọn trong 1 tham số theo quy tắc `CommandLineToArgvW` / MSVCRT:
/// `"` → `\"` (nhân đôi các `\` đứng trước); `\` cuối được nhân đôi nếu ngay sau là `"` đóng.
/// Nhờ vậy chữ bôi đen chứa `"` không phá được dấu nháy để chèn thêm tham số.
fn escape_arg(v: &str, closing_quote: bool) -> String {
    let mut out = String::with_capacity(v.len() + 8);
    let mut slashes = 0usize;
    for c in v.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            '\0' => {}
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    let n = if closing_quote { slashes * 2 } else { slashes };
    out.extend(std::iter::repeat_n('\\', n));
    out
}

/// Cập nhật trạng thái đang nằm trong dấu nháy kép `"` khi duyệt đoạn chuỗi đứng trước placeholder.
fn scan_quote_state(mut in_quotes: bool, s: &str) -> bool {
    let mut slashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                if slashes.is_multiple_of(2) {
                    in_quotes = !in_quotes;
                }
                slashes = 0;
            }
            _ => slashes = 0,
        }
    }
    in_quotes
}

/// Chương trình có phải batch script / shell Windows (`.bat`, `.cmd`, `cmd.exe`, hoặc script qua `PATHEXT`) không.
pub fn is_batch_program(program: &str) -> bool {
    let clean = program
        .trim()
        .trim_matches('"')
        .trim_end_matches([' ', '.'])
        .to_ascii_lowercase();
    if clean.is_empty() {
        return false;
    }
    let basename = clean
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&clean);
    if basename == "cmd" || basename == "cmd.exe" {
        return true;
    }
    if basename.ends_with(".bat")
        || basename.ends_with(".cmd")
        || basename.ends_with(".btm")
        || basename.ends_with(".vbs")
        || basename.ends_with(".vbe")
        || basename.ends_with(".wsf")
        || basename.ends_with(".wsh")
    {
        return true;
    }
    // Tên không có đuôi mở rộng: nếu tồn tại tệp .bat/.cmd cùng tên (theo PATHEXT) thì chặn luôn.
    if !basename.contains('.') {
        let p = Path::new(program.trim().trim_matches('"'));
        for ext in ["bat", "cmd", "btm"] {
            if p.with_extension(ext).exists() {
                return true;
            }
        }
    }
    false
}

/// Giá trị có chứa ký tự đặc biệt của `cmd.exe` có thể gây chèn lệnh trong `.bat`/`.cmd` không.
pub fn has_cmd_metachars(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '&' | '|' | '^' | '%' | '!' | '<' | '>' | '"' | '\r' | '\n' | '\0'))
}

/// Điền `{text}` / `{file}` vào tham số lệnh (đã escape an toàn, mỗi chỗ chỉ thay 1 lần).
/// Placeholder nằm ngoài dấu nháy kép sẽ được tự bọc `"..."` để khoảng trắng không tách tham số.
pub fn expand_args(args: &str, text: &str, file: &str) -> String {
    let mut out = String::with_capacity(args.len() + text.len() + file.len() + 8);
    let mut rest = args;
    let mut in_quotes = false;
    loop {
        let next = [("{text}", text), ("{file}", file)]
            .into_iter()
            .filter_map(|(k, v)| rest.find(k).map(|i| (i, k, v)))
            .min_by_key(|(i, _, _)| *i);
        let Some((i, k, v)) = next else {
            out.push_str(rest);
            return out;
        };
        let prefix = &rest[..i];
        out.push_str(prefix);
        in_quotes = scan_quote_state(in_quotes, prefix);
        rest = &rest[i + k.len()..];
        if in_quotes {
            out.push_str(&escape_arg(v, rest.starts_with('"')));
        } else {
            // Nếu ngay trước dấu nháy mở có N dấu `\`, nhân đôi để `\` không escape dấu nháy mở.
            let trailing_slashes = out.chars().rev().take_while(|&c| c == '\\').count();
            out.extend(std::iter::repeat_n('\\', trailing_slashes));
            out.push('"');
            out.push_str(&escape_arg(v, true));
            out.push('"');
        }
    }
}

/// Mở rộng tham số và chặn ký tự đặc biệt `cmd.exe` khi chạy file `.bat`/`.cmd`.
pub fn expand_args_safe(
    program: &str,
    args: &str,
    text: &str,
    file: &str,
    vi: bool,
) -> Result<String, String> {
    if is_batch_program(program) {
        let bad_text = args.contains("{text}") && has_cmd_metachars(text);
        let bad_file = args.contains("{file}") && has_cmd_metachars(file);
        if bad_text || bad_file {
            return Err(if vi {
                "Từ chối chạy .bat/.cmd vì {text}/{file} chứa ký tự đặc biệt của cmd (& | ^ % ! < > \")."
            } else {
                "Refused to run .bat/.cmd because {text}/{file} contains cmd.exe metacharacters (& | ^ % ! < > \")."
            }
            .into());
        }
    }
    Ok(expand_args(args, text, file))
}

pub fn export(path: &Path, profiles: &[Profile]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// Một hành động có rủi ro trong file profile sắp nhập.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiskyAction {
    pub kind: String,
    pub label: String,
    pub value: String,
    pub args: String,
}

impl RiskyAction {
    /// Toàn bộ lệnh + tham số (không che giấu `args` của `run`).
    pub fn display_command(&self) -> String {
        let v = self.value.trim();
        let a = self.args.trim();
        if a.is_empty() {
            v.to_string()
        } else {
            format!("{v} {a}")
        }
    }
}

/// Các hành động có thể mở tệp, chạy lệnh hoặc kích hoạt giao thức riêng.
pub fn risky_actions(profiles: &[Profile]) -> Vec<RiskyAction> {
    profiles
        .iter()
        .flat_map(|p| &p.actions)
        .filter(|a| match a.kind.trim() {
            "run" | "open" => true,
            "url" => {
                let url = a.value.trim().to_ascii_lowercase();
                !url.starts_with("https://") && !url.starts_with("http://")
            }
            _ => false,
        })
        .map(|a| RiskyAction {
            kind: a.kind.trim().to_string(),
            label: a.label.clone(),
            value: a.value.clone(),
            args: a.args.clone(),
        })
        .collect()
}

pub fn import_warning(profiles: &[Profile], vi: bool) -> Option<String> {
    let actions = risky_actions(profiles);
    if actions.is_empty() {
        return None;
    }
    let total = actions.len();
    let mut text = if vi {
        format!("Phát hiện {total} hành động có thể chạy chương trình, mở tệp hoặc liên kết ngoài web:")
    } else {
        format!("Found {total} action(s) that can run programs, open files, or launch non-web links:")
    };
    // Không để nhãn/lệnh chứa ký tự xuống dòng hoặc NUL che phần cảnh báo; liệt kê ĐỦ tất cả mục.
    let line = |s: &str| s.replace(char::is_control, " ");
    for a in &actions {
        text.push_str(&format!(
            "\n• [{}] {} — {}",
            line(&a.kind),
            line(&a.label),
            line(&a.display_command())
        ));
    }
    text.push_str(if vi {
        "\n\nBạn có tin nguồn này và muốn nhập profile không?"
    } else {
        "\n\nDo you trust the source and want to import these profiles?"
    });
    Some(text)
}

/// Nhập profile từ file (mảng profile, hoặc 1 profile đơn lẻ).
pub fn import(path: &Path) -> Result<Vec<Profile>, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > 1_048_576 {
        return Err("File quá lớn (> 1 MB)".into());
    }
    let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let list: Vec<Profile> = serde_json::from_str::<Vec<Profile>>(&s)
        .or_else(|_| serde_json::from_str::<Profile>(&s).map(|p| vec![p]))
        .map_err(|_| "Không phải file profile PieWheel hợp lệ".to_string())?;
    let list: Vec<Profile> = list
        .into_iter()
        .filter(|p| !p.name.trim().is_empty())
        .collect();
    if list.is_empty() {
        return Err("File không có profile nào".into());
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risky_actions_show_full_args_and_never_hide_after_five() {
        let mut list = vec![Profile {
            actions: vec![
                act("Web", "2h", "url", " HTTPS://example.org"),
                act("Web", "3h", "url", "http://example.org"),
                act("Copy", "6h", "keys", "Ctrl+C"),
            ],
            ..Default::default()
        }];
        assert!(import_warning(&list, false).is_none());
        list[0].actions.push(CustomAction {
            label: "Script".into(),
            slot: "2h".into(),
            kind: "run".into(),
            value: "powershell.exe".into(),
            args: "-NoProfile -File secret.ps1 {text}".into(),
            main: false,
        });
        list.push(Profile {
            actions: vec![
                act("Doc", "3h", "open", "demo.pdf"),
                act("Mail", "6h", "url", "mailto:test@example.org"),
                act("File", "6h", "url", "file:///demo"),
                act("Local\nlink", "6h", "url", "custom:demo"),
                CustomAction {
                    label: "SixthHidden".into(),
                    slot: "9h".into(),
                    kind: "run".into(),
                    value: "cmd.exe".into(),
                    args: "/c whoami".into(),
                    main: false,
                },
            ],
            ..Default::default()
        });
        let actions = risky_actions(&list);
        assert_eq!(actions.len(), 6);
        assert_eq!(
            actions[0].display_command(),
            "powershell.exe -NoProfile -File secret.ps1 {text}"
        );
        assert_eq!(actions[5].display_command(), "cmd.exe /c whoami");
        for (vi, header_num) in [(true, "Phát hiện 6 hành động"), (false, "Found 6 action(s)")] {
            let warning = import_warning(&list, vi).unwrap();
            assert!(warning.contains(header_num), "{warning}");
            assert_eq!(warning.matches("\n• ").count(), 6);
            assert!(warning.contains("powershell.exe -NoProfile -File secret.ps1 {text}"));
            assert!(warning.contains("Local link — custom:demo"));
            assert!(warning.contains("SixthHidden — cmd.exe /c whoami"));
        }
    }

    #[test]
    fn mac_defaults_are_valid() {
        let d = mac_defaults();
        assert_eq!(validate(&d, true), Ok(()));
        assert_eq!(clean(&d), d);
        assert_eq!(pick(&d, 0, Some("com.microsoft.VSCode")), 1);
    }

    #[test]
    fn main_action_one_per_slot() {
        let mut list = defaults();
        let acts = &mut list[0].actions;
        acts.push(act("B", "6h", "url", "b.vn"));
        // "Google Dịch" (hàng 0) và "B" (hàng 2) cùng cánh 6h.
        toggle_main(acts, 0);
        assert!(acts[0].main);
        toggle_main(acts, 2);
        assert!(
            !acts[0].main && acts[2].main,
            "bật hàng mới tắt hàng cũ cùng cánh"
        );
        assert_eq!(main_action(&list, 0, Slot::Smart).map(|(i, _)| i), Some(2));
        assert_eq!(main_action(&list, 0, Slot::Pin), None);
        assert_eq!(main_action(&list, 9, Slot::Smart), None);
        // Đổi cánh hàng 0 sang 6h khi nó đang main → hàng 2 mất main.
        let acts = &mut list[0].actions;
        acts[0].slot = "3h".into();
        toggle_main(acts, 0);
        acts[0].slot = "6h".into();
        fix_main_after_slot_change(acts, 0);
        assert!(acts[0].main && !acts[2].main);
        toggle_main(acts, 0);
        assert!(!acts[0].main);
    }

    #[test]
    fn main_flag_roundtrips_and_stays_compact() {
        let mut a = act("X", "2h", "keys", "Ctrl+C");
        let json = serde_json::to_string(&a).unwrap();
        assert!(!json.contains("main"), "main=false không ghi ra file");
        a.main = true;
        let back: CustomAction = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert!(back.main);
        let cleaned = clean(&[Profile {
            name: "p".into(),
            document_search: None,
            apps: vec![],
            actions: vec![a],
        }]);
        assert!(cleaned[0].actions[0].main);
    }

    #[test]
    fn document_search_supports_old_profiles_and_explicit_overrides() {
        let old: Profile = serde_json::from_str(r#"{"name":"Học tập"}"#).unwrap();
        assert!(old.has_document_search());
        let mut profile = windows_defaults().remove(0);
        profile.name = "Ôn thi".into();
        assert!(clean(&[profile.clone()])[0].has_document_search());
        profile.document_search = Some(false);
        assert!(!profile.has_document_search());
    }

    #[test]
    fn defaults_are_valid() {
        let d = defaults();
        assert_eq!(d.len(), 3);
        for p in &d {
            for a in &p.actions {
                assert!(slot_of(&a.slot).is_some(), "{}", a.slot);
                assert!(["keys", "url", "open", "run"].contains(&a.kind.as_str()));
                if a.kind == "keys" {
                    assert!(parse_keys(&a.value).is_some(), "{}", a.value);
                }
            }
        }
    }

    #[test]
    fn picks_by_app_then_active() {
        let d = windows_defaults();
        assert_eq!(pick(&d, 0, Some("Code.exe")), 1);
        assert_eq!(pick(&d, 2, Some("WINWORD.EXE")), 0);
        assert_eq!(pick(&d, 2, Some("chrome.exe")), 2);
        assert_eq!(pick(&d, 9, None), 2);
        assert_eq!(pick(&[], 3, None), 0);
    }

    #[test]
    fn key_parsing() {
        let (m, k) = parse_keys("Ctrl+Shift+T").unwrap();
        assert_eq!(m, vec![VK_CONTROL, VK_SHIFT]);
        assert_eq!(k, VIRTUAL_KEY(b'T' as u16));
        assert_eq!(parse_keys("alt + f4").unwrap(), (vec![VK_MENU], VK_F4));
        assert_eq!(
            parse_keys("Win+Shift+S").unwrap().1,
            VIRTUAL_KEY(b'S' as u16)
        );
        assert_eq!(parse_keys("F12").unwrap(), (vec![], VK_F12));
        assert!(parse_keys("Ctrl+").is_none());
        assert!(parse_keys("Hyper+K").is_none());
        assert!(parse_keys("F30").is_none());
        assert_eq!(parse_keys("Ctrl+Plus").unwrap().1, VK_OEM_PLUS);
        assert_eq!(parse_keys("Ctrl+Slash").unwrap().1, VK_OEM_2);
        assert_eq!(parse_keys("Ctrl+\\").unwrap().1, VK_OEM_5);
        assert_eq!(
            parse_keys("Win+Period").unwrap(),
            (vec![VK_LWIN], VK_OEM_PERIOD)
        );
        assert_eq!(
            parse_keys("PlayPause").unwrap(),
            (vec![], VK_MEDIA_PLAY_PAUSE)
        );
        assert_eq!(parse_keys("Ctrl+Shift+[").unwrap().1, VK_OEM_4);
        assert_eq!(parse_keys("Win+PrtSc").unwrap().1, VK_SNAPSHOT);
    }

    #[test]
    fn args_expand() {
        assert_eq!(
            expand_args(r#"-c "{text}" "{file}""#, "abc", r"D:\a.py"),
            r#"-c "abc" "D:\a.py""#
        );
        // Dấu nháy trong chữ bôi đen bị escape → vẫn là 1 tham số.
        assert_eq!(
            expand_args(r#"-File s.ps1 "{text}""#, r#"x" -evil "y"#, ""),
            r#"-File s.ps1 "x\" -evil \"y""#
        );
        // `\` cuối trước dấu nháy đóng được nhân đôi; placeholder chưa bọc nháy tự bọc `"..."`.
        assert_eq!(expand_args(r#""{file}""#, "", r"D:\dir\"), r#""D:\dir\\""#);
        assert_eq!(expand_args("{file}", "", r"D:\dir\"), r#""D:\dir\\""#);
        assert_eq!(
            expand_args("-p {text} --file={file}", "hello world", r"C:\My Docs\a.txt"),
            r#"-p "hello world" --file="C:\My Docs\a.txt""#
        );
        // `\"` trong chữ → `\\\"` nằm trong nháy kép tự bọc.
        assert_eq!(expand_args("{text}", r#"a\"b"#, ""), r#""a\\\"b""#);
        // Chữ chứa `{file}` không bị thay lần 2.
        assert_eq!(expand_args("{text} {file}", "{file}", "F"), r#""{file}" "F""#);
    }

    #[test]
    fn batch_cmd_hardening() {
        assert!(is_batch_program(r"D:\scripts\run.bat"));
        assert!(is_batch_program(r#""C:\Tools\Build.CMD""#));
        assert!(is_batch_program("helper.bat . "));
        assert!(!is_batch_program("powershell.exe"));
        assert!(!is_batch_program("notepad.exe"));

        // Tham số sạch vẫn chạy được với .bat/.cmd.
        assert_eq!(
            expand_args_safe("run.bat", "{file}", "", r"C:\My Docs\lab 1.pdf", true).unwrap(),
            r#""C:\My Docs\lab 1.pdf""#
        );
        // Ký tự đặc biệt cmd.exe (& | ^ % ! < > ") bị chặn với .bat/.cmd.
        for bad in ["a & calc", "a|b", "a^b", "%COMSPEC%", "!VAR!", "a<b", "a>b", "a\"b", "a\nb"] {
            assert!(
                expand_args_safe("run.bat", "{text}", bad, "", false).is_err(),
                "{bad}"
            );
            assert!(
                expand_args_safe("run.cmd", "{file}", "", bad, true).is_err(),
                "{bad}"
            );
            // File .exe thường không bị chặn vì không qua cmd.exe (đã escape argv an toàn).
            assert!(expand_args_safe("tool.exe", "{text}", bad, "", false).is_ok());
        }
    }

    /// Kiểm bằng chính bộ tách tham số của Windows.
    #[cfg(windows)]
    #[test]
    fn windows_parses_one_arg() {
        use windows::Win32::UI::Shell::CommandLineToArgvW;
        let argv = |cmd: &str| -> Vec<String> {
            let w = windows::core::HSTRING::from(cmd);
            let mut n = 0i32;
            unsafe {
                let p = CommandLineToArgvW(&w, &mut n);
                assert!(!p.is_null());
                let v = (0..n as usize)
                    .map(|i| (*p.add(i)).to_string().unwrap())
                    .collect();
                let _ = windows::Win32::Foundation::LocalFree(windows::Win32::Foundation::HLOCAL(
                    p as *mut _,
                ));
                v
            }
        };
        for nasty in [
            r#"x" -evil "y"#,
            r#"a\"b"#,
            r"tail\",
            r#"" & calc & ""#,
            "hello world with spaces",
            "dòng 1\nđường \"2\"",
        ] {
            for tmpl in [r#""{text}""#, "{text}"] {
                let cmd = format!("prog.exe -File s.ps1 {}", expand_args(tmpl, nasty, ""));
                assert_eq!(
                    argv(&cmd),
                    vec!["prog.exe", "-File", "s.ps1", nasty],
                    "{tmpl} / {nasty}"
                );
            }
            // Kiểm cả tiền tố có `\` ngay trước placeholder chưa bọc nháy.
            let cmd = format!("prog.exe {}", expand_args(r"D:\{file}", "", nasty));
            assert_eq!(
                argv(&cmd),
                vec!["prog.exe".to_string(), format!(r"D:\{nasty}")],
                "backslash prefix / {nasty}"
            );
        }
    }

    #[test]
    fn cmd_join_split_roundtrip() {
        for (v, a) in [
            ("calc.exe", ""),
            ("notepad.exe", "{file}"),
            (r"C:\Program Files\App\x.exe", "-v \"{text}\""),
            (r"D:\My Scripts\run.bat", "a b"),
            ("powershell", "-File s.ps1"),
        ] {
            assert_eq!(split_cmd(&join_cmd(v, a)), (v.into(), a.into()), "{v}");
        }
        // Người dùng gõ đường dẫn có dấu cách mà không đặt trong nháy.
        assert_eq!(
            split_cmd(r"C:\Program Files\Git\git-bash.exe --cd=D:\"),
            (
                r"C:\Program Files\Git\git-bash.exe".into(),
                r"--cd=D:\".into()
            )
        );
        // `.exe` nằm giữa tên (không phải đuôi) thì bỏ qua.
        assert_eq!(
            split_cmd("my.exeptional.bat x"),
            ("my.exeptional.bat".into(), "x".into())
        );
        assert_eq!(split_cmd("  "), (String::new(), String::new()));
    }

    #[test]
    fn slot_kind_cycle() {
        assert_eq!(
            next_of(&SLOTS, "6h"),
            if cfg!(windows) { "island" } else { "9h" }
        );
        assert_eq!(next_of(&SLOTS, "10h"), "12h");
        for (name, slot) in SLOTS.iter().zip(Slot::ALL) {
            assert_eq!(slot_of(name), Some(slot));
        }
        assert_eq!(next_of(&KINDS, "run"), "keys");
        assert_eq!(next_of(&KINDS, "??"), "keys");
        assert!(SLOTS.iter().all(|s| slot_of(s).is_some()));
    }

    #[test]
    fn validate_and_clean() {
        let mut p = defaults();
        assert!(validate(&p, true).is_ok());
        // Hàng trống được bỏ qua và bị xóa khi lưu.
        p[0].actions.push(CustomAction::default());
        assert!(validate(&p, true).is_ok());
        assert_eq!(clean(&p)[0].actions.len(), 2);
        p[1].actions.push(act("X", "6h", "keys", "Hyper+K"));
        assert_eq!(
            validate_fields(&p, true).unwrap_err().1,
            InvalidField::Value(2)
        );
        let e = validate(&p, false).unwrap_err();
        assert_eq!(e.0, 1);
        assert_eq!(e.1, "Row 3: invalid keys");
        p[1].actions.pop();
        p[2].actions.push(act("", "6h", "url", "a.com"));
        assert_eq!(
            validate_fields(&p, false).unwrap_err().1,
            InvalidField::Label(2)
        );
        assert!(validate(&p, true).unwrap_err().1.contains("thiếu tên nút"));
        p[2].actions.pop();
        p[2].name = "  ".into();
        assert_eq!(validate(&p, true).unwrap_err().0, 2);
        let c = clean(&[Profile {
            name: " A ".into(),
            document_search: None,
            apps: vec![" code.exe ".into(), "".into()],
            actions: vec![
                act(" Gh ", "6h", "url", " github.com "),
                act("Mail", "6h", "url", "mailto:a@b.c"),
            ],
        }]);
        assert_eq!(c[0].name, "A");
        assert_eq!(c[0].apps, vec!["code.exe"]);
        assert_eq!(c[0].actions[0].value, "https://github.com");
        assert_eq!(c[0].actions[1].value, "mailto:a@b.c");
        for (v, want) in [
            ("https://a.com", true),
            ("ms-settings:display", true),
            ("shell:Downloads", true),
            ("spotify:", true),
            ("github.com", false),
            ("localhost:3000", false),
            ("a.com:8080/x", false),
            ("http://localhost:3000", true),
            ("://foo", false),
            ("123://foo", false),
            ("a://ok", false),
        ] {
            assert_eq!(has_scheme(v), want, "{v}");
        }
        assert_eq!(
            parse_apps("a.exe, b.exe;;c.exe"),
            vec!["a.exe", "b.exe", "c.exe"]
        );
    }

    #[test]
    fn export_import_roundtrip() {
        let p = std::env::temp_dir().join(format!("pw_prof_{}.json", std::process::id()));
        export(&p, &defaults()).unwrap();
        assert_eq!(import(&p).unwrap(), defaults());
        std::fs::write(&p, r#"{"name":"Riêng","apps":["x.exe"]}"#).unwrap();
        assert_eq!(import(&p).unwrap()[0].name, "Riêng");
        std::fs::write(&p, r#"[{"name":"  "}]"#).unwrap();
        assert!(import(&p).is_err());
        std::fs::write(&p, "rác").unwrap();
        assert!(import(&p).is_err());
        let _ = std::fs::remove_file(&p);
    }
}
