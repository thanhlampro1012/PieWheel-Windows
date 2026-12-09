//! Hình học vòng tròn PieWheel: 6 cánh đặt theo mặt đồng hồ + vùng tâm "Hủy".
//!
//! Góc được tính theo chiều kim đồng hồ, 0° = hướng 12h (lên trên).
//! Các cánh không chia đều: ranh giới mỗi cánh là trung điểm giữa 2 cánh kề nhau,
//! nên hất chuột "gần hướng nào nhất" sẽ chọn cánh đó.

/// Bán kính vùng tâm (DIP) — thả chuột trong vùng này = Hủy.
pub const DEAD_ZONE: f32 = 34.0;
/// Bán kính trong của vành cánh (DIP).
pub const INNER_R: f32 = 46.0;
/// Bán kính ngoài của vành cánh (DIP).
pub const OUTER_R: f32 = 132.0;
/// Kích thước cửa sổ overlay (DIP), đủ chỗ cho hiệu ứng scale lò xo + viền.
pub const WINDOW_DIP: f32 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// 12h — Ghim nổi & Độ mờ cửa sổ.
    Pin,
    /// 2h — SnapLens (OCR & QR).
    SnapLens,
    /// 3h — Chia nửa phải.
    SnapRight,
    /// 6h — Cánh thông minh theo App.
    Smart,
    /// 9h — Chia nửa trái.
    SnapLeft,
    /// 10h — Text Tools.
    TextTools,
}

impl Slot {
    pub const ALL: [Slot; 6] = [
        Slot::Pin,
        Slot::SnapLens,
        Slot::SnapRight,
        Slot::Smart,
        Slot::SnapLeft,
        Slot::TextTools,
    ];

    /// Góc trung tâm của cánh (độ, chiều kim đồng hồ từ 12h).
    pub fn angle(self) -> f32 {
        match self {
            Slot::Pin => 0.0,
            Slot::SnapLens => 60.0,
            Slot::SnapRight => 90.0,
            Slot::Smart => 180.0,
            Slot::SnapLeft => 270.0,
            Slot::TextTools => 300.0,
        }
    }

    pub fn index(self) -> usize {
        Slot::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// Khoảng góc [bắt đầu, kết thúc) của cánh (độ). `start` có thể âm với cánh 12h.
    pub fn span(self) -> (f32, f32) {
        let i = self.index();
        let n = Slot::ALL.len();
        let prev = Slot::ALL[(i + n - 1) % n].angle();
        let next = Slot::ALL[(i + 1) % n].angle();
        let me = self.angle();
        let gap_prev = (me - prev).rem_euclid(360.0);
        let gap_next = (next - me).rem_euclid(360.0);
        (me - gap_prev / 2.0, me + gap_next / 2.0)
    }
}

/// Chuyển vector (dx, dy) theo toạ độ màn hình (y hướng xuống) sang góc đồng hồ [0, 360).
pub fn clock_angle(dx: f32, dy: f32) -> f32 {
    // atan2(dx, -dy): 0 khi hướng lên, tăng theo chiều kim đồng hồ.
    dx.atan2(-dy).to_degrees().rem_euclid(360.0)
}

/// Xác định cánh đang được trỏ tới. `None` = đang ở vùng tâm (Hủy).
///
/// Ra ngoài bán kính ngoài vẫn tính là chọn (cơ chế "hất").
pub fn hit_test(dx: f32, dy: f32) -> Option<Slot> {
    if (dx * dx + dy * dy).sqrt() < DEAD_ZONE {
        return None;
    }
    let a = clock_angle(dx, dy);
    Slot::ALL.into_iter().find(|s| {
        let (start, end) = s.span();
        let rel = (a - start).rem_euclid(360.0);
        rel < end - start
    })
}

/// Điểm trên đường tròn bán kính `r` tại góc đồng hồ `deg`, quanh tâm (cx, cy).
pub fn polar(cx: f32, cy: f32, r: f32, deg: f32) -> (f32, f32) {
    let rad = deg.to_radians();
    (cx + r * rad.sin(), cy - r * rad.cos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_is_cancel() {
        assert_eq!(hit_test(0.0, 0.0), None);
        assert_eq!(hit_test(10.0, -10.0), None);
    }

    #[test]
    fn cardinal_directions() {
        assert_eq!(hit_test(0.0, -100.0), Some(Slot::Pin));
        assert_eq!(hit_test(100.0, 0.0), Some(Slot::SnapRight));
        assert_eq!(hit_test(0.0, 100.0), Some(Slot::Smart));
        assert_eq!(hit_test(-100.0, 0.0), Some(Slot::SnapLeft));
    }

    #[test]
    fn diagonal_slots() {
        // 2h ≈ 60°, 10h ≈ 300°.
        let (x, y) = polar(0.0, 0.0, 100.0, 55.0);
        assert_eq!(hit_test(x, y), Some(Slot::SnapLens));
        let (x, y) = polar(0.0, 0.0, 100.0, 305.0);
        assert_eq!(hit_test(x, y), Some(Slot::TextTools));
    }

    #[test]
    fn flick_far_outside_still_selects() {
        assert_eq!(hit_test(0.0, -2000.0), Some(Slot::Pin));
    }

    #[test]
    fn spans_cover_full_circle() {
        let total: f32 = Slot::ALL
            .iter()
            .map(|s| {
                let (a, b) = s.span();
                b - a
            })
            .sum();
        assert!((total - 360.0).abs() < 0.01);
        // Mỗi độ đều thuộc đúng 1 cánh.
        for deg in 0..360 {
            let (x, y) = polar(0.0, 0.0, 100.0, deg as f32 + 0.5);
            assert!(hit_test(x, y).is_some(), "góc {deg} không thuộc cánh nào");
        }
    }

    #[test]
    fn clock_angle_basics() {
        assert!((clock_angle(0.0, -1.0) - 0.0).abs() < 0.01);
        assert!((clock_angle(1.0, 0.0) - 90.0).abs() < 0.01);
        assert!((clock_angle(0.0, 1.0) - 180.0).abs() < 0.01);
        assert!((clock_angle(-1.0, 0.0) - 270.0).abs() < 0.01);
    }
}
