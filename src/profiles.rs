//! Smart Profiles & Custom Actions (v2.0).
//!
//! - Profile = tên + danh sách app (tên `.exe`) tự kích hoạt + các hành động tự định nghĩa.
//! - Không app nào khớp → dùng profile đang chọn (cuộn chuột ở tâm vòng tròn để đổi).
//! - Hành động tự định nghĩa hiện thành chip trên vòng phụ của cánh `slot`:
//!   `keys` (tổ hợp phím), `url`, `open` (file/thư mục), `run` (chạy lệnh ẩn console;
//!   `args` nhận `{text}` = chữ đang bôi đen, `{file}` = file đang chọn trong Explorer).
//! - Xuất / nhập `.json` để sao lưu hoặc chia sẻ cho bạn bè.

use crate::geometry::Slot;
use serde::{Deserialize, Serialize};
use std::path::Path;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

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
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Tên file `.exe` (vd `winword.exe`) → tự dùng profile này khi trỏ vào app đó.
    pub apps: Vec<String>,
    pub actions: Vec<CustomAction>,
}

fn act(label: &str, slot: &str, kind: &str, value: &str) -> CustomAction {
    CustomAction {
        label: label.into(),
        slot: slot.into(),
        kind: kind.into(),
        value: value.into(),
        args: String::new(),
    }
}

fn apps(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

pub fn defaults() -> Vec<Profile> {
    vec![
        Profile {
            name: "Học tập".into(),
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
        "6h" | "6" => Some(Slot::Smart),
        "9h" | "9" => Some(Slot::SnapLeft),
        "10h" | "10" => Some(Slot::TextTools),
        _ => None,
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
            "alt" => Some(VK_MENU),
            "win" | "windows" => Some(VK_LWIN),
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
        "backspace" => VK_BACK,
        "`" | "~" => VK_OEM_3,
        _ => return None,
    };
    Some((mods, key))
}

/// Điền `{text}` / `{file}` vào tham số lệnh.
pub fn expand_args(args: &str, text: &str, file: &str) -> String {
    args.replace("{text}", text).replace("{file}", file)
}

pub fn export(path: &Path, profiles: &[Profile]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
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
        let d = defaults();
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
        assert_eq!(parse_keys("Win+Shift+S").unwrap().1, VIRTUAL_KEY(b'S' as u16));
        assert_eq!(parse_keys("F12").unwrap(), (vec![], VK_F12));
        assert!(parse_keys("Ctrl+").is_none());
        assert!(parse_keys("Hyper+K").is_none());
        assert!(parse_keys("F30").is_none());
    }

    #[test]
    fn args_expand() {
        assert_eq!(
            expand_args(r#"-c "{text}" "{file}""#, "abc", r"D:\a.py"),
            r#"-c "abc" "D:\a.py""#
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
