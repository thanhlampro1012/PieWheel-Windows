//! Xử lý chuỗi thuần (không Win32): bỏ dấu tiếng Việt, đổi HOA/thường, format JSON,
//! tạo tên file nộp bài từ mẫu.

/// Các chế độ của cánh 10h Text Tools (cuộn chuột trên cánh để đổi).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    PlainPaste,
    ToggleCase,
    RemoveAccents,
    FormatJson,
}

impl TextMode {
    pub const ALL: [TextMode; 4] = [
        TextMode::PlainPaste,
        TextMode::ToggleCase,
        TextMode::RemoveAccents,
        TextMode::FormatJson,
    ];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    pub fn label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (TextMode::PlainPaste, true) => "Dán thuần",
            (TextMode::PlainPaste, false) => "Plain paste",
            (TextMode::ToggleCase, true) => "HOA/thường",
            (TextMode::ToggleCase, false) => "UPPER/lower",
            (TextMode::RemoveAccents, true) => "Bỏ dấu",
            (TextMode::RemoveAccents, false) => "No accents",
            (TextMode::FormatJson, true) => "Format JSON",
            (TextMode::FormatJson, false) => "Format JSON",
        }
    }
}

const ACCENT_MAP: &[(&str, char)] = &[
    ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
    ("ÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴ", 'A'),
    ("èéẹẻẽêềếệểễ", 'e'),
    ("ÈÉẸẺẼÊỀẾỆỂỄ", 'E'),
    ("ìíịỉĩ", 'i'),
    ("ÌÍỊỈĨ", 'I'),
    ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
    ("ÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠ", 'O'),
    ("ùúụủũưừứựửữ", 'u'),
    ("ÙÚỤỦŨƯỪỨỰỬỮ", 'U'),
    ("ỳýỵỷỹ", 'y'),
    ("ỲÝỴỶỸ", 'Y'),
    ("đ", 'd'),
    ("Đ", 'D'),
];

/// Bỏ dấu tiếng Việt (cả dạng dựng sẵn lẫn dạng tổ hợp NFD).
pub fn remove_accents(s: &str) -> String {
    s.chars()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .map(|c| {
            ACCENT_MAP
                .iter()
                .find(|(set, _)| set.contains(c))
                .map(|(_, base)| *base)
                .unwrap_or(c)
        })
        .collect()
}

/// Còn chữ thường → đổi hết sang HOA; ngược lại → đổi sang thường.
pub fn toggle_case(s: &str) -> String {
    if s.chars().any(|c| c.is_lowercase()) {
        s.to_uppercase()
    } else {
        s.to_lowercase()
    }
}

/// Format JSON thụt lề 2 dấu cách, **giữ nguyên thứ tự key**. `None` nếu JSON không hợp lệ.
pub fn format_json(s: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(s).ok()?;
    let chars: Vec<char> = s.trim().chars().collect();
    let mut out = String::with_capacity(s.len() * 2);
    let mut depth = 0usize;
    let mut i = 0;
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                out.push(c);
                i += 1;
                while i < chars.len() {
                    out.push(chars[i]);
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        out.push(chars[i + 1]);
                        i += 2;
                        continue;
                    }
                    if chars[i] == '"' {
                        break;
                    }
                    i += 1;
                }
            }
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                out.push(c);
                if j < chars.len() && chars[j] == close {
                    out.push(close);
                    i = j;
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            _ => out.push(c),
        }
        i += 1;
    }
    Some(out)
}

/// "Nguyễn Văn A" → "NguyenVanA" (bỏ dấu, viết hoa chữ đầu mỗi từ, bỏ khoảng trắng).
pub fn name_token(full_name: &str) -> String {
    remove_accents(full_name)
        .split_whitespace()
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(f) => f.to_uppercase().chain(cs).collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

/// Bỏ ký tự Windows cấm trong tên file, cắt dấu chấm/cách ở cuối.
pub fn sanitize_filename(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .collect();
    cleaned.trim().trim_end_matches(['.', ' ']).to_string()
}

/// Điền mẫu tên: `{MSSV}`, `{HoTen}` (đã bỏ dấu, viết liền), `{HoTenCoDau}`.
pub fn render_template(template: &str, mssv: &str, ho_ten: &str) -> String {
    let out = template
        .replace("{MSSV}", mssv.trim())
        .replace("{HoTenCoDau}", ho_ten.trim())
        .replace("{HoTen}", &name_token(ho_ten));
    sanitize_filename(&out)
}

/// Chuỗi là 1 URL http(s) duy nhất (không khoảng trắng) → hiện nút "Mở link".
pub fn is_url(s: &str) -> bool {
    let t = s.trim();
    (t.starts_with("http://") || t.starts_with("https://"))
        && t.len() > 10
        && !t.chars().any(char::is_whitespace)
}

/// Percent-encode UTF-8 (giữ ký tự an toàn theo RFC 3986).
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Link Google Dịch (mở trên trình duyệt khi người dùng bấm "Dịch"). Cắt bớt cho URL không quá dài.
pub fn translate_url(text: &str, target: &str) -> String {
    let short: String = text.chars().take(1800).collect();
    format!(
        "https://translate.google.com/?sl=auto&tl={target}&op=translate&text={}",
        url_encode(&short)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_removed() {
        assert_eq!(remove_accents("Nguyễn Văn Ánh Đức"), "Nguyen Van Anh Duc");
        assert_eq!(remove_accents("Tiếng Việt có dấu"), "Tieng Viet co dau");
        // Dạng tổ hợp (NFD): 'a' + dấu sắc U+0301.
        assert_eq!(remove_accents("a\u{0301}"), "a");
        assert_eq!(remove_accents("ASCII only 123"), "ASCII only 123");
    }

    #[test]
    fn case_toggles() {
        assert_eq!(toggle_case("Xin chào"), "XIN CHÀO");
        assert_eq!(toggle_case("XIN CHÀO"), "xin chào");
        assert_eq!(toggle_case("123"), "123");
    }

    #[test]
    fn json_formats_and_keeps_order() {
        let out = format_json(r#"{"b":1,"a":[1,2,{}],"s":"x, {y}: \"z\""}"#).unwrap();
        let expected = "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"s\": \"x, {y}: \\\"z\\\"\"\n}";
        assert_eq!(out, expected);
        assert!(serde_json::from_str::<serde_json::Value>(&out).is_ok());
    }

    #[test]
    fn json_invalid_is_none() {
        assert!(format_json("{a:1}").is_none());
        assert!(format_json("hello").is_none());
    }

    #[test]
    fn json_empty_array() {
        assert_eq!(format_json("[ ]").unwrap(), "[]");
    }

    #[test]
    fn name_tokens() {
        assert_eq!(name_token("Nguyễn Văn A"), "NguyenVanA");
        assert_eq!(name_token("  trần   thị bích  "), "TranThiBich");
        assert_eq!(name_token("NguyenVanA"), "NguyenVanA");
    }

    #[test]
    fn templates() {
        assert_eq!(
            render_template("{MSSV}_{HoTen}", "2212345", "Nguyễn Văn A"),
            "2212345_NguyenVanA"
        );
        assert_eq!(render_template("{HoTen}_{MSSV}", " 22 ", "Lê B"), "LeB_22");
        assert_eq!(render_template("{MSSV}: bài/1?", "22", ""), "22 bài1");
    }

    #[test]
    fn urls() {
        assert!(is_url(" https://example.com/a?b=1 "));
        assert!(!is_url("https://example.com/a b"));
        assert!(!is_url("example.com"));
        assert_eq!(
            url_encode("Xin chào & 1/2"),
            "Xin%20ch%C3%A0o%20%26%201%2F2"
        );
        assert!(translate_url("hi", "vi").ends_with("tl=vi&op=translate&text=hi"));
    }

    #[test]
    fn text_mode_cycle() {
        assert_eq!(TextMode::from_index(5), TextMode::ToggleCase);
        assert_eq!(TextMode::FormatJson.index(), 3);
    }
}
