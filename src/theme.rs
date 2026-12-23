//! Bảng màu và nhãn VI/EN.
//!
//! Trên Windows, PieWheel là một cái bánh đặt trong đĩa men: màu men do người dùng chọn
//! (hoặc theo Dynamic Island), mỗi miếng bánh có loại nhân riêng. Các cửa sổ khác dùng
//! men trắng ban ngày, men xanh đêm khi Windows ở chế độ tối.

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

#[cfg(any(test, not(windows)))]
pub const BG: Rgba = Rgba::hex(0x22272e, 1.0);
#[cfg(not(windows))]
pub const CARD: Rgba = Rgba::hex(0x2d333b, 1.0);
#[cfg(not(windows))]
pub const BORDER: Rgba = Rgba::hex(0x444c56, 1.0);
#[cfg(not(windows))]
pub const FG: Rgba = Rgba::hex(0xcdd9e5, 1.0);
#[cfg(not(windows))]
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

#[cfg(not(windows))]
pub fn accent() -> Rgba {
    Rgba::hex(accent_rgb(), 1.0)
}

/// Nhân của một miếng bánh: màu nhân và màu chữ viết trên nó (tương phản từ 4,5:1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filling {
    pub jam: Rgba,
    pub on: Rgba,
}

/// Nhân đi theo chức năng, kể cả khi người dùng đổi chỗ các miếng.
pub fn filling(slot: Slot) -> Filling {
    const CREAM: u32 = 0xfffaf0;
    const COCOA: u32 = 0x33200f;
    let (jam, on) = match slot {
        Slot::Pin => (0xb81f36, CREAM),       // anh đào
        Slot::SnapLens => (0xa5c63f, COCOA),  // chanh
        Slot::SnapRight => (0x3f4aa8, CREAM), // việt quất
        Slot::Smart => (0xf08a2b, COCOA),     // bí đỏ
        #[cfg(windows)]
        Slot::Island => (0x1c7a63, CREAM), // lá dứa
        #[cfg(windows)]
        Slot::History => (0x7a2f6d, CREAM), // mận
        Slot::SnapLeft => (0x3f4aa8, CREAM),  // việt quất
        Slot::TextTools => (0xfbd152, COCOA), // kem trứng
    };
    Filling {
        jam: Rgba::hex(jam, 1.0),
        on: Rgba::hex(on, 1.0),
    }
}

/// Miếng chưa dùng được lúc này: chỉ có đế bánh, chưa có nhân.
pub const PLAIN: Filling = Filling {
    jam: Rgba::hex(0xf0dcb4, 1.0),
    on: Rgba::hex(0x6f5130, 1.0),
};

/// Tỷ lệ tương phản WCAG giữa hai màu đặc.
#[cfg(windows)]
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let lum = |c: Rgba| {
        let f = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(windows)]
static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Đặt chế độ sáng / tối. Trả `true` nếu vừa đổi.
#[cfg(windows)]
pub fn set_dark(on: bool) -> bool {
    DARK.swap(on, Relaxed) != on
}

/// Đọc lại chế độ sáng / tối của ứng dụng trong Windows.
#[cfg(windows)]
pub fn sync_dark() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    if let Ok(v) = std::env::var("PIEWHEEL_DARK") {
        return set_dark(v == "1");
    }
    let mut light = 1u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut light as *mut u32).cast()),
            Some(&mut size),
        )
    };
    set_dark(read.is_ok() && light == 0)
}

#[cfg(windows)]
pub fn is_dark() -> bool {
    DARK.load(Relaxed)
}

#[cfg(windows)]
fn pick(light: u32, dark: u32) -> Rgba {
    Rgba::hex(if is_dark() { dark } else { light }, 1.0)
}

/// Mặt men: nền cửa sổ.
#[cfg(windows)]
pub fn paper() -> Rgba {
    pick(0xf4f7fb, 0x151e36)
}
/// Chỗ trũng / nổi trên mặt men: ô nhập, nút phụ.
#[cfg(windows)]
pub fn card() -> Rgba {
    pick(0xffffff, 0x202b49)
}
/// Nền khi trỏ chuột vào.
#[cfg(windows)]
pub fn hover() -> Rgba {
    pick(0xe3eaf5, 0x2d3a5f)
}
#[cfg(windows)]
pub fn line() -> Rgba {
    pick(0x8795ad, 0x6b7a9f)
}
#[cfg(windows)]
pub fn ink() -> Rgba {
    pick(0x14213d, 0xf3f6fc)
}
#[cfg(windows)]
pub fn muted() -> Rgba {
    pick(0x4d5b76, 0xb6c1d9)
}
#[cfg(windows)]
pub fn danger() -> Rgba {
    pick(0xb3202f, 0xff9d9d)
}

/// Màu men của đĩa, thanh tiêu đề và nút chính (chữ trắng luôn đọc rõ trên nó).
pub fn enamel() -> Rgba {
    #[cfg(windows)]
    use crate::appicon::enamel_rgb;
    #[cfg(not(windows))]
    use crate::mac::app::art::enamel_rgb;
    Rgba::hex(enamel_rgb(accent_rgb()), 1.0)
}
pub const ON_ENAMEL: Rgba = Rgba::hex(0xffffff, 1.0);

/// Màu men dùng cho chữ và viền trên mặt men của cửa sổ.
#[cfg(windows)]
pub fn enamel_ink() -> Rgba {
    let mut c = enamel();
    let white = Rgba::hex(0xffffff, 1.0);
    let mut i = 0;
    while contrast(c, card()) < 4.6 && is_dark() && i < 40 {
        c = c.mix(white, 0.06);
        i += 1;
    }
    c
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

/// Font đi kèm PieWheel (chữ thường và nhãn). Tiêu đề dùng [`DISPLAY_FONT`].
#[cfg(windows)]
pub const OWN_FONT: &str = "Signika";
#[cfg(not(windows))]
pub const OWN_FONT: &str = "Segoe UI Variable Text";
#[cfg(windows)]
pub const DISPLAY_FONT: &str = "Banh Display";

/// Font chữ trên bánh: font riêng của PieWheel, trừ khi người dùng đã chọn font khác ở
/// Dynamic Island.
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
            family: OWN_FONT.into(),
            scale: 1.0,
            weight: 500,
        }
    }
}

impl UiFont {
    pub fn new(family: &str, scale: f32, weight: u16) -> Self {
        let family = family.trim();
        Self {
            // Segoe UI là font mặc định của Island, tức là người dùng chưa chọn gì.
            family: if family.is_empty() || family.len() > 64 || family.starts_with("Segoe UI") {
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
#[cfg(not(windows))]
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

#[cfg(windows)]
pub const CLOSE_ICON: &str = "\u{E8BB}";
#[cfg(not(windows))]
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
        (Slot::Island, true) => "Tài liệu",
        #[cfg(windows)]
        (Slot::Island, false) => "Files",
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
        (Slot::SnapLens, true) => "Soi chữ",
        (Slot::SnapLens, false) => "Read text",
        (Slot::SnapRight, true) => "Nửa phải",
        (Slot::SnapRight, false) => "Snap right",
        (Slot::Smart, true) => "Theo app",
        (Slot::Smart, false) => "By app",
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
        (AppKind::Explorer, false) => "Hand in",
        (AppKind::Browser, true) => "Chép link",
        (AppKind::Browser, false) => "Copy link",
        (AppKind::Code, true) => "Sắp code",
        (AppKind::Code, false) => "Tidy code",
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

    /// Hai test cùng đổi màu dùng chung nên phải chạy lần lượt.
    static COLOURS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn user_accent_wins_over_island() {
        let _one = COLOURS.lock().unwrap_or_else(|e| e.into_inner());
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

    #[cfg(windows)]
    #[test]
    fn every_text_colour_is_readable() {
        let _one = COLOURS.lock().unwrap_or_else(|e| e.into_inner());
        for slot in Slot::ALL {
            let f = filling(slot);
            assert!(contrast(f.jam, f.on) >= 4.5, "{slot:?}");
        }
        assert!(contrast(PLAIN.jam, PLAIN.on) >= 4.5);
        let was = accent_rgb();
        for dark in [false, true] {
            set_dark(dark);
            for bg in [paper(), card(), hover()] {
                assert!(contrast(ink(), bg) >= 7.0);
                assert!(contrast(muted(), bg) >= 4.5, "{dark} {bg:?}");
            }
            assert!(contrast(danger(), paper()) >= 4.5);
            assert!(contrast(line(), card()) >= 3.0, "viền ô nhập {dark}");
            for rgb in ACCENT_PALETTE.into_iter().chain([0, 0xffffff, 0x123456]) {
                let e = Rgba::hex(crate::appicon::enamel_rgb(rgb), 1.0);
                assert!(contrast(e, ON_ENAMEL) >= 4.9, "{rgb:06x}");
                ACCENT_RGB.store(rgb, Relaxed);
                assert!(contrast(enamel_ink(), card()) >= 4.5, "{rgb:06x} {dark}");
            }
        }
        set_dark(false);
        ACCENT_RGB.store(was, Relaxed);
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
