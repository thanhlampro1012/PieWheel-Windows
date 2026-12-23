// Hình icon PieWheel (thuần Rust, không phụ thuộc `windows`): dùng chung cho
// `appicon.rs` (icon khay / Studio lúc chạy) và `build.rs` (icon nhúng trong exe).
// File này được `include!`, không phải module riêng.
//
// Icon là cái bánh nhìn từ trên xuống: đĩa men viền màu người dùng chọn, vỏ bánh vàng,
// nhân đỏ, và một miếng đã bị lấy đi.

const DISH: u32 = 0xffffff;
const CRUST: u32 = 0xe2a24b;
const JAM: u32 = 0xc4243b;

/// Đổi màu người dùng chọn thành "màu men": đủ đậm để chữ trắng đọc rõ (tương phản từ 5:1).
pub fn enamel_rgb(rgb: u32) -> u32 {
    let c = [(rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff].map(|v| v as f32 / 255.0);
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let l0 = (max + min) / 2.0;
    let s0 = if d < 1e-4 {
        0.0
    } else {
        d / (1.0 - (2.0 * l0 - 1.0).abs()).max(1e-4)
    };
    let h = if d < 1e-4 {
        0.0
    } else if max == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if max == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    };
    // Màu gần xám giữ nguyên độ xám; màu nhạt được kéo đậm lên cho ra chất men.
    let s = if d < 0.12 { s0.min(0.3) } else { s0.clamp(0.62, 0.86) };
    let mut l = l0.min(0.5);
    loop {
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
        let m = l - chroma / 2.0;
        let (r, g, b) = match h as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let out = [r + m, g + m, b + m];
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let lum = 0.2126 * lin(out[0]) + 0.7152 * lin(out[1]) + 0.0722 * lin(out[2]);
        if 1.05 / (lum + 0.05) >= 5.0 || l < 0.05 {
            let q = out.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
            return q[0] << 16 | q[1] << 8 | q[2];
        }
        l -= 0.01;
    }
}

/// Ảnh `size`×`size`, mỗi pixel `0xAARRGGBB` (alpha thẳng, không premultiply), hàng trên trước.
pub fn pixels(size: u32, accent: u32) -> Vec<u32> {
    use std::f32::consts::{PI, TAU};
    const SS: u32 = 4; // khử răng cưa 4×4 mẫu / pixel
    let rim = enamel_rgb(accent);
    let s = size as f32;
    let c = s / 2.0;
    let small = size < 24;
    let (r_dish, r_white) = (s * 0.495, s * if small { 0.42 } else { 0.435 });
    let (r_crust, r_jam) = (s * if small { 0.40 } else { 0.385 }, s * 0.30);
    // Miếng bị lấy đi: từ 12h đến gần 2h.
    let (cut0, cut1) = (0.0f32, PI * 0.31);
    let slot = s * if small { 0.035 } else { 0.022 };
    let mut out = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut a, mut r, mut g, mut b) = (0f32, 0f32, 0f32, 0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32 - c;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32 - c;
                    let d = (px * px + py * py).sqrt();
                    if d > r_dish {
                        continue;
                    }
                    let ang = px.atan2(-py).rem_euclid(TAU);
                    let scallop = if small { 0.0 } else { (ang * 14.0).cos().abs() * s * 0.022 };
                    let mut col = if d > r_white { rim } else { DISH };
                    let gone = ang > cut0 && ang < cut1;
                    if !gone && d <= r_crust + scallop {
                        // Đường cắt: 6 miếng còn lại chia phần chưa lấy.
                        let seg = (TAU - cut1) / 5.0;
                        let k = ((ang - cut1).rem_euclid(TAU) / seg).round();
                        let line = cut1 + k * seg;
                        let off = (d * (ang - line).sin()).abs();
                        let near = (ang - line).cos() > 0.0;
                        col = if near && off < slot {
                            if small { CRUST } else { DISH }
                        } else if d <= r_jam {
                            JAM
                        } else {
                            CRUST
                        };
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
