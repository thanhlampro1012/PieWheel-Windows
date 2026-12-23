//! Icon PieWheel vẽ bằng code (không cần file `.ico`): cái bánh trong đĩa men, thiếu một miếng.
//! Dùng cho khay hệ thống và cửa sổ Studio.

use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

include!("icon_art.rs");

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
        // Miệng đĩa mang màu men suy ra từ màu nhấn.
        assert_eq!(at(&p, s, 16, 1), 0xff000000 | enamel_rgb(0x539bf5));
        // Miếng đã lấy đi (khoảng 1h) lộ đáy đĩa trắng.
        let (x, y) = (16.0 + 9.0 * 0.47f32, 16.0 - 9.0 * 0.88f32);
        assert_eq!(at(&p, s, x as u32, y as u32) & 0xffffff, DISH);
        // Phần còn lại: nhân đỏ bên trong, vỏ vàng bên ngoài.
        let ring = |r: f32| {
            (0..360)
                .map(|d| (d as f32).to_radians())
                .map(|a| {
                    at(
                        &p,
                        s,
                        (16.0 + r * a.sin()) as u32,
                        (16.0 - r * a.cos()) as u32,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert!(ring(7.0).contains(&(0xff000000 | JAM)));
        assert!(ring(11.3).contains(&(0xff000000 | CRUST)));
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
