//! Animation lò xo (spring) đơn giản, độc lập với tần số quét màn hình.
//!
//! Ví dụ đời thường: giống một quả nặng treo trên lò xo — kéo tới `target`,
//! nó lao tới, vượt nhẹ rồi dừng lại êm.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Độ cứng lò xo (càng lớn càng nhanh).
    pub stiffness: f32,
    /// Hệ số cản (càng lớn càng ít nảy).
    pub damping: f32,
}

impl Spring {
    pub const fn new(value: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            stiffness,
            damping,
        }
    }

    /// Đặt ngay giá trị, không animate.
    pub fn snap_to(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    /// Tiến animation thêm `dt` giây. Chia nhỏ bước để ổn định khi khung hình bị trễ.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        let steps = (dt / 0.004).ceil().max(1.0) as u32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let force = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < 0.001 && self.velocity.abs() < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converges_to_target() {
        let mut s = Spring::new(0.0, 380.0, 26.0);
        s.target = 1.0;
        for _ in 0..240 {
            s.step(1.0 / 120.0);
        }
        assert!(s.is_settled());
        assert_eq!(s.value, 1.0);
    }

    #[test]
    fn overshoots_a_little_when_underdamped() {
        let mut s = Spring::new(0.0, 380.0, 22.0);
        s.target = 1.0;
        let mut max_v = 0.0f32;
        for _ in 0..120 {
            s.step(1.0 / 144.0);
            max_v = max_v.max(s.value);
        }
        assert!(max_v > 1.0 && max_v < 1.2, "max = {max_v}");
    }

    #[test]
    fn large_dt_is_stable() {
        let mut s = Spring::new(0.0, 380.0, 26.0);
        s.target = 1.0;
        for _ in 0..30 {
            s.step(1.0);
        }
        assert!(s.value.is_finite());
        assert!((s.value - 1.0).abs() < 0.01);
    }
}
