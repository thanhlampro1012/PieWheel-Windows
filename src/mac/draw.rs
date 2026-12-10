//! Vẽ vòng tròn bằng CoreGraphics + CoreText (giống bản Direct2D trên Windows).
//! Toạ độ: gốc trên-trái cửa sổ, y hướng xuống (view `isFlipped` / bitmap đã lật).

use super::ffi::*;
use crate::geometry::{self, Slot, CHIP_H, CHIP_W, DEAD_ZONE, INNER_R, OUTER_R, SUB_R, WINDOW_DIP};
use crate::theme::{self, Rgba};

pub struct ChipView<'a> {
    pub label: &'a str,
    pub angle: f32,
    pub hover: f32,
}

pub struct View<'a> {
    pub scale: f32,
    pub opacity: f32,
    pub hover: [f32; 6],
    pub center_hover: f32,
    pub labels: [&'a str; 6],
    pub icons: [&'a str; 6],
    pub sublabels: [Option<&'a str>; 6],
    pub available: [bool; 6],
    pub chips: &'a [ChipView<'a>],
    pub chips_open: f32,
    pub center_label: Option<&'a str>,
    pub hint: Option<&'a str>,
}

fn fill(ctx: CGContextRef, c: Rgba) {
    unsafe { CGContextSetRGBFillColor(ctx, c.r as f64, c.g as f64, c.b as f64, c.a as f64) }
}
fn stroke(ctx: CGContextRef, c: Rgba, w: f32) {
    unsafe {
        CGContextSetRGBStrokeColor(ctx, c.r as f64, c.g as f64, c.b as f64, c.a as f64);
        CGContextSetLineWidth(ctx, w as f64);
    }
}

/// Góc đồng hồ (0 = 12h, chiều kim đồng hồ) → góc CoreGraphics trong hệ y hướng xuống.
fn rad(clock_deg: f32) -> f64 {
    ((clock_deg - 90.0) as f64).to_radians()
}

fn sector_path(ctx: CGContextRef, slot: Slot) {
    const GAP_DEG: f32 = 1.4;
    let (a0, a1) = slot.span();
    let inner_gap = GAP_DEG * OUTER_R / INNER_R;
    unsafe {
        CGContextBeginPath(ctx);
        CGContextAddArc(
            ctx,
            0.0,
            0.0,
            OUTER_R as f64,
            rad(a0 + GAP_DEG),
            rad(a1 - GAP_DEG),
            0,
        );
        CGContextAddArc(
            ctx,
            0.0,
            0.0,
            INNER_R as f64,
            rad(a1 - inner_gap),
            rad(a0 + inner_gap),
            1,
        );
        CGContextClosePath(ctx);
    }
}

fn rounded_rect(ctx: CGContextRef, x: f64, y: f64, w: f64, h: f64, r: f64) {
    unsafe {
        CGContextBeginPath(ctx);
        CGContextMoveToPoint(ctx, x + r, y);
        CGContextAddArcToPoint(ctx, x + w, y, x + w, y + h, r);
        CGContextAddArcToPoint(ctx, x + w, y + h, x, y + h, r);
        CGContextAddArcToPoint(ctx, x, y + h, x, y, r);
        CGContextAddArcToPoint(ctx, x, y, x + w, y, r);
        CGContextClosePath(ctx);
    }
}

#[allow(clippy::too_many_arguments)]
/// Chữ căn giữa tại (cx, cy), cắt "…" nếu rộng hơn `max_w`.
pub fn text(
    ctx: CGContextRef,
    s: &str,
    cx: f32,
    cy: f32,
    max_w: f32,
    size: f32,
    bold: bool,
    c: Rgba,
) {
    if s.is_empty() {
        return;
    }
    unsafe {
        let cs = CGColorSpaceCreateDeviceRGB();
        let comps = [c.r as f64, c.g as f64, c.b as f64, c.a as f64];
        let color = CGColorCreate(cs, comps.as_ptr());
        // kCTFontUIFontSystem = 2, kCTFontUIFontEmphasizedSystem = 3.
        let font =
            CTFontCreateUIFontForLanguage(if bold { 3 } else { 2 }, size as f64, std::ptr::null());
        let keys = [
            kCTFontAttributeName as CFTypeRef,
            kCTForegroundColorAttributeName as CFTypeRef,
        ];
        let vals = [font as CFTypeRef, color as CFTypeRef];
        let attrs = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            vals.as_ptr(),
            2,
            &kCFTypeDictionaryKeyCallBacks as *const _ as *const _,
            &kCFTypeDictionaryValueCallBacks as *const _ as *const _,
        );
        let str = cf_string(s);
        let astr = CFAttributedStringCreate(std::ptr::null(), str, attrs);
        let mut line = CTLineCreateWithAttributedString(astr);
        let (mut asc, mut desc, mut lead) = (0.0, 0.0, 0.0);
        let mut w = CTLineGetTypographicBounds(line, &mut asc, &mut desc, &mut lead);
        if w > max_w as f64 {
            let dots = cf_string("…");
            let dattr = CFAttributedStringCreate(std::ptr::null(), dots, attrs);
            let token = CTLineCreateWithAttributedString(dattr);
            // kCTLineTruncationEnd = 1.
            let t = CTLineCreateTruncatedLine(line, max_w as f64, 1, token);
            if !t.is_null() {
                CFRelease(line);
                line = t;
                w = CTLineGetTypographicBounds(line, &mut asc, &mut desc, &mut lead);
            }
            CFRelease(token);
            CFRelease(dattr);
            CFRelease(dots);
        }
        // Hệ y xuống → lật ma trận chữ để chữ không bị ngược.
        CGContextSetTextMatrix(
            ctx,
            CGAffineTransform {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: -1.0,
                tx: 0.0,
                ty: 0.0,
            },
        );
        CGContextSetTextPosition(ctx, cx as f64 - w / 2.0, cy as f64 + (asc - desc) / 2.0);
        CTLineDraw(line, ctx);
        CFRelease(line);
        CFRelease(astr);
        CFRelease(str);
        CFRelease(attrs);
        CFRelease(font);
        CGColorRelease(color);
        CGColorSpaceRelease(cs);
    }
}

/// Vẽ cả vòng tròn vào `ctx` (đã xoá nền), kích thước `WINDOW_DIP`².
pub fn wheel(ctx: CGContextRef, v: &View) {
    let c = (WINDOW_DIP / 2.0) as f64;
    let op = v.opacity.clamp(0.0, 1.0);
    let s = v.scale.max(0.01) as f64;
    let white = Rgba::hex(0xffffff, 1.0);
    unsafe {
        // Bóng đổ mềm sau đĩa.
        CGContextSaveGState(ctx);
        CGContextTranslateCTM(ctx, c, c);
        CGContextScaleCTM(ctx, s, s);
        let cs = CGColorSpaceCreateDeviceRGB();
        let sc = CGColorCreate(cs, [0.0, 0.0, 0.0, 0.55 * op as f64].as_ptr());
        CGContextSetShadowWithColor(
            ctx,
            CGSize {
                width: 0.0,
                height: 6.0,
            },
            26.0,
            sc,
        );
        fill(ctx, theme::BG.with_alpha(0.9 * op));
        let r = OUTER_R as f64 + 2.0;
        CGContextBeginPath(ctx);
        CGContextAddEllipseInRect(ctx, CGRect::new(-r, -r, 2.0 * r, 2.0 * r));
        CGContextDrawPath(ctx, 0);
        CGColorRelease(sc);
        CGColorSpaceRelease(cs);
        CGContextRestoreGState(ctx);

        // 6 cánh.
        for (i, slot) in Slot::ALL.iter().enumerate() {
            let h = v.hover[i].clamp(0.0, 1.2);
            let (dx, dy) = geometry::polar(0.0, 0.0, 7.0 * h, slot.angle());
            CGContextSaveGState(ctx);
            CGContextTranslateCTM(ctx, c + dx as f64 * s, c + dy as f64 * s);
            CGContextScaleCTM(ctx, s, s);
            let avail = v.available[i];
            let base = theme::CARD.with_alpha(0.97 * op);
            fill(ctx, base.mix(theme::accent_tint(0.97 * op), h.min(1.0)));
            stroke(
                ctx,
                theme::BORDER
                    .mix(theme::accent(), h.min(1.0))
                    .with_alpha(op),
                1.0 + 0.6 * h.min(1.0),
            );
            sector_path(ctx, *slot);
            CGContextDrawPath(ctx, 3);

            let mid_r = (INNER_R + OUTER_R) / 2.0 + 4.0;
            let (ix, iy) = geometry::polar(0.0, 0.0, mid_r, slot.angle());
            let fg = if avail {
                theme::FG.mix(white, h.min(1.0) * 0.6)
            } else {
                theme::FG_MUTED
            };
            let icon_c = if avail && h > 0.05 {
                theme::accent().mix(fg, 0.25)
            } else {
                fg
            };
            text(
                ctx,
                v.icons[i],
                ix,
                iy - 13.0,
                30.0,
                17.0,
                true,
                icon_c.with_alpha(op),
            );
            text(
                ctx,
                v.labels[i],
                ix,
                iy + 6.0,
                74.0,
                11.5,
                true,
                fg.with_alpha(op),
            );
            if let Some(sub) = v.sublabels[i] {
                text(
                    ctx,
                    sub,
                    ix,
                    iy + 20.0,
                    70.0,
                    9.5,
                    false,
                    theme::FG_MUTED.with_alpha(op),
                );
            }
            CGContextRestoreGState(ctx);
        }

        // Vòng phụ.
        let co = v.chips_open.clamp(0.0, 1.2);
        for chip in v.chips {
            let r = OUTER_R + (SUB_R - OUTER_R) * co;
            let (x, y) = geometry::polar(0.0, 0.0, r, chip.angle);
            CGContextSaveGState(ctx);
            CGContextTranslateCTM(ctx, c + x as f64 * s, c + y as f64 * s);
            CGContextScaleCTM(ctx, s, s);
            let h = chip.hover.clamp(0.0, 1.0);
            let a = op * co.min(1.0);
            let grow = 1.0 + 0.08 * h;
            let (w, hh) = ((CHIP_W * grow) as f64, (CHIP_H * grow) as f64);
            fill(
                ctx,
                theme::CARD
                    .mix(theme::accent_tint(1.0), h)
                    .with_alpha(0.97 * a),
            );
            stroke(
                ctx,
                theme::BORDER.mix(theme::accent(), h).with_alpha(a),
                1.0 + 0.5 * h,
            );
            rounded_rect(ctx, -w / 2.0, -hh / 2.0, w, hh, hh / 2.0);
            CGContextDrawPath(ctx, 3);
            let fg = theme::FG.mix(white, h * 0.6);
            text(
                ctx,
                chip.label,
                0.0,
                0.0,
                CHIP_W - 10.0,
                11.5,
                true,
                fg.with_alpha(a),
            );
            CGContextRestoreGState(ctx);
        }

        // Nút tâm (Hủy).
        CGContextSaveGState(ctx);
        CGContextTranslateCTM(ctx, c, c);
        CGContextScaleCTM(ctx, s, s);
        let ch = v.center_hover.clamp(0.0, 1.0);
        let cr = (DEAD_ZONE - 4.0) as f64;
        fill(
            ctx,
            theme::BG
                .mix(Rgba::hex(0x3c2a2c, 1.0), ch)
                .with_alpha(0.97 * op),
        );
        stroke(
            ctx,
            theme::BORDER.mix(theme::DANGER, ch).with_alpha(op),
            1.0,
        );
        CGContextBeginPath(ctx);
        CGContextAddEllipseInRect(ctx, CGRect::new(-cr, -cr, 2.0 * cr, 2.0 * cr));
        CGContextDrawPath(ctx, 3);
        let x_c = theme::FG_MUTED.mix(theme::DANGER, ch).with_alpha(op);
        let x_y = if v.center_label.is_some() { -5.0 } else { 0.0 };
        text(ctx, "✕", 0.0, x_y, 30.0, 16.0, true, x_c);
        if let Some(name) = v.center_label {
            text(
                ctx,
                name,
                0.0,
                17.0,
                DEAD_ZONE * 2.0 - 10.0,
                9.0,
                false,
                theme::FG_MUTED.with_alpha(op * 0.9),
            );
        }
        CGContextRestoreGState(ctx);

        // Dải gợi ý hướng dẫn ở mép trên.
        if let Some(hint) = v.hint {
            fill(
                ctx,
                theme::accent().mix(theme::BG, 0.35).with_alpha(0.97 * op),
            );
            stroke(ctx, theme::accent().with_alpha(op), 1.0);
            rounded_rect(ctx, c - 205.0, 5.0, 410.0, 26.0, 13.0);
            CGContextDrawPath(ctx, 3);
            text(
                ctx,
                hint,
                c as f32,
                18.0,
                396.0,
                11.5,
                true,
                white.with_alpha(op),
            );
        }
    }
}

/// Vẽ vào bitmap RGBA `size`² (y xuống) rồi trả về (ảnh CGImage, pixel RGBA premultiplied).
pub fn render_offscreen(v: &View, scale: f64) -> (CGImageRef, Vec<u8>) {
    let n = (WINDOW_DIP as f64 * scale).round() as usize;
    let mut buf = vec![0u8; n * n * 4];
    unsafe {
        let cs = CGColorSpaceCreateDeviceRGB();
        // kCGImageAlphaPremultipliedLast = 1.
        let ctx = CGBitmapContextCreate(buf.as_mut_ptr() as *mut _, n, n, 8, n * 4, cs, 1);
        CGContextTranslateCTM(ctx, 0.0, n as f64);
        CGContextScaleCTM(ctx, scale, -scale);
        wheel(ctx, v);
        let img = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
        (img, buf)
    }
}

/// Ghi CGImage ra file PNG.
pub fn save_png(img: CGImageRef, path: &std::path::Path) -> bool {
    unsafe {
        let url = cf_file_url(path);
        let ty = cf_string("public.png");
        let dest = CGImageDestinationCreateWithURL(url, ty, 1, std::ptr::null());
        let ok = if dest.is_null() {
            false
        } else {
            CGImageDestinationAddImage(dest, img, std::ptr::null());
            let ok = CGImageDestinationFinalize(dest);
            CFRelease(dest);
            ok
        };
        CFRelease(ty);
        CFRelease(url);
        ok
    }
}
