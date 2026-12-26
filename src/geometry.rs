//! Hình học vòng tròn PieWheel: 8 cánh trên Windows, 6 trên macOS và vùng tâm "Hủy".
//!
//! Góc được tính theo chiều kim đồng hồ, 0° = hướng 12h (lên trên).
//! Các cánh không chia đều: ranh giới mỗi cánh là trung điểm giữa 2 cánh kề nhau,
//! nên hất chuột "gần hướng nào nhất" sẽ chọn cánh đó.

/// Bán kính vùng tâm (DIP) — thả chuột trong vùng này = Hủy.
pub const DEAD_ZONE: f32 = 34.0;
/// Bán kính trong của vành cánh (DIP).
pub const INNER_R: f32 = 46.0;
/// Bán kính ngoài của vành cánh (DIP).
pub const OUTER_R: f32 = if cfg!(windows) { 158.0 } else { 132.0 };
/// Kích thước cửa sổ overlay (DIP), đủ chỗ cho vòng phụ + hiệu ứng scale lò xo.
pub const WINDOW_DIP: f32 = if cfg!(windows) { 580.0 } else { 470.0 };
/// Bán kính tâm các chip vòng phụ (DIP).
pub const SUB_R: f32 = if cfg!(windows) { 228.0 } else { 182.0 };
/// Bắt đầu vùng chọn chip (ra ngoài vành cánh một chút).
pub const SUB_R_IN: f32 = OUTER_R + 10.0;
/// Bán kính vẩy xuyên qua vành chính để mở nhanh vòng phụ (khi bật `sub_flick`).
pub const SUB_FLICK_R: f32 = SUB_R_IN;
/// Góc giữa 2 chip kề nhau (độ).
pub const SUB_STEP: f32 = 30.0;
/// Kích thước chip (DIP).
pub const CHIP_W: f32 = 96.0;
pub const CHIP_H: f32 = 30.0;
/// Giữ yên trên 1 cánh bao lâu thì bung vòng phụ (ms).
pub const SUB_DWELL_MS: u64 = 220;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    #[cfg(windows)]
    Island,
    #[cfg(windows)]
    History,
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
    #[cfg(windows)]
    pub const ALL: [Slot; 8] = [
        Slot::Pin,
        Slot::SnapLens,
        Slot::SnapRight,
        Slot::Smart,
        Slot::Island,
        Slot::History,
        Slot::SnapLeft,
        Slot::TextTools,
    ];
    #[cfg(not(windows))]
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
            Slot::SnapLens => {
                if cfg!(windows) {
                    45.0
                } else {
                    60.0
                }
            }
            Slot::SnapRight => 90.0,
            Slot::Smart => {
                if cfg!(windows) {
                    135.0
                } else {
                    180.0
                }
            }
            #[cfg(windows)]
            Slot::Island => 180.0,
            #[cfg(windows)]
            Slot::History => 225.0,
            Slot::SnapLeft => 270.0,
            Slot::TextTools => {
                if cfg!(windows) {
                    315.0
                } else {
                    300.0
                }
            }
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

/// Góc đồng hồ của `n` chip, xếp đều quanh góc cánh `center`.
pub fn chip_angles(center: f32, n: usize) -> Vec<f32> {
    let mid = (n as f32 - 1.0) / 2.0;
    (0..n)
        .map(|i| (center + (i as f32 - mid) * SUB_STEP).rem_euclid(360.0))
        .collect()
}

/// Chip đang được trỏ khi vòng phụ của cánh có góc `center` đang mở.
/// Chỉ tính khi con trỏ đã ra ngoài `SUB_R_IN`.
pub fn sub_hit(dx: f32, dy: f32, center: f32, n: usize) -> Option<usize> {
    if n == 0 || (dx * dx + dy * dy).sqrt() < SUB_R_IN {
        return None;
    }
    let a = clock_angle(dx, dy);
    let diff = |b: f32| {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    chip_angles(center, n)
        .into_iter()
        .enumerate()
        .map(|(i, b)| (i, diff(b)))
        .filter(|(_, d)| *d <= SUB_STEP * 0.75)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(i, _)| i)
}

/// Kết quả kiểm tra điều kiện mở vòng phụ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubTrigger {
    None,
    /// Giữ yên trong vành chính đủ `SUB_DWELL_MS`.
    Dwell(Slot),
    /// Vẩy liên tục vượt ra ngoài `SUB_FLICK_R` khi bật Gesture Chaining (`sub_flick`).
    FlickThrough(Slot),
}

/// Quyết định có mở vòng phụ từ con trỏ `(dx, dy)` (DIP) hay không.
pub fn sub_open_trigger(
    dx: f32,
    dy: f32,
    main: Option<Slot>,
    dwell_slot: Option<Slot>,
    dwell_ms: u64,
    flick_through: bool,
) -> SubTrigger {
    let Some(slot) = main else {
        return SubTrigger::None;
    };
    let r = dx.hypot(dy);
    if flick_through && r >= SUB_FLICK_R {
        return SubTrigger::FlickThrough(slot);
    }
    if dwell_slot == Some(slot) && dwell_ms >= SUB_DWELL_MS && r <= SUB_R_IN {
        return SubTrigger::Dwell(slot);
    }
    SubTrigger::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_fan_around_slot() {
        let a = chip_angles(0.0, 3);
        assert_eq!(a, vec![330.0, 0.0, 30.0]);
        assert_eq!(chip_angles(180.0, 4), vec![135.0, 165.0, 195.0, 225.0]);
        // Chip vẫn nằm gọn trong cửa sổ.
        const { assert!(SUB_R + CHIP_W / 2.0 < WINDOW_DIP / 2.0) };
    }

    #[test]
    fn sub_hit_picks_nearest_chip() {
        let at = |r: f32, deg: f32| polar(0.0, 0.0, r, deg);
        // Còn trong vành cánh → không chọn chip.
        let (x, y) = at(OUTER_R - 5.0, 0.0);
        assert_eq!(sub_hit(x, y, 0.0, 3), None);
        let (x, y) = at(SUB_R, 28.0);
        assert_eq!(sub_hit(x, y, 0.0, 3), Some(2));
        let (x, y) = at(SUB_R + 60.0, 335.0);
        assert_eq!(sub_hit(x, y, 0.0, 3), Some(0));
        // Quá xa chip ngoài cùng.
        let (x, y) = at(SUB_R, 90.0);
        assert_eq!(sub_hit(x, y, 0.0, 3), None);
        assert_eq!(sub_hit(x, y, 0.0, 0), None);
    }

    #[test]
    fn center_is_cancel() {
        assert_eq!(hit_test(0.0, 0.0), None);
        assert_eq!(hit_test(10.0, -10.0), None);
    }

    #[test]
    fn cardinal_directions() {
        assert_eq!(hit_test(0.0, -100.0), Some(Slot::Pin));
        assert_eq!(hit_test(100.0, 0.0), Some(Slot::SnapRight));
        #[cfg(not(windows))]
        assert_eq!(hit_test(0.0, 100.0), Some(Slot::Smart));
        #[cfg(windows)]
        assert_eq!(hit_test(0.0, 100.0), Some(Slot::Island));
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

    #[test]
    fn sub_open_trigger_supports_dwell_and_flick_through() {
        let inside = polar(0.0, 0.0, OUTER_R - 20.0, 0.0);
        let beyond = polar(0.0, 0.0, SUB_FLICK_R + 12.0, 0.0);

        // Mặc định (flick_through = false): giữ yên >= 220ms mở Dwell; vẩy xa không tự mở vòng phụ.
        assert_eq!(
            sub_open_trigger(inside.0, inside.1, Some(Slot::Pin), Some(Slot::Pin), 100, false),
            SubTrigger::None
        );
        assert_eq!(
            sub_open_trigger(inside.0, inside.1, Some(Slot::Pin), Some(Slot::Pin), SUB_DWELL_MS, false),
            SubTrigger::Dwell(Slot::Pin)
        );
        assert_eq!(
            sub_open_trigger(beyond.0, beyond.1, Some(Slot::Pin), Some(Slot::Pin), 500, false),
            SubTrigger::None
        );

        // Gesture Chaining (flick_through = true): vẩy xuyên ra ngoài mở tức thì kể cả dwell = 0.
        assert_eq!(
            sub_open_trigger(beyond.0, beyond.1, Some(Slot::Pin), None, 0, true),
            SubTrigger::FlickThrough(Slot::Pin)
        );
        // Còn trong vành chính và chưa giữ đủ lâu → vẫn thả để chạy cánh chính.
        assert_eq!(
            sub_open_trigger(inside.0, inside.1, Some(Slot::Pin), Some(Slot::Pin), 50, true),
            SubTrigger::None
        );
        // Ở tâm → không mở.
        assert_eq!(
            sub_open_trigger(0.0, 0.0, None, Some(Slot::Pin), 500, true),
            SubTrigger::None
        );
    }
}
