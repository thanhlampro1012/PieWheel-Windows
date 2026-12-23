//! Helper GDI nhỏ cho các cửa sổ phụ (overlay khoanh vùng, kính lúp, thẻ kết quả).
//! Các cửa sổ này chỉ hiện khi người dùng gọi nên GDI là đủ nhẹ, không cần GPU.

use crate::theme::Rgba;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetStockObject,
    RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_CALCRECT, FF_DONTCARE, HDC, HFONT, NULL_BRUSH,
    OUT_DEFAULT_PRECIS, PS_SOLID, TRANSPARENT,
};

pub fn colorref(c: Rgba) -> COLORREF {
    let r = (c.r * 255.0).round() as u32;
    let g = (c.g * 255.0).round() as u32;
    let b = (c.b * 255.0).round() as u32;
    COLORREF(r | (g << 8) | (b << 16))
}

/// Font Segoe UI cao `px` pixel (âm = chiều cao ký tự). Nhớ `DeleteObject` khi xong.
pub fn font(px: i32, bold: bool) -> HFONT {
    make_font(px, bold, w!("Segoe UI"))
}

pub fn icon_font(px: i32) -> HFONT {
    make_font(px, false, w!("Segoe MDL2 Assets"))
}

fn make_font(px: i32, bold: bool, family: windows::core::PCWSTR) -> HFONT {
    unsafe {
        CreateFontW(
            -px.max(6),
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            FF_DONTCARE.0 as u32,
            family,
        )
    }
}

pub fn fill(dc: HDC, r: RECT, c: Rgba) {
    unsafe {
        let br = CreateSolidBrush(colorref(c));
        FillRect(dc, &r, br);
        let _ = DeleteObject(br);
    }
}

/// Hình chữ nhật bo góc: nền `fill` (None = trong suốt), viền `border` dày `width`.
pub fn round_rect(dc: HDC, r: RECT, radius: i32, fill: Option<Rgba>, border: Rgba, width: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width.max(1), colorref(border));
        let brush = fill.map(|c| CreateSolidBrush(colorref(c)));
        let old_pen = SelectObject(dc, pen);
        let old_brush = match brush {
            Some(b) => SelectObject(dc, b),
            None => SelectObject(dc, GetStockObject(NULL_BRUSH)),
        };
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        let _ = DeleteObject(pen);
        if let Some(b) = brush {
            let _ = DeleteObject(b);
        }
    }
}

/// UTF-16 kèm `0` cuối. Truyền `&buf[..len-1]` cho `DrawTextW`: chuỗi rỗng vẫn có con trỏ
/// hợp lệ (Vec rỗng có con trỏ "treo" 0x2 → USER32 đọc vào là access violation).
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Vẽ chữ trong `r` với font và màu cho trước.
pub fn text(dc: HDC, s: &str, mut r: RECT, f: HFONT, c: Rgba, flags: DRAW_TEXT_FORMAT) {
    unsafe {
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, colorref(c));
        let mut buf = wide(s);
        let n = buf.len() - 1;
        DrawTextW(dc, &mut buf[..n], &mut r, flags);
        SelectObject(dc, old);
    }
}

/// Đo khung chữ (giữ `left/top/right` của `r`, trả về `bottom`/`right` thật).
pub fn measure(dc: HDC, s: &str, mut r: RECT, f: HFONT, flags: DRAW_TEXT_FORMAT) -> RECT {
    unsafe {
        let old = SelectObject(dc, f);
        let mut buf = wide(s);
        let n = buf.len() - 1;
        DrawTextW(dc, &mut buf[..n], &mut r, flags | DT_CALCRECT);
        SelectObject(dc, old);
    }
    r
}

pub fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

pub fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub fn union(a: RECT, b: RECT) -> RECT {
    rect(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

pub fn inflate(r: RECT, d: i32) -> RECT {
    rect(r.left - d, r.top - d, r.right + d, r.bottom + d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_is_bgr() {
        assert_eq!(
            colorref(crate::theme::ACCENT).0,
            crate::theme::ACCENT_COLORREF
        );
    }

    #[test]
    fn rect_helpers() {
        let a = rect(0, 0, 10, 10);
        assert!(contains(&a, 0, 9) && !contains(&a, 10, 0));
        assert_eq!(union(a, rect(5, -2, 12, 3)), rect(0, -2, 12, 10));
        assert_eq!(inflate(a, 2), rect(-2, -2, 12, 12));
    }

    /// Chuỗi rỗng không được làm sập `DrawTextW` (Vec rỗng có con trỏ "treo").
    #[test]
    fn empty_text_is_safe() {
        let b = crate::capture::Dib::new(64, 32).expect("dib");
        let f = font(14, false);
        use windows::Win32::Graphics::Gdi::{
            DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        };
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        for s in ["", "ok"] {
            text(b.dc(), s, rect(0, 0, 64, 32), f, crate::theme::FG, flags);
            let _ = measure(b.dc(), s, rect(0, 0, 64, 32), f, flags);
        }
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(f);
        }
    }
}
