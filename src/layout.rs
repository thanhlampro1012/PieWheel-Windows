//! Tính vị trí snap cửa sổ (logic thuần, không gọi Win32 → test được).
//!
//! Chu kỳ khi hất liên tục về bên trái (bên phải đối xứng):
//! `bất kỳ` → `nửa trái` → `1/4 trên-trái` → `1/4 dưới-trái` → `nửa phải màn hình bên trái`
//! (nếu không có màn hình bên trái thì quay lại `nửa trái`).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    /// Hai rect gần như trùng nhau (sai số `tol` px mỗi cạnh).
    pub fn approx_eq(&self, o: &Rect, tol: i32) -> bool {
        (self.left - o.left).abs() <= tol
            && (self.top - o.top).abs() <= tol
            && (self.right - o.right).abs() <= tol
            && (self.bottom - o.bottom).abs() <= tol
    }
    /// `self` phủ kín `o` (dùng cho kiểm tra fullscreen).
    pub fn covers(&self, o: &Rect) -> bool {
        self.left <= o.left && self.top <= o.top && self.right >= o.right && self.bottom >= o.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

const TOL: i32 = 10;

fn half(work: &Rect, side: Side) -> Rect {
    let mid = work.left + work.width() / 2;
    match side {
        Side::Left => Rect::new(work.left, work.top, mid, work.bottom),
        Side::Right => Rect::new(mid, work.top, work.right, work.bottom),
    }
}

fn quarter(work: &Rect, side: Side, top: bool) -> Rect {
    let h = half(work, side);
    let mid_y = work.top + work.height() / 2;
    if top {
        Rect::new(h.left, h.top, h.right, mid_y)
    } else {
        Rect::new(h.left, mid_y, h.right, h.bottom)
    }
}

/// Tìm màn hình kề bên theo hướng `side` (có chồng lấn theo chiều dọc), gần nhất.
fn neighbor<'a>(cur: &Rect, monitors: &'a [Rect], side: Side) -> Option<&'a Rect> {
    monitors
        .iter()
        .filter(|m| !m.approx_eq(cur, 0))
        .filter(|m| m.top < cur.bottom && m.bottom > cur.top)
        .filter(|m| match side {
            Side::Left => m.right <= cur.left + TOL,
            Side::Right => m.left >= cur.right - TOL,
        })
        .min_by_key(|m| match side {
            Side::Left => cur.left - m.right,
            Side::Right => m.left - cur.right,
        })
}

/// Vị trí kế tiếp của cửa sổ (`frame` = khung nhìn thấy) khi hất về `side`.
///
/// `work` = vùng làm việc của màn hình chứa cửa sổ, `monitors` = vùng làm việc mọi màn hình.
pub fn next_snap(side: Side, frame: &Rect, work: &Rect, monitors: &[Rect]) -> Rect {
    let h = half(work, side);
    let q_top = quarter(work, side, true);
    let q_bot = quarter(work, side, false);
    if frame.approx_eq(&h, TOL) {
        q_top
    } else if frame.approx_eq(&q_top, TOL) {
        q_bot
    } else if frame.approx_eq(&q_bot, TOL) {
        let opposite = match side {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        match neighbor(work, monitors, side) {
            Some(m) => half(m, opposite),
            None => h,
        }
    } else {
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Rect = Rect::new(0, 0, 1920, 1040);
    const LEFT_MON: Rect = Rect::new(-1280, 0, 0, 984);

    #[test]
    fn cycle_left_single_monitor() {
        let mons = [MAIN];
        let win = Rect::new(300, 200, 1200, 800);
        let a = next_snap(Side::Left, &win, &MAIN, &mons);
        assert_eq!(a, Rect::new(0, 0, 960, 1040));
        let b = next_snap(Side::Left, &a, &MAIN, &mons);
        assert_eq!(b, Rect::new(0, 0, 960, 520));
        let c = next_snap(Side::Left, &b, &MAIN, &mons);
        assert_eq!(c, Rect::new(0, 520, 960, 1040));
        let d = next_snap(Side::Left, &c, &MAIN, &mons);
        assert_eq!(d, a, "không có màn hình trái → quay lại nửa trái");
    }

    #[test]
    fn cycle_left_moves_to_left_monitor() {
        let mons = [MAIN, LEFT_MON];
        let bottom_left = Rect::new(0, 520, 960, 1040);
        let r = next_snap(Side::Left, &bottom_left, &MAIN, &mons);
        assert_eq!(r, Rect::new(-640, 0, 0, 984));
    }

    #[test]
    fn cycle_right_symmetric() {
        let mons = [MAIN];
        let win = Rect::new(10, 10, 500, 500);
        let a = next_snap(Side::Right, &win, &MAIN, &mons);
        assert_eq!(a, Rect::new(960, 0, 1920, 1040));
        let b = next_snap(Side::Right, &a, &MAIN, &mons);
        assert_eq!(b, Rect::new(960, 0, 1920, 520));
    }

    #[test]
    fn tolerance_accepts_small_offsets() {
        let mons = [MAIN];
        let almost_half = Rect::new(3, 0, 958, 1036);
        let r = next_snap(Side::Left, &almost_half, &MAIN, &mons);
        assert_eq!(r, Rect::new(0, 0, 960, 520));
    }

    #[test]
    fn covers_works() {
        assert!(Rect::new(-8, -8, 1928, 1088).covers(&Rect::new(0, 0, 1920, 1080)));
        assert!(!MAIN.covers(&Rect::new(0, 0, 1920, 1080)));
    }
}
