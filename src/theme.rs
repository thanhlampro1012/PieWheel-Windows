//! Bảng màu GitHub Dark Dimmed (đồng bộ với Dynamic-Island-Windows) + nhãn VI/EN.

use crate::context::AppKind;
use crate::geometry::Slot;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn hex(rgb: u32, a: f32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a,
        }
    }
    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
    /// Pha trộn tuyến tính giữa 2 màu (t = 0 → self, t = 1 → other).
    pub fn mix(self, other: Rgba, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
}

pub const BG: Rgba = Rgba::hex(0x22272e, 1.0);
pub const CARD: Rgba = Rgba::hex(0x2d333b, 1.0);
pub const BORDER: Rgba = Rgba::hex(0x444c56, 1.0);
pub const FG: Rgba = Rgba::hex(0xcdd9e5, 1.0);
pub const FG_MUTED: Rgba = Rgba::hex(0xadbac7, 1.0);
#[cfg(test)]
pub const ACCENT: Rgba = Rgba::hex(0x539bf5, 1.0);

/// Bảng màu nhấn — giống bảng chọn màu của Dynamic Island.
pub const ACCENT_PALETTE: [u32; 8] = [
    0x539bf5, 0x38bdf8, 0xa78bfa, 0xf472b6, 0x34d399, 0xfb923c, 0xfacc15, 0xcdd9e5,
];
const NO_USER: u32 = u32::MAX;

/// Màu accent đang dùng (0xRRGGBB) = màu người dùng chọn, nếu không thì màu của Island.
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0x539bf5);
/// Màu đọc từ Dynamic Island (mặc định #539bf5 nếu không có Island).
static ISLAND_RGB: AtomicU32 = AtomicU32::new(0x539bf5);
/// Màu người dùng chọn trong Studio (`NO_USER` = Tự động theo Island).
static USER_RGB: AtomicU32 = AtomicU32::new(NO_USER);

pub fn accent() -> Rgba {
    Rgba::hex(accent_rgb(), 1.0)
}

/// Màu đi theo chức năng, kể cả khi người dùng đổi vị trí cánh.
#[cfg(windows)]
pub fn slot_color(slot: Slot) -> Rgba {
    let rgb = match slot {
        Slot::Pin => 0xffc66d,
        Slot::SnapLens => 0x62e1ca,
        Slot::SnapLeft | Slot::SnapRight => 0x80baff,
        Slot::Smart => 0xff9e91,
        Slot::Island => 0x73def5,
        Slot::History => 0xc1a7ff,
        Slot::TextTools => 0xffa6ce,
    };
    Rgba::hex(rgb, 1.0)
}

/// Giữ màu nhấn tùy chọn đủ sáng cho chữ tối trên nút và đường viền trên nền tối.
#[cfg(windows)]
pub fn highlight() -> Rgba {
    let c = accent();
    let brightness = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if brightness < 0.62 {
        c.mix(
            Rgba::hex(0xffffff, 1.0),
            (0.62 - brightness) / (1.0 - brightness),
        )
    } else {
        c
    }
}

/// Nền cánh / chip đang chọn: accent pha tối với nền (accent mặc định → ≈ `#2f4a6e`).
static GLASS: AtomicU32 = AtomicU32::new(0);
pub fn set_glass(preset: &str) -> bool {
    let id = match preset {
        "liquid" => 1,
        "frosted" => 2,
        "smoked" => 3,
        "crystal" => 4,
        _ => 0,
    };
    GLASS.swap(id, Relaxed) != id
}
pub fn glass_enabled() -> bool {
    GLASS.load(Relaxed) != 0
}
pub fn wheel_glass() -> (Rgba, f32) {
    match GLASS.load(Relaxed) {
        1 => (Rgba::hex(0x213142, 0.93), 14.0),
        2 => (Rgba::hex(0x374554, 0.98), 13.0),
        3 => (Rgba::hex(0x20252b, 0.98), 9.0),
        4 => (Rgba::hex(0x263744, 0.91), 16.0),
        _ => (CARD, 12.0),
    }
}
pub fn accent_tint(a: f32) -> Rgba {
    BG.mix(accent(), 0.3).with_alpha(a)
}

pub fn accent_rgb() -> u32 {
    ACCENT_RGB.load(Relaxed)
}

/// Tính lại màu đang dùng; trả `true` nếu màu vừa đổi.
fn recompute() -> bool {
    let user = USER_RGB.load(Relaxed);
    let rgb = if user == NO_USER {
        ISLAND_RGB.load(Relaxed)
    } else {
        user
    };
    ACCENT_RGB.swap(rgb, Relaxed) != rgb
}

/// Màu đọc từ Dynamic Island (chỉ có tác dụng khi người dùng để "Tự động").
pub fn set_accent(rgb: u32) -> bool {
    ISLAND_RGB.store(rgb & 0xff_ffff, Relaxed);
    recompute()
}

/// Màu người dùng chọn; `None` = Tự động theo Island. Trả `true` nếu màu đang dùng vừa đổi.
pub fn set_user_accent(rgb: Option<u32>) -> bool {
    USER_RGB.store(rgb.map_or(NO_USER, |c| c & 0xff_ffff), Relaxed);
    recompute()
}

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Font chữ trên vòng tròn (đọc theo Dynamic Island nếu có).
#[derive(Clone, Debug, PartialEq)]
pub struct UiFont {
    pub family: String,
    /// Hệ số cỡ chữ, đã kẹp vào 0.85..1.2 để chữ không tràn cánh.
    pub scale: f32,
    /// Độ đậm chữ thường của Island (400..700); nhãn cánh dùng đậm hơn 100.
    pub weight: u16,
}

impl Default for UiFont {
    fn default() -> Self {
        Self {
            family: "Segoe UI Variable Text".into(),
            scale: 1.0,
            weight: 500,
        }
    }
}

impl UiFont {
    pub fn new(family: &str, scale: f32, weight: u16) -> Self {
        let family = family.trim();
        Self {
            family: if family.is_empty() || family.len() > 64 {
                Self::default().family
            } else {
                family.to_string()
            },
            scale: if scale.is_finite() {
                scale.clamp(0.85, 1.2)
            } else {
                1.0
            },
            weight: weight.clamp(400, 700),
        }
    }
    pub fn label_weight(&self) -> i32 {
        self.weight as i32 + 100
    }
    pub fn sub_weight(&self) -> i32 {
        self.weight as i32 - 100
    }
}

static UI_FONT: std::sync::Mutex<Option<UiFont>> = std::sync::Mutex::new(None);

pub fn ui_font() -> UiFont {
    UI_FONT
        .lock()
        .ok()
        .and_then(|f| f.clone())
        .unwrap_or_default()
}

/// Đổi font; trả `true` nếu khác font cũ.
pub fn set_ui_font(f: UiFont) -> bool {
    let Ok(mut cur) = UI_FONT.lock() else {
        return false;
    };
    let changed = cur.clone().unwrap_or_default() != f;
    *cur = Some(f);
    changed
}

/// `"#539bf5"` / `"539BF5"` → 0x539bf5.
pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6)
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
}
pub const DANGER: Rgba = Rgba::hex(0xe5534b, 1.0);

/// COLORREF (0x00BBGGRR) của màu accent, dùng cho viền DWM khi ghim cửa sổ.
#[cfg(test)]
pub const ACCENT_COLORREF: u32 = 0x00f59b53;

/// Glyph Segoe MDL2 Assets (có sẵn trên Windows 10 và 11).
pub fn slot_icon(slot: Slot) -> &'static str {
    match slot {
        #[cfg(windows)]
        Slot::Island => "\u{E721}",
        #[cfg(windows)]
        Slot::History => "\u{E81C}",
        Slot::Pin => "\u{E718}",
        Slot::SnapLens => "\u{E722}",
        Slot::SnapRight => "\u{E76C}",
        Slot::Smart => "\u{E945}",
        Slot::SnapLeft => "\u{E76B}",
        Slot::TextTools => "\u{E8D2}",
    }
}

pub const CANCEL_ICON: &str = "\u{E711}";

/// Icon cánh chính khi được thay bằng hành động riêng (theo loại: phím / URL / mở / chạy).
pub fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "keys" => "\u{E765}",
        "url" => "\u{E774}",
        "open" => "\u{E8B7}",
        _ => "\u{E756}",
    }
}

pub fn slot_label(slot: Slot, vi: bool) -> &'static str {
    match (slot, vi) {
        #[cfg(windows)]
        (Slot::Island, _) => "Island",
        #[cfg(windows)]
        (Slot::History, b) => {
            if b {
                "Lịch sử"
            } else {
                "History"
            }
        }
        (Slot::Pin, true) => "Ghim nổi",
        (Slot::Pin, false) => "Pin on top",
        (Slot::SnapLens, true) => "SnapLens",
        (Slot::SnapLens, false) => "SnapLens",
        (Slot::SnapRight, true) => "Nửa phải",
        (Slot::SnapRight, false) => "Snap right",
        (Slot::Smart, true) => "Thông minh",
        (Slot::Smart, false) => "Smart",
        (Slot::SnapLeft, true) => "Nửa trái",
        (Slot::SnapLeft, false) => "Snap left",
        (Slot::TextTools, true) => "Văn bản",
        (Slot::TextTools, false) => "Text tools",
    }
}

pub fn unpin_label(vi: bool) -> &'static str {
    if vi {
        "Bỏ ghim"
    } else {
        "Unpin"
    }
}

/// Nhãn cánh 6h theo loại app của cửa sổ đích.
pub fn smart_label(kind: AppKind, vi: bool) -> &'static str {
    match (kind, vi) {
        (AppKind::Explorer, true) => "Nộp bài",
        (AppKind::Explorer, false) => "Submit",
        (AppKind::Browser, _) => "Copy link",
        (AppKind::Code, _) => "Format code",
        (AppKind::Other, true) => "Kính lúp",
        (AppKind::Other, false) => "Magnifier",
    }
}

/// Icon cánh 6h theo loại app (Segoe MDL2 Assets).
pub fn smart_icon(kind: AppKind) -> &'static str {
    match kind {
        AppKind::Explorer => "\u{E898}",
        AppKind::Browser => "\u{E71B}",
        AppKind::Code => "\u{E943}",
        AppKind::Other => "\u{E71E}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_accent_wins_over_island() {
        set_accent(0x539bf5);
        set_user_accent(None);
        assert!(set_accent(0xff7b72), "Tự động → theo màu Island");
        assert_eq!(accent_rgb(), 0xff7b72);
        assert!(set_user_accent(Some(0x34d399)));
        assert!(
            !set_accent(0x123456),
            "đã chọn màu → Island đổi không ảnh hưởng"
        );
        assert_eq!(accent_rgb(), 0x34d399);
        assert!(set_user_accent(None));
        assert_eq!(
            accent_rgb(),
            0x123456,
            "về Tự động → lấy lại màu Island mới nhất"
        );
        set_accent(0x539bf5);
    }

    #[test]
    fn hex_parses() {
        let c = Rgba::hex(0x539bf5, 1.0);
        assert!((c.r - 0x53 as f32 / 255.0).abs() < 1e-6);
        assert!((c.b - 0xf5 as f32 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn colorref_matches_accent() {
        let r = ACCENT_COLORREF & 0xff;
        let g = (ACCENT_COLORREF >> 8) & 0xff;
        let b = (ACCENT_COLORREF >> 16) & 0xff;
        assert_eq!((r, g, b), (0x53, 0x9b, 0xf5));
    }

    #[test]
    fn mix_endpoints() {
        assert_eq!(parse_hex("#539bf5"), Some(0x539bf5));
        assert_eq!(parse_hex("FFAA00"), Some(0xffaa00));
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
        assert_eq!(BG.mix(ACCENT, 0.0), BG);
        assert_eq!(BG.mix(ACCENT, 1.0), ACCENT);
    }
}
