//! Nhận dạng chữ offline bằng `Windows.Media.Ocr` (có sẵn trong Windows 10/11).
//! Ngôn ngữ lấy theo cài đặt của người dùng; cần đã cài gói OCR tương ứng
//! (Settings → Time & language → Language → Optional features).

use crate::capture::Image;
use crate::table::Word;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Hệ số phóng to: chữ giao diện (11–14 px) cần to hơn để OCR đọc đúng.
fn scale_for(img: &Image, max_dim: usize) -> usize {
    let side = img.w.max(img.h);
    let f = if side < 500 {
        3
    } else if side < 1500 {
        2
    } else {
        1
    };
    (1..=f).rev().find(|k| side * k <= max_dim).unwrap_or(1)
}

/// Kết quả OCR: chữ (mỗi dòng OCR một dòng) + toạ độ từng từ (để bóc bảng).
pub struct OcrOut {
    pub text: String,
    pub words: Vec<Word>,
}

/// Đọc chữ trong ảnh.
pub fn recognize(img: &Image) -> Result<OcrOut, String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| "Chưa có gói OCR cho ngôn ngữ của Windows".to_string())?;
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4096) as usize;
    let img = img.upscale(scale_for(img, max_dim));
    if img.w > max_dim || img.h > max_dim {
        return Err(format!("Vùng chọn quá lớn (tối đa {max_dim} px)"));
    }
    let err = |e: windows::core::Error| format!("OCR lỗi: {}", e.message());
    let writer = DataWriter::new().map_err(err)?;
    writer.WriteBytes(&img.bgra).map_err(err)?;
    let buffer = writer.DetachBuffer().map_err(err)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        img.w as i32,
        img.h as i32,
    )
    .map_err(err)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(err)?
        .get()
        .map_err(err)?;
    let lines = result.Lines().map_err(err)?;
    let mut out: Vec<String> = Vec::new();
    let mut words: Vec<Word> = Vec::new();
    for line in lines {
        if let Ok(t) = line.Text() {
            let t = t.to_string_lossy();
            if !t.trim().is_empty() {
                out.push(t);
            }
        }
        if let Ok(ws) = line.Words() {
            for w in ws {
                if let (Ok(r), Ok(t)) = (w.BoundingRect(), w.Text()) {
                    words.push(Word {
                        x: r.X,
                        y: r.Y,
                        w: r.Width,
                        h: r.Height,
                        text: t.to_string_lossy(),
                    });
                }
            }
        }
    }
    Ok(OcrOut {
        text: out.join("\r\n"),
        words,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_respects_limits() {
        let small = Image {
            w: 300,
            h: 40,
            bgra: vec![255; 300 * 40 * 4],
        };
        assert_eq!(scale_for(&small, 10_000), 3);
        assert_eq!(scale_for(&small, 700), 2);
        let big = Image {
            w: 2000,
            h: 10,
            bgra: Vec::new(),
        };
        assert_eq!(scale_for(&big, 10_000), 1);
    }

    /// Vẽ chữ cỡ giao diện (15 px) bằng GDI rồi OCR lại → phải đọc ra đúng chữ.
    #[test]
    fn reads_rendered_ui_text() {
        use crate::capture::Dib;
        use crate::gdi;
        use crate::theme::Rgba;
        use windows::Win32::Graphics::Gdi::{DeleteObject, DT_NOPREFIX, DT_SINGLELINE};
        let d = Dib::new(360, 40).unwrap();
        let f = gdi::font(15, false);
        gdi::fill(d.dc(), gdi::rect(0, 0, 360, 40), Rgba::hex(0xffffff, 1.0));
        gdi::text(
            d.dc(),
            "PieWheel SnapLens reads 2026",
            gdi::rect(8, 10, 350, 34),
            f,
            Rgba::hex(0x1f2328, 1.0),
            DT_SINGLELINE | DT_NOPREFIX,
        );
        unsafe {
            let _ = DeleteObject(f);
        }
        let img = d.crop(gdi::rect(0, 0, 360, 40)).unwrap();
        match recognize(&img) {
            Ok(o) => {
                let t = o.text;
                assert!(t.contains("SnapLens") && t.contains("2026"), "OCR: {t:?}");
                assert!(o.words.len() >= 4);
            }
            Err(e) => assert!(e.contains("gói OCR"), "{e}"),
        }
    }

    /// Vẽ bảng 3 cột × 3 hàng bằng GDI → OCR → bóc bảng phải ra đúng 3 cột.
    #[test]
    fn reads_rendered_table() {
        use crate::capture::Dib;
        use crate::theme::Rgba;
        use crate::{gdi, table};
        use windows::Win32::Graphics::Gdi::{DeleteObject, DT_NOPREFIX, DT_SINGLELINE};
        let d = Dib::new(420, 110).unwrap();
        let f = gdi::font(16, false);
        gdi::fill(d.dc(), gdi::rect(0, 0, 420, 110), Rgba::hex(0xffffff, 1.0));
        let rows = [
            ["Name", "Score", "Grade"],
            ["Alice", "85", "B"],
            ["Robert", "92", "A"],
        ];
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (x, y) = (10 + c as i32 * 150, 8 + r as i32 * 34);
                gdi::text(
                    d.dc(),
                    cell,
                    gdi::rect(x, y, x + 140, y + 26),
                    f,
                    Rgba::hex(0x1f2328, 1.0),
                    DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }
        unsafe {
            let _ = DeleteObject(f);
        }
        let img = d.crop(gdi::rect(0, 0, 420, 110)).unwrap();
        let Ok(o) = recognize(&img) else { return }; // máy không có gói OCR
        let t = table::build(&o.words).expect("phải nhận ra bảng");
        assert_eq!(t.len(), 3, "{t:?}");
        assert!(t.iter().all(|r| r.len() == 3), "{t:?}");
        assert_eq!(t[0][1], "Score");
        assert_eq!(t[2][0], "Robert");
    }

    /// Chạy thật OCR của Windows trên ảnh trắng → không có chữ (kiểm tra gọi WinRT không lỗi).
    #[test]
    fn blank_image_has_no_text() {
        let img = Image {
            w: 200,
            h: 60,
            bgra: vec![255; 200 * 60 * 4],
        };
        match recognize(&img) {
            Ok(o) => assert!(o.text.is_empty() && o.words.is_empty()),
            Err(e) => assert!(e.contains("gói OCR"), "{e}"),
        }
    }
}
