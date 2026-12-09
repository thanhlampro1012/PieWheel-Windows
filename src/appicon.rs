//! Icon PieWheel vẽ bằng code (không cần file `.ico`): đĩa tối + 6 cánh, cánh 12h màu accent.
//! Dùng cho khay hệ thống và cửa sổ Studio.

use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

const DISC: u32 = 0x22272e;
const PETAL: u32 = 0xcdd9e5;

/// Ảnh `size`×`size`, mỗi pixel `0xAARRGGBB` (alpha thẳng, không premultiply), hàng trên trước.
pub fn pixels(size: u32, accent: u32) -> Vec<u32> {
    const SS: u32 = 4; // khử răng cưa 4×4 mẫu / pixel
    let s = size as f32;
    let c = s / 2.0;
    let (r_disc, r_out, r_in) = (s * 0.49, s * 0.43, s * 0.17);
    let gap = 0.16f32; // khe giữa các cánh (radian, mỗi bên)
    let mut out = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut a, mut r, mut g, mut b) = (0f32, 0f32, 0f32, 0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32 - c;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32 - c;
                    let d = (px * px + py * py).sqrt();
                    if d > r_disc {
                        continue;
                    }
                    let mut col = DISC;
                    if d >= r_in && d <= r_out {
                        // Góc tính từ 12h theo chiều kim đồng hồ, cánh i phủ [i*60°-30°, i*60°+30°].
                        let ang = px.atan2(-py).rem_euclid(std::f32::consts::TAU);
                        let seg = std::f32::consts::TAU / 6.0;
                        let k = ((ang + seg / 2.0) / seg).floor() as u32 % 6;
                        let off = (ang - k as f32 * seg).abs();
                        let off = off.min(std::f32::consts::TAU - off);
                        if off <= seg / 2.0 - gap {
                            col = if k == 0 { accent } else { PETAL };
                        }
                    }
                    a += 1.0;
                    r += ((col >> 16) & 0xff) as f32;
                    g += ((col >> 8) & 0xff) as f32;
                    b += (col & 0xff) as f32;
                }
            }
            if a == 0.0 {
                out.push(0);
                continue;
            }
            let n = (SS * SS) as f32;
            let alpha = (a / n * 255.0).round() as u32;
            let (r, g, b) = ((r / a) as u32, (g / a) as u32, (b / a) as u32);
            out.push(alpha << 24 | r << 16 | g << 8 | b);
        }
    }
    out
}

/// Tạo `HICON` 32-bit có alpha. Trả `None` nếu GDI lỗi.
pub fn create(size: u32, accent: u32) -> Option<HICON> {
    let px = pixels(size, accent);
    unsafe {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        ReleaseDC(None, dc);
        let color = color.ok()?;
        if bits.is_null() {
            let _ = DeleteObject(color);
            return None;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
        // Mask toàn 0 → Windows dùng kênh alpha của ảnh màu.
        let mask_bytes = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
        let mask = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bytes.as_ptr() as _),
        );
        let info = ICONINFO {
            fIcon: BOOL(1),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(color);
        let _ = DeleteObject(mask);
        icon.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &[u32], size: u32, x: u32, y: u32) -> u32 {
        p[(y * size + x) as usize]
    }

    #[test]
    fn shape_is_right() {
        let s = 32;
        let p = pixels(s, 0x539bf5);
        assert_eq!(p.len(), 1024);
        // Góc ngoài trong suốt.
        assert_eq!(at(&p, s, 0, 0) >> 24, 0);
        // Tâm là đĩa tối, đặc.
        assert_eq!(at(&p, s, 16, 16), 0xff22272e);
        // Cánh 12h (phía trên tâm) màu accent, cánh 6h màu sáng.
        assert_eq!(at(&p, s, 16, 6) & 0xffffff, 0x539bf5);
        assert_eq!(at(&p, s, 16, 25) & 0xffffff, PETAL);
        // Khe giữa cánh 12h và 2h (góc 30°) vẫn là đĩa tối.
        let (x, y) = (16.0 + 9.0 * 0.5f32, 16.0 - 9.0 * 0.866f32);
        assert_eq!(at(&p, s, x as u32, y as u32) & 0xffffff, DISC);
    }

    #[test]
    fn creates_hicon() {
        for size in [16, 20, 24, 32] {
            let icon = create(size, 0xff7b72).expect("icon");
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(icon);
            }
        }
    }
}
