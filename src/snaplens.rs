//! SnapLens Code & Formula Mode: tự nhận diện đoạn mã nguồn hoặc công thức toán học
//! từ văn bản OCR và định dạng gọn thành Markdown code block (` ```lang `) hoặc LaTeX (`$…$` / `$$…$$`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatKind {
    /// Mã nguồn với tên ngôn ngữ gợi ý (có thể rỗng cho khối code chung).
    Code(&'static str),
    /// Công thức toán / lý / hoá dạng LaTeX.
    Formula,
}

impl FormatKind {
    pub fn button_label(self, vi: bool) -> &'static str {
        match (self, vi) {
            (FormatKind::Code(_), _) => "Code MD",
            (FormatKind::Formula, _) => "LaTeX",
        }
    }

    pub fn title(self, vi: bool) -> String {
        let copied = if vi { "đã copy" } else { "copied" };
        match self {
            FormatKind::Code("") => format!("Code MD · {copied}"),
            FormatKind::Code(lang) => format!("Code ({lang}) · {copied}"),
            FormatKind::Formula => format!("LaTeX · {copied}"),
        }
    }
}

/// Chuẩn hoá ký tự OCR hay nhầm trong mã nguồn (nháy cong, dấu cách không ngắt dòng).
fn normalize_code_chars(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace(['\u{00A0}', '\u{2007}', '\u{202F}'], " ")
        .replace(['\u{201C}', '\u{201D}'], "\"")
        .replace(['\u{2018}', '\u{2019}'], "'")
}

/// Nhận diện ngôn ngữ lập trình từ kết quả OCR (trả `None` nếu là văn bản thường).
pub fn detect_code_lang(text: &str) -> Option<&'static str> {
    let clean = normalize_code_chars(text);
    let trimmed = clean.trim();
    if trimmed.is_empty() || trimmed.len() > 16_000 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    let count_hits = |needles: &[&str]| -> usize {
        needles.iter().filter(|n| trimmed.contains(**n)).count()
    };
    let count_ci = |needles: &[&str]| -> usize {
        needles.iter().filter(|n| lower.contains(**n)).count()
    };

    let candidates: [(&'static str, usize); 8] = [
        (
            "rust",
            count_hits(&[
                "fn ", "let mut ", "pub fn ", "pub struct ", "impl ", "println!(", "Option<",
                "Result<", "match ", "::", "->",
            ]) + usize::from(trimmed.contains("fn ") && trimmed.contains('{')),
        ),
        (
            "python",
            count_hits(&[
                "def ", "elif ", "import ", "from ", "print(", "self.", "None", "True", "False",
                "__init__",
            ]) + usize::from(trimmed.contains("def ") && trimmed.contains(':')),
        ),
        (
            "ts",
            count_hits(&[
                "interface ", ": string", ": number", ": boolean", "export type ", "export interface ",
                "const ", "=>",
            ]),
        ),
        (
            "js",
            count_hits(&[
                "const ", "function ", "console.log(", "=>", "export default", "async ", "await ",
                "document.",
            ]),
        ),
        (
            "cpp",
            count_hits(&[
                "#include", "std::", "int main(", "cout <<", "printf(", "nullptr", "sizeof(",
            ]) + usize::from(trimmed.contains("#include")),
        ),
        (
            "java",
            count_hits(&[
                "public class ", "public static void", "System.out.", "private final ",
                "implements ", "@Override",
            ]) + usize::from(trimmed.contains("public static void")),
        ),
        (
            "sql",
            count_ci(&[
                "select ", " from ", " where ", " join ", " group by ", " order by ",
                "insert into ", "create table ",
            ]),
        ),
        (
            "html",
            count_ci(&["<div", "</div>", "<html", "<span", "<script", "class=\"", "</p>"]),
        ),
    ];

    if let Some((lang, _score)) = candidates
        .into_iter()
        .max_by_key(|(_, score)| *score)
        .filter(|(_, score)| *score >= 2)
    {
        return Some(lang);
    }

    // Mã nguồn chung: có ít nhất 2 dòng chứa dấu cú pháp lập trình rõ rệt.
    let syntax_lines = trimmed
        .lines()
        .filter(|l| {
            let l = l.trim();
            l.ends_with(';')
                || l.ends_with('{')
                || l == "}"
                || l.contains("==")
                || l.contains("!=")
                || l.contains(":=")
                || l.contains("=>")
                || l.contains("->")
                || (l.contains('(') && l.contains(')') && (l.contains('.') || l.contains('=')))
        })
        .count();
    if syntax_lines >= 2 {
        return Some("");
    }
    None
}

/// Kiểm tra văn bản OCR có giống công thức toán / lý / hoá không.
pub fn looks_like_formula(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 400 || trimmed.lines().count() > 8 {
        return false;
    }
    if crate::textops::is_url(trimmed) || detect_code_lang(trimmed).is_some() {
        return false;
    }
    // Không phải văn bản xuôi dài nhiều câu tiếng Việt/Anh.
    let alpha_words = trimmed
        .split_whitespace()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .count();
    let total_words = trimmed.split_whitespace().count().max(1);
    if alpha_words >= 5 && alpha_words * 2 > total_words {
        return false;
    }

    const MATH_SYMS: &[char] = &[
        '∑', '∫', '√', '±', '≤', '≥', '≠', '≈', '∞', '÷', '×', '∂', '∇', '∈', '∀', '∃', '²', '³',
        'ⁿ', 'π', 'θ', 'λ', 'Δ', 'Σ', 'Ω', 'α', 'β', 'γ', 'δ', 'σ', 'φ', 'ω', '→',
    ];
    let sym_count = trimmed.chars().filter(|c| MATH_SYMS.contains(c)).count();
    let has_eq_or_op = trimmed.contains('=')
        || trimmed.contains('^')
        || trimmed.contains('+')
        || trimmed.contains('/')
        || trimmed.contains('→');
    if sym_count >= 1 && (has_eq_or_op || sym_count >= 2 || trimmed.chars().any(|c| c.is_ascii_digit()))
    {
        return true;
    }

    // Công thức ASCII thuần (vd: `ax^2 + bx + c = 0`, `f(x) = sin(x) + 1/2`, `E = mc^2`).
    let has_math_fn = ["sin(", "cos(", "tan(", "log(", "ln(", "lim", "sqrt("]
        .iter()
        .any(|f| trimmed.contains(f));
    let has_eq = trimmed.contains('=');
    let has_pow = trimmed.contains('^');
    let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
    let has_op = trimmed.contains('+') || trimmed.contains('-') || trimmed.contains('*') || trimmed.contains('/');
    (has_eq && (has_pow || has_math_fn || (has_op && has_digit))) || (has_math_fn && has_op)
}

/// Bọc mã nguồn thành Markdown fenced code block (dùng 4 dấu `` ` `` nếu code chứa `` ``` ``).
pub fn format_code_block(text: &str, lang: &str) -> String {
    let clean = normalize_code_chars(text);
    let body = clean.trim_matches('\n');
    let fence = if body.contains("```") { "````" } else { "```" };
    format!("{fence}{lang}\n{body}\n{fence}")
}

/// Chuyển đệ quy các ký hiệu toán OCR phổ biến sang lệnh LaTeX (kể cả lồng trong `√(...)`).
fn convert_latex_symbols(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 32);
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '√' {
            if i + 1 < chars.len() && chars[i + 1] == '(' {
                // `√(b² - 4ac)` → `\sqrt{b^2 - 4ac}`
                let mut depth = 0usize;
                let mut j = i + 1;
                while j < chars.len() {
                    if chars[j] == '(' {
                        depth += 1;
                    } else if chars[j] == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    j += 1;
                }
                if j < chars.len() && chars[j] == ')' {
                    let inner: String = chars[i + 2..j].iter().collect();
                    let converted = convert_latex_symbols(&inner);
                    out.push_str(&format!("\\sqrt{{{converted}}}"));
                    i = j + 1;
                    continue;
                }
            } else if i + 1 < chars.len() && chars[i + 1].is_alphanumeric() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_alphanumeric() {
                    j += 1;
                }
                let inner: String = chars[i + 1..j].iter().collect();
                let converted = convert_latex_symbols(&inner);
                out.push_str(&format!("\\sqrt{{{converted}}}"));
                i = j;
                continue;
            }
            out.push_str("\\sqrt{}");
            i += 1;
            continue;
        }
        let next_is_alpha = chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic());
        let mapped = match c {
            '±' => Some("\\pm"),
            '≤' => Some("\\le"),
            '≥' => Some("\\ge"),
            '≠' => Some("\\ne"),
            '≈' => Some("\\approx"),
            '∞' => Some("\\infty"),
            '×' => Some("\\times"),
            '÷' => Some("\\div"),
            '·' => Some("\\cdot"),
            '∑' => Some("\\sum"),
            '∫' => Some("\\int"),
            '∂' => Some("\\partial"),
            '∇' => Some("\\nabla"),
            '→' => Some("\\to"),
            '∈' => Some("\\in"),
            '∀' => Some("\\forall"),
            '∃' => Some("\\exists"),
            'α' => Some("\\alpha"),
            'β' => Some("\\beta"),
            'γ' => Some("\\gamma"),
            'δ' => Some("\\delta"),
            'Δ' => Some("\\Delta"),
            'θ' => Some("\\theta"),
            'λ' => Some("\\lambda"),
            'π' => Some("\\pi"),
            'σ' => Some("\\sigma"),
            'Σ' => Some("\\Sigma"),
            'φ' => Some("\\phi"),
            'ω' => Some("\\omega"),
            'Ω' => Some("\\Omega"),
            '²' => Some("^2"),
            '³' => Some("^3"),
            'ⁿ' => Some("^n"),
            _ => None,
        };
        match mapped {
            Some(rep) => {
                out.push_str(rep);
                if rep.starts_with('\\') && next_is_alpha {
                    out.push(' ');
                }
            }
            None => out.push(c),
        }
        i += 1;
    }
    out
}

/// Chuyển các ký hiệu toán OCR phổ biến sang LaTeX gọn gàng và bọc `$…$` hoặc `$$…$$`.
pub fn format_latex(text: &str) -> String {
    let normalized = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace(['\u{00A0}', '\u{2007}', '\u{202F}'], " ");
    let out = convert_latex_symbols(normalized.trim());
    let body = out.trim();
    if body.contains('\n') {
        let joined = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" \\\\\n");
        format!("$$\n{joined}\n$$")
    } else {
        format!("${body}$")
    }
}

/// Gợi ý định dạng nâng cao (LaTeX hoặc Markdown code block) cho kết quả SnapLens OCR.
pub fn suggest_format(text: &str) -> Option<(FormatKind, String)> {
    if looks_like_formula(text) {
        return Some((FormatKind::Formula, format_latex(text)));
    }
    if let Some(lang) = detect_code_lang(text) {
        return Some((FormatKind::Code(lang), format_code_block(text, lang)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_formats_code_blocks() {
        let rust = "pub fn add(a: i32, b: i32) -> i32 {\r\n    let mut s = a + b;\r\n    println!(\"{s}\");\r\n    s\r\n}";
        let (kind, md) = suggest_format(rust).unwrap();
        assert_eq!(kind, FormatKind::Code("rust"));
        assert!(md.starts_with("```rust\n"));
        assert!(md.ends_with("\n```"));

        let py = "def fib(n):\n    if n <= 1:\n        return n\n    print(n)";
        assert_eq!(detect_code_lang(py), Some("python"));

        let sql = "SELECT id, name FROM users WHERE active = 1";
        assert_eq!(detect_code_lang(sql), Some("sql"));

        // Khối code có dấu ``` bên trong → tự nâng lên 4 dấu backtick.
        let nested = "let s = \"```\";\nprintln!(\"{s}\");";
        assert!(format_code_block(nested, "rust").starts_with("````rust\n"));

        // Văn bản tiếng Việt/Anh bình thường không bị nhận nhầm thành code.
        assert_eq!(
            suggest_format("Hôm nay trời đẹp, nhớ nộp bài tập lớn trước 23h."),
            None
        );
    }

    #[test]
    fn detects_and_formats_latex_formulas() {
        let quad = "x = (-b ± √(b² - 4ac)) / 2a";
        let (kind, tex) = suggest_format(quad).unwrap();
        assert_eq!(kind, FormatKind::Formula);
        assert!(tex.starts_with('$') && tex.ends_with('$'));
        assert!(tex.contains("\\pm "), "{tex}");
        assert!(tex.contains("\\sqrt{b^2 - 4ac}"), "{tex}");

        let integral = "∫ f(x) dx = πr²\nα + β ≥ 0";
        let (kind, tex) = suggest_format(integral).unwrap();
        assert_eq!(kind, FormatKind::Formula);
        assert!(tex.starts_with("$$\n") && tex.ends_with("\n$$"));
        assert!(tex.contains("\\int "));
        assert!(tex.contains("\\pi"));
        assert!(tex.contains("\\ge "));
        assert!(tex.contains("\\\\\n"));

        // Công thức ASCII thuần.
        assert!(looks_like_formula("ax^2 + bx + c = 0"));
        assert!(looks_like_formula("f(x) = sin(x) + 1/2"));
        assert!(!looks_like_formula("https://example.com/a=1&b=2"));
    }
}
