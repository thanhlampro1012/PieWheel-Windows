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

/// Font chữ thường của PieWheel cao `px` pixel. Nhớ `DeleteObject` khi xong.
pub fn font(px: i32, bold: bool) -> HFONT {
    crate::pie::register_gdi_fonts();
    make_font(px, bold, w!("Signika"))
}

/// Font tiêu đề và con số lớn.
pub fn display_font(px: i32) -> HFONT {
    crate::pie::register_gdi_fonts();
    make_font(px, false, w!("Banh Display"))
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
            if bold { 700 } else { 400 },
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
/// `radius` là đường kính góc bo, giống `RoundRect` của GDI.
///
/// Vẽ thẳng vào điểm ảnh khi `dc` đang giữ một DIB 32-bit để mép cong được mịn; các DC khác
/// dùng `RoundRect`.
pub fn round_rect(dc: HDC, r: RECT, radius: i32, fill: Option<Rgba>, border: Rgba, width: i32) {
    if radius > 0 && smooth_rect(dc, r, radius as f32 / 2.0, fill, border, width as f32) {
        return;
    }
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

/// Gọi `f(x, y, [b, g, r])` cho từng điểm ảnh trong `r` (toạ độ của `dc`).
/// Trả `false` nếu `dc` không giữ một DIB 32-bit. Mọi DIB của PieWheel (`capture::Dib`) xếp
/// hàng trên trước; `GetObject` không báo chiều này nên không kiểm được ở đây.
fn with_pixels(dc: HDC, r: RECT, mut f: impl FnMut(i32, i32, &mut [u8])) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GdiFlush, GetCurrentObject, GetObjectW, LPtoDP, DIBSECTION, OBJ_BITMAP,
    };
    let mut d = DIBSECTION::default();
    let size = std::mem::size_of::<DIBSECTION>() as i32;
    let mut at = [POINT { x: 0, y: 0 }];
    let got = unsafe {
        let _ = LPtoDP(dc, &mut at);
        GetObjectW(
            GetCurrentObject(dc, OBJ_BITMAP),
            size,
            Some((&mut d as *mut DIBSECTION).cast()),
        )
    };
    let (w, h, stride) = (d.dsBm.bmWidth, d.dsBm.bmHeight, d.dsBm.bmWidthBytes);
    if got != size || d.dsBm.bmBitsPixel != 32 || d.dsBm.bmBits.is_null() {
        return false;
    }
    unsafe {
        let _ = GdiFlush();
    }
    let bits =
        unsafe { std::slice::from_raw_parts_mut(d.dsBm.bmBits as *mut u8, (stride * h) as usize) };
    let (ox, oy) = (at[0].x, at[0].y);
    for y in r.top.max(-oy)..r.bottom.min(h - oy) {
        for x in r.left.max(-ox)..r.right.min(w - ox) {
            let i = ((y + oy) * stride + (x + ox) * 4) as usize;
            f(x, y, &mut bits[i..i + 3]);
        }
    }
    true
}

/// Bản khử răng cưa của [`round_rect`]. Trả `false` nếu `dc` không vẽ kiểu này được.
fn smooth_rect(
    dc: HDC,
    r: RECT,
    radius: f32,
    fill: Option<Rgba>,
    border: Rgba,
    width: f32,
) -> bool {
    let (cx, cy) = (
        (r.left + r.right) as f32 / 2.0,
        (r.top + r.bottom) as f32 / 2.0,
    );
    let (hw, hh) = (
        (r.right - r.left) as f32 / 2.0,
        (r.bottom - r.top) as f32 / 2.0,
    );
    let rad = radius.min(hw).min(hh);
    let bytes = |c: Rgba| [c.b, c.g, c.r].map(|v| v * 255.0);
    let (edge, inner) = (bytes(border), fill.map(bytes));
    with_pixels(dc, r, |x, y, out| {
        let qx = (x as f32 + 0.5 - cx).abs() - (hw - rad);
        let qy = (y as f32 + 0.5 - cy).abs() - (hh - rad);
        // Khoảng cách tới mép hình (âm = bên trong).
        let far = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
        let body = (0.5 - far).clamp(0.0, 1.0) * border.a;
        if body <= 0.0 {
            return;
        }
        let core = (0.5 - far - width).clamp(0.0, 1.0);
        for c in 0..3 {
            let under = out[c] as f32;
            let mid = inner.map_or(under, |f| f[c]);
            let want = edge[c] + (mid - edge[c]) * core;
            out[c] = (under + (want - under) * body).round() as u8;
        }
    })
}

/// Người dùng có bật hiệu ứng chuyển động của Windows không.
pub fn animations_on() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut on = windows::Win32::Foundation::BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut windows::Win32::Foundation::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

/// Dán ảnh vuông `(cạnh, điểm ảnh 0xAARRGGBB)` lên một DC đang giữ DIB 32-bit.
pub fn image(dc: HDC, x: i32, y: i32, img: &(u32, Vec<u32>)) {
    let size = img.0 as i32;
    with_pixels(dc, rect(x, y, x + size, y + size), |px, py, out| {
        let c = img.1[((py - y) * size + px - x) as usize];
        let a = (c >> 24) as f32 / 255.0;
        for (i, o) in out.iter_mut().enumerate() {
            let want = ((c >> (8 * i)) & 0xff) as f32;
            *o = (*o as f32 + (want - *o as f32) * a).round() as u8;
        }
    });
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

    /// Góc bo phải có điểm ảnh pha màu (mịn), giữa hình là màu nền, ngoài hình còn nguyên.
    #[test]
    fn round_corners_are_smooth() {
        let d = crate::capture::Dib::new(40, 40).unwrap();
        fill(d.dc(), rect(0, 0, 40, 40), Rgba::hex(0xffffff, 1.0));
        let (blue, red) = (Rgba::hex(0x0000ff, 1.0), Rgba::hex(0xff0000, 1.0));
        round_rect(d.dc(), rect(4, 4, 36, 36), 20, Some(blue), red, 2);
        assert_eq!(d.pixel(20, 20), Some((0, 0, 255)));
        assert_eq!(d.pixel(20, 4), Some((255, 0, 0)));
        assert_eq!(d.pixel(4, 4), Some((255, 255, 255)));
        let soft = (4..14)
            .filter_map(|x| d.pixel(x, 6))
            .any(|p| p != (255, 255, 255) && p != (255, 0, 0) && p != (0, 0, 255));
        assert!(soft);
        // Không có nền: giữa hình giữ màu cũ.
        round_rect(d.dc(), rect(12, 12, 28, 28), 8, None, red, 1);
        assert_eq!(d.pixel(20, 20), Some((0, 0, 255)));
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
            text(b.dc(), s, rect(0, 0, 64, 32), f, crate::theme::ink(), flags);
            let _ = measure(b.dc(), s, rect(0, 0, 64, 32), f, flags);
        }
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(f);
        }
    }
}
