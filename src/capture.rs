//! Chụp màn hình bằng GDI vào DIB 32-bit (BGRA, top-down) để overlay "đóng băng" màn hình,
//! cắt vùng cho OCR/QR và đọc màu pixel cho kính lúp.

use std::ffi::c_void;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Average the small region under the wheel once per opening for the glass fill.
pub fn wheel_backdrop(x: i32, y: i32, size: i32) -> Option<Image> {
    use windows::Win32::Graphics::Gdi::{GdiFlush, SetStretchBltMode, StretchBlt, HALFTONE};
    let tile = Dib::new(24, 24)?;
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        SetStretchBltMode(tile.dc(), HALFTONE);
        let result = StretchBlt(tile.dc(), 0, 0, 24, 24, screen, x, y, size, size, SRCCOPY);
        ReleaseDC(None, screen);
        if !result.as_bool() {
            return None;
        }
        let _ = GdiFlush();
    }
    tile.crop(RECT {
        left: 0,
        top: 0,
        right: 24,
        bottom: 24,
    })
}

/// Ảnh BGRA thuần (không giữ handle GDI) — gửi được sang thread khác.
#[derive(Clone)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
}

impl Image {
    /// Phóng to `f` lần (nội suy song tuyến) — chữ nhỏ trên màn hình OCR chính xác hơn.
    pub fn upscale(&self, f: usize) -> Image {
        if f <= 1 {
            return self.clone();
        }
        let (w, h) = (self.w * f, self.h * f);
        let mut out = vec![0u8; w * h * 4];
        let src = |x: usize, y: usize, c: usize| self.bgra[(y * self.w + x) * 4 + c] as f32;
        for y in 0..h {
            let fy = ((y as f32 + 0.5) / f as f32 - 0.5).max(0.0);
            let y0 = (fy as usize).min(self.h - 1);
            let y1 = (y0 + 1).min(self.h - 1);
            let ty = fy - y0 as f32;
            for x in 0..w {
                let fx = ((x as f32 + 0.5) / f as f32 - 0.5).max(0.0);
                let x0 = (fx as usize).min(self.w - 1);
                let x1 = (x0 + 1).min(self.w - 1);
                let tx = fx - x0 as f32;
                let i = (y * w + x) * 4;
                for c in 0..3 {
                    let top = src(x0, y0, c) * (1.0 - tx) + src(x1, y0, c) * tx;
                    let bot = src(x0, y1, c) * (1.0 - tx) + src(x1, y1, c) * tx;
                    out[i + c] = (top * (1.0 - ty) + bot * ty).round() as u8;
                }
                out[i + 3] = 255;
            }
        }
        Image { w, h, bgra: out }
    }
}

/// DIB section gắn sẵn vào một memory DC.
pub struct Dib {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl Dib {
    pub fn new(w: i32, h: i32) -> Option<Dib> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(bmp);
                let _ = DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Dib {
                w,
                h,
                dc,
                bmp,
                old,
                bits: bits as *mut u8,
            })
        }
    }

    /// DIB chứa bản sao của ảnh (để vẽ lại bằng GDI, vd cửa sổ ghim ảnh).
    pub fn from_image(img: &Image) -> Option<Dib> {
        let mut d = Dib::new(img.w as i32, img.h as i32)?;
        d.bytes_mut().copy_from_slice(&img.bgra);
        Some(d)
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) }
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }

    /// Màu (r, g, b) tại toạ độ trong ảnh; ngoài ảnh → `None`.
    pub fn pixel(&self, x: i32, y: i32) -> Option<(u8, u8, u8)> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        let i = ((y * self.w + x) * 4) as usize;
        let b = self.bytes();
        Some((b[i + 2], b[i + 1], b[i]))
    }

    /// Cắt một vùng (đã kẹp vào trong ảnh).
    pub fn crop(&self, r: RECT) -> Option<Image> {
        let (l, t) = (r.left.max(0), r.top.max(0));
        let (rr, bb) = (r.right.min(self.w), r.bottom.min(self.h));
        if rr <= l || bb <= t {
            return None;
        }
        let (w, h) = ((rr - l) as usize, (bb - t) as usize);
        let src = self.bytes();
        let mut out = Vec::with_capacity(w * h * 4);
        for y in t..bb {
            let start = ((y * self.w + l) * 4) as usize;
            out.extend_from_slice(&src[start..start + w * 4]);
        }
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Some(Image { w, h, bgra: out })
    }

    /// Bản sao tối đi (phủ màu nền theme ~55%) — làm nền cho chế độ khoanh vùng.
    pub fn dimmed(&self, keep: f32, tint: (u8, u8, u8)) -> Option<Dib> {
        let mut d = Dib::new(self.w, self.h)?;
        let add = [
            tint.2 as f32 * (1.0 - keep),
            tint.1 as f32 * (1.0 - keep),
            tint.0 as f32 * (1.0 - keep),
        ];
        let src = self.bytes();
        for (o, s) in d
            .bytes_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0)
        {
            for c in 0..3 {
                o[c] = (s[c] as f32 * keep + add[c]) as u8;
            }
            o[3] = 255;
        }
        Some(d)
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Ảnh chụp toàn bộ màn hình ảo (mọi màn hình). `x, y` = góc trên-trái (pixel vật lý).
pub struct Screenshot {
    pub x: i32,
    pub y: i32,
    pub dib: Dib,
}

impl Screenshot {
    pub fn capture() -> Option<Screenshot> {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let dib = Dib::new(w, h)?;
            let screen = GetDC(None);
            let ok = BitBlt(dib.dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT).is_ok();
            ReleaseDC(None, screen);
            ok.then_some(Screenshot { x, y, dib })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale_keeps_corners_and_size() {
        let img = Image {
            w: 2,
            h: 1,
            bgra: vec![0, 0, 0, 255, 200, 200, 200, 255],
        };
        let up = img.upscale(3);
        assert_eq!((up.w, up.h), (6, 3));
        assert_eq!(up.bgra[0], 0);
        assert_eq!(up.bgra[(6 - 1) * 4], 200);
    }

    #[test]
    fn dib_crop_and_pixel() {
        let mut d = Dib::new(4, 3).unwrap();
        let b = d.bytes_mut();
        let i = (4 + 2) * 4; // (x=2, y=1)
        b[i..i + 3].copy_from_slice(&[10, 20, 30]);
        assert_eq!(d.pixel(2, 1), Some((30, 20, 10)));
        assert_eq!(d.pixel(4, 0), None);
        let c = d
            .crop(RECT {
                left: 2,
                top: 1,
                right: 9,
                bottom: 2,
            })
            .unwrap();
        assert_eq!((c.w, c.h), (2, 1));
        assert_eq!(&c.bgra[..4], &[10, 20, 30, 255]);
    }
}
