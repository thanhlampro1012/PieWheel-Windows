//! Bóc bảng từ kết quả OCR: gom chữ theo hàng (toạ độ y) và cột (khoảng trống theo x)
//! dựa trên bounding box từng từ của `Windows.Media.Ocr` → Markdown / CSV.

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// Ô của bảng (hàng × cột). `None` nếu không giống bảng (ít hơn 2 hàng hoặc 2 cột).
pub fn build(words: &[Word]) -> Option<Vec<Vec<String>>> {
    let words: Vec<&Word> = words.iter().filter(|w| !w.text.trim().is_empty()).collect();
    if words.len() < 4 {
        return None;
    }
    let h = median(words.iter().map(|w| w.h).collect()).max(1.0);

    // 1) Hàng: từ có tâm y gần nhau (< 0.6 chiều cao chữ) thuộc cùng hàng.
    let mut sorted = words.clone();
    sorted.sort_by(|a, b| (a.y + a.h / 2.0).total_cmp(&(b.y + b.h / 2.0)));
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    let mut row_cy = f32::MIN;
    for w in sorted {
        let cy = w.y + w.h / 2.0;
        match rows.last_mut() {
            Some(r) if (cy - row_cy).abs() < h * 0.6 => {
                r.push(w);
                row_cy = r.iter().map(|w| w.y + w.h / 2.0).sum::<f32>() / r.len() as f32;
            }
            _ => {
                rows.push(vec![w]);
                row_cy = cy;
            }
        }
    }
    if rows.len() < 2 {
        return None;
    }

    // 2) Ô trong hàng: tách khi khoảng trống giữa 2 từ > 1.2 chiều cao chữ.
    let gap = h * 1.2;
    let mut cells: Vec<Vec<(f32, f32, String)>> = Vec::new(); // (left, right, text)
    for r in &mut rows {
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut out: Vec<(f32, f32, String)> = Vec::new();
        for w in r.iter() {
            match out.last_mut() {
                Some(c) if w.x - c.1 <= gap => {
                    c.1 = c.1.max(w.x + w.w);
                    c.2.push(' ');
                    c.2.push_str(w.text.trim());
                }
                _ => out.push((w.x, w.x + w.w, w.text.trim().to_string())),
            }
        }
        cells.push(out);
    }

    // 3) Cột: gom các khoảng [left, right] chồng lên nhau của mọi ô.
    let mut spans: Vec<(f32, f32)> = cells.iter().flatten().map(|c| (c.0, c.1)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cols: Vec<(f32, f32)> = Vec::new();
    for (l, r) in spans {
        match cols.last_mut() {
            Some(c) if l <= c.1 + h * 0.3 => c.1 = c.1.max(r),
            _ => cols.push((l, r)),
        }
    }
    if cols.len() < 2 {
        return None;
    }

    let table: Vec<Vec<String>> = cells
        .into_iter()
        .map(|row| {
            let mut out = vec![String::new(); cols.len()];
            for (l, r, text) in row {
                let mid = (l + r) / 2.0;
                let i = cols
                    .iter()
                    .position(|c| mid >= c.0 && mid <= c.1)
                    .unwrap_or(0);
                if !out[i].is_empty() {
                    out[i].push(' ');
                }
                out[i].push_str(&text);
            }
            out
        })
        .collect();
    // Cần ít nhất 2 hàng có từ 2 ô trở lên mới coi là bảng.
    let real_rows = table
        .iter()
        .filter(|r| r.iter().filter(|c| !c.is_empty()).count() >= 2)
        .count();
    (real_rows >= 2).then_some(table)
}

pub fn to_markdown(t: &[Vec<String>]) -> String {
    let esc = |s: &str| s.replace('|', "\\|");
    let line = |r: &Vec<String>| {
        format!(
            "| {} |",
            r.iter().map(|c| esc(c)).collect::<Vec<_>>().join(" | ")
        )
    };
    let mut out = Vec::with_capacity(t.len() + 1);
    if let Some(head) = t.first() {
        out.push(line(head));
        out.push(format!(
            "|{}|",
            head.iter().map(|_| " --- ").collect::<Vec<_>>().join("|")
        ));
    }
    out.extend(t.iter().skip(1).map(line));
    out.join("\r\n")
}

pub fn to_csv(t: &[Vec<String>]) -> String {
    let field = |s: &String| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.clone()
        }
    };
    t.iter()
        .map(|r| r.iter().map(field).collect::<Vec<_>>().join(","))
        .collect::<Vec<_>>()
        .join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(x: f32, y: f32, text: &str) -> Word {
        Word {
            x,
            y,
            w: text.len() as f32 * 8.0,
            h: 14.0,
            text: text.into(),
        }
    }

    /// Bảng 3 cột: "Họ tên" có 2 từ cùng ô, cột điểm thẳng hàng.
    fn sample() -> Vec<Word> {
        vec![
            w(10.0, 10.0, "STT"),
            w(80.0, 11.0, "Ho"),
            w(104.0, 10.0, "ten"),
            w(240.0, 9.0, "Diem"),
            w(10.0, 40.0, "1"),
            w(80.0, 41.0, "Nguyen"),
            w(136.0, 40.0, "An"),
            w(240.0, 40.0, "8.5"),
            w(10.0, 70.0, "2"),
            w(80.0, 69.0, "Tran"),
            w(120.0, 70.0, "Binh"),
            w(240.0, 71.0, "9,0"),
        ]
    }

    #[test]
    fn builds_rows_and_columns() {
        let t = build(&sample()).unwrap();
        assert_eq!(
            t,
            vec![
                vec!["STT", "Ho ten", "Diem"],
                vec!["1", "Nguyen An", "8.5"],
                vec!["2", "Tran Binh", "9,0"],
            ]
        );
    }

    #[test]
    fn missing_cell_stays_empty() {
        let mut words = sample();
        words.retain(|w| w.text != "8.5");
        let t = build(&words).unwrap();
        assert_eq!(t[1], vec!["1", "Nguyen An", ""]);
    }

    #[test]
    fn plain_paragraph_is_not_a_table() {
        let words = vec![
            w(10.0, 10.0, "Mot"),
            w(44.0, 10.0, "dong"),
            w(86.0, 10.0, "chu"),
            w(10.0, 30.0, "dong"),
            w(52.0, 30.0, "thu"),
            w(86.0, 30.0, "hai"),
        ];
        assert_eq!(build(&words), None);
        assert_eq!(build(&[]), None);
    }

    #[test]
    fn markdown_and_csv() {
        let t = build(&sample()).unwrap();
        let md = to_markdown(&t);
        assert!(md.starts_with("| STT | Ho ten | Diem |\r\n| --- | --- | --- |"));
        let csv = to_csv(&t);
        assert!(csv.ends_with("2,Tran Binh,\"9,0\""));
        assert_eq!(to_markdown(&[vec!["a|b".into()]]), "| a\\|b |\r\n| --- |");
    }
}
