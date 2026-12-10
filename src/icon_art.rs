// Hình icon PieWheel (thuần Rust, không phụ thuộc `windows`): dùng chung cho
// `appicon.rs` (icon khay / Studio lúc chạy) và `build.rs` (icon nhúng trong exe).
// File này được `include!`, không phải module riêng.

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
