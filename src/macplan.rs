//! Logic thuần của frontend macOS (không gọi API hệ điều hành → test được trên mọi OS).
//!
//! - Cánh / chip trên Mac (Mac không ghim được cửa sổ app khác, không có Explorer…
//!   nên một số cánh đổi nghĩa cho hợp với macOS).
//! - Bộ theo dõi con trỏ: cánh đang trỏ, giữ yên để bung vòng phụ, chip đang trỏ.
//! - Đổi phím (`Ctrl+Shift+T`) sang keycode + cờ của macOS.
//! - Đổi toạ độ Cocoa (gốc dưới-trái) ↔ Quartz (gốc trên-trái).

// Trên Windows module này chỉ build khi test.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::context::AppKind;
use crate::geometry::{self, Slot};
use crate::keys::*;
use crate::layout::{Place, Rect, Side};
use crate::textops::TextMode;

/// Hành động trên Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacAction {
    /// Phóng to cửa sổ đích (lấp vùng làm việc).
    Maximize,
    /// Thu nhỏ xuống Dock.
    Minimize,
    /// Chuyển cửa sổ sang màn hình kế tiếp.
    NextDisplay,
    /// Hất trái / phải: nửa → 1/4 trên → 1/4 dưới → màn hình kề.
    Snap(Side),
    Place(Place),
    /// Chụp 1 vùng → OCR + QR → copy chữ.
    Lens,
    /// Chụp 1 vùng → copy ảnh.
    LensImage,
    /// Xem lại kết quả SnapLens gần nhất.
    LensHistory,
    /// Finder: đổi tên file đang chọn theo mẫu nộp bài (MSSV_HoTen…).
    FinderSubmit,
    /// Nhật ký nộp bài (chọn 1 dòng → hiện file trong Finder).
    SubmitLog,
    FinderCopyPath,
    FinderTerminal,
    BrowserCopyLink,
    BrowserMdLink,
    CodeFormat,
    CodePalette,
    CodeTerminal,
    MissionControl,
    /// Ghi chú nhanh: hộp nhập → nối vào `ghi_chu.md` (thay chip Island trên Windows).
    QuickNote,
    /// Tắt / bật mic (input volume về 0 / mức cũ).
    MicToggle,
    Text(TextMode),
    /// Hành động riêng trong profile (chỉ số hàng).
    Custom(usize),
}

impl MacAction {
    /// Cần cửa sổ đích (app khác PieWheel đang ở trước).
    pub fn needs_window(self) -> bool {
        matches!(
            self,
            MacAction::Maximize
                | MacAction::Minimize
                | MacAction::NextDisplay
                | MacAction::Snap(_)
                | MacAction::Place(_)
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub label: String,
    pub action: MacAction,
}

fn chip(vi: bool, v: &str, e: &str, action: MacAction) -> Chip {
    Chip {
        label: if vi { v } else { e }.to_string(),
        action,
    }
}

/// Loại app theo bundle id của macOS.
pub fn classify_bundle(bundle: &str) -> AppKind {
    let b = bundle.to_ascii_lowercase();
    match b.as_str() {
        "com.apple.finder" => AppKind::Explorer,
        "com.apple.safari"
        | "com.google.chrome"
        | "com.microsoft.edgemac"
        | "com.brave.browser"
        | "org.mozilla.firefox"
        | "com.operasoftware.opera"
        | "com.vivaldi.vivaldi"
        | "company.thebrowser.browser"
        | "app.zen-browser.zen"
        | "com.coccoc.coccoc" => AppKind::Browser,
        "com.microsoft.vscode"
        | "com.microsoft.vscodeinsiders"
        | "com.vscodium"
        | "com.todesktop.230313mzl4w4u92"
        | "com.exafunction.windsurf" => AppKind::Code,
        _ => AppKind::Other,
    }
}

/// AppleScript lấy `URL \n tiêu đề` tab đang mở của trình duyệt (Firefox không hỗ trợ).
pub fn browser_script(bundle: &str) -> Option<String> {
    let b = bundle.to_ascii_lowercase();
    let app = match b.as_str() {
        "com.apple.safari" => {
            return Some(
                "tell application id \"com.apple.Safari\" to return (URL of front document) & \
                 linefeed & (name of front document)"
                    .into(),
            )
        }
        "com.google.chrome"
        | "com.microsoft.edgemac"
        | "com.brave.browser"
        | "com.vivaldi.vivaldi"
        | "com.operasoftware.opera"
        | "company.thebrowser.browser"
        | "com.coccoc.coccoc" => bundle,
        _ => return None,
    };
    Some(format!(
        "tell application id \"{app}\" to return (URL of active tab of front window) & \
         linefeed & (title of active tab of front window)"
    ))
}

/// `[tiêu đề](url)` — escape `[` `]` trong tiêu đề, `(` `)` trong url.
pub fn md_link(title: &str, url: &str) -> String {
    let t = title.trim().replace('[', "\\[").replace(']', "\\]");
    let u = url.trim().replace('(', "%28").replace(')', "%29");
    let t = if t.is_empty() { u.clone() } else { t };
    format!("[{t}]({u})")
}

/// Icon cánh (emoji / ký hiệu có sẵn trên mọi máy Mac).
pub fn slot_icon(slot: Slot, kind: AppKind) -> &'static str {
    match slot {
        #[cfg(windows)]
        Slot::Island | Slot::History => "🔍",
        Slot::Pin => "⤢",
        Slot::SnapLens => "🔍",
        Slot::SnapRight => "▶︎",
        Slot::SnapLeft => "◀︎",
        Slot::TextTools => "Aa",
        Slot::Smart => match kind {
            AppKind::Explorer => "📤",
            AppKind::Browser => "🔗",
            AppKind::Code => "{ }",
            AppKind::Other => "▦",
        },
    }
}

/// Icon cánh khi người dùng thay bằng hành động riêng.
pub fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "keys" => "⌨︎",
        "url" => "🌐",
        "open" => "📂",
        _ => "▶",
    }
}

/// Nhãn + hành động chính của cánh.
pub fn petal(
    slot: Slot,
    kind: AppKind,
    text_mode: TextMode,
    vi: bool,
) -> (&'static str, MacAction) {
    let t = |v: &'static str, e: &'static str| if vi { v } else { e };
    match slot {
        #[cfg(windows)]
        Slot::Island | Slot::History => ("SnapLens", MacAction::Lens),
        Slot::Pin => (t("Phóng to", "Maximize"), MacAction::Maximize),
        Slot::SnapLens => ("SnapLens", MacAction::Lens),
        Slot::SnapRight => (t("Nửa phải", "Snap right"), MacAction::Snap(Side::Right)),
        Slot::SnapLeft => (t("Nửa trái", "Snap left"), MacAction::Snap(Side::Left)),
        Slot::TextTools => (text_mode.label(vi), MacAction::Text(text_mode)),
        Slot::Smart => match kind {
            AppKind::Explorer => (t("Nộp bài", "Submit"), MacAction::FinderSubmit),
            AppKind::Browser => ("Copy link", MacAction::BrowserCopyLink),
            AppKind::Code => ("Format code", MacAction::CodeFormat),
            AppKind::Other => ("Mission Control", MacAction::MissionControl),
        },
    }
}

/// Dòng phụ dưới nhãn cánh.
pub fn sublabel(slot: Slot, _vi: bool) -> Option<&'static str> {
    match slot {
        Slot::SnapLens => Some("OCR · QR"),
        _ => None,
    }
}

/// Chip vòng phụ có sẵn của cánh.
pub fn chips(slot: Slot, kind: AppKind, vi: bool) -> Vec<Chip> {
    use MacAction::*;
    match slot {
        #[cfg(windows)]
        Slot::Island | Slot::History => vec![chip(vi, "Lịch sử", "History", LensHistory)],
        Slot::Pin => vec![
            chip(vi, "Giữa", "Center", Place(crate::layout::Place::Center)),
            chip(vi, "Màn hình kế", "Next display", NextDisplay),
            chip(vi, "Thu nhỏ", "Minimize", Minimize),
        ],
        Slot::SnapLens => vec![
            chip(vi, "Chụp ảnh", "Copy image", LensImage),
            chip(vi, "Lịch sử", "History", LensHistory),
        ],
        Slot::SnapLeft => vec![
            chip(
                vi,
                "1/3 trái",
                "Left 1/3",
                Place(crate::layout::Place::Third(Side::Left)),
            ),
            chip(
                vi,
                "2/3 trái",
                "Left 2/3",
                Place(crate::layout::Place::TwoThirds(Side::Left)),
            ),
            chip(vi, "Giữa", "Center", Place(crate::layout::Place::Center)),
            chip(vi, "Phóng to", "Maximize", Maximize),
        ],
        Slot::SnapRight => vec![
            chip(
                vi,
                "1/3 phải",
                "Right 1/3",
                Place(crate::layout::Place::Third(Side::Right)),
            ),
            chip(
                vi,
                "2/3 phải",
                "Right 2/3",
                Place(crate::layout::Place::TwoThirds(Side::Right)),
            ),
            chip(vi, "Giữa", "Center", Place(crate::layout::Place::Center)),
            chip(vi, "Thu nhỏ", "Minimize", Minimize),
        ],
        Slot::TextTools => TextMode::ALL
            .iter()
            .map(|m| Chip {
                label: m.label(vi).to_string(),
                action: Text(*m),
            })
            .collect(),
        Slot::Smart => match kind {
            AppKind::Explorer => vec![
                chip(vi, "Copy path", "Copy path", FinderCopyPath),
                chip(vi, "Terminal", "Terminal", FinderTerminal),
                chip(vi, "Nhật ký nộp", "Submit log", SubmitLog),
                chip(vi, "Ghi chú", "Note", QuickNote),
            ],
            AppKind::Browser => vec![
                chip(vi, "Link MD", "MD link", BrowserMdLink),
                chip(vi, "Ghi chú", "Note", QuickNote),
                chip(vi, "Mic", "Mic", MicToggle),
            ],
            AppKind::Code => vec![
                chip(vi, "Lệnh", "Commands", CodePalette),
                chip(vi, "Terminal", "Terminal", CodeTerminal),
                chip(vi, "Ghi chú", "Note", QuickNote),
            ],
            AppKind::Other => vec![
                chip(vi, "Ghi chú", "Note", QuickNote),
                chip(vi, "Mic", "Mic", MicToggle),
            ],
        },
    }
}

/// Tắt / bật mic: `current` = input volume hiện tại (0–100), `saved` = mức đã nhớ khi tắt.
/// Trả về (mức mới, mức cần nhớ). Đang bật → tắt và nhớ mức cũ; đang tắt → bật lại mức đã nhớ.
pub fn mic_toggle(current: u8, saved: Option<u8>) -> (u8, Option<u8>) {
    if current > 0 {
        (0, Some(current))
    } else {
        (saved.filter(|v| *v > 0).unwrap_or(75).min(100), None)
    }
}

/// Một dòng ghi chú nhanh (Markdown). Chữ rỗng → `None`. Nhiều dòng được thụt vào cùng mục.
pub fn note_entry(text: &str, t: crate::zipstore::DosTime) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let body = text.lines().collect::<Vec<_>>().join("\n  ");
    Some(format!(
        "- [{:04}-{:02}-{:02} {:02}:{:02}] {body}\n",
        t.year, t.month, t.day, t.hour, t.minute
    ))
}

// ---------------------------------------------------------------------------
// Theo dõi con trỏ
// ---------------------------------------------------------------------------

/// Trạng thái chọn của vòng tròn (đơn vị DIP / point, toạ độ y hướng xuống).
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    /// Cánh đang trỏ (`None` = tâm / Hủy).
    pub current: Option<Slot>,
    /// Cánh đang bung vòng phụ.
    pub sub_slot: Option<Slot>,
    /// Chip đang trỏ.
    pub sub_current: Option<usize>,
    /// Cánh đang giữ yên + thời điểm bắt đầu (ms). `u64::MAX` = không bung nữa.
    dwell: Option<(Slot, u64)>,
}

/// Kết quả mỗi lần cập nhật.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    Moved,
    /// Đủ thời gian giữ yên → nên bung vòng phụ của cánh này (gọi `open_sub` / `no_sub`).
    WantSub(Slot),
}

impl Tracker {
    /// `chip_count` = số chip của vòng phụ đang mở.
    pub fn update(&mut self, dx: f32, dy: f32, now_ms: u64, chip_count: usize) -> Track {
        let main = geometry::hit_test(dx, dy);
        let inside_ring = (dx * dx + dy * dy).sqrt() <= geometry::SUB_R_IN;
        if let Some(s) = self.sub_slot {
            let hit = geometry::sub_hit(dx, dy, s.angle(), chip_count);
            if hit.is_some() {
                self.current = Some(s);
                self.sub_current = hit;
                return Track::Moved;
            }
            self.sub_current = None;
            if main != Some(s) {
                self.sub_slot = None;
                self.dwell = main.map(|m| (m, now_ms));
            }
            self.current = main;
            return Track::Moved;
        }
        self.current = main;
        match (main, self.dwell) {
            (Some(c), Some((d, t))) if c == d => {
                if t != u64::MAX
                    && now_ms.saturating_sub(t) >= geometry::SUB_DWELL_MS
                    && inside_ring
                {
                    return Track::WantSub(c);
                }
            }
            (Some(c), _) => self.dwell = Some((c, now_ms)),
            (None, _) => self.dwell = None,
        }
        Track::Moved
    }

    pub fn open_sub(&mut self, slot: Slot) {
        self.sub_slot = Some(slot);
        self.sub_current = None;
    }

    /// Cánh không có chip → không thử bung lại tới khi đổi cánh.
    pub fn no_sub(&mut self, slot: Slot) {
        self.dwell = Some((slot, u64::MAX));
    }
}

// ---------------------------------------------------------------------------
// Phím
// ---------------------------------------------------------------------------

/// Cờ phím bổ trợ của `CGEventFlags`.
pub const FLAG_SHIFT: u64 = 0x0002_0000;
pub const FLAG_CONTROL: u64 = 0x0004_0000;
pub const FLAG_OPTION: u64 = 0x0008_0000;
pub const FLAG_COMMAND: u64 = 0x0010_0000;

/// Keycode macOS (`kVK_*`) của phím ảo kiểu Windows.
pub fn mac_keycode(vk: VIRTUAL_KEY) -> Option<u16> {
    const LETTERS: [u16; 26] = [
        0x00, 0x0B, 0x08, 0x02, 0x0E, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2E, 0x2D, 0x1F,
        0x23, 0x0C, 0x0F, 0x01, 0x11, 0x20, 0x09, 0x0D, 0x07, 0x10, 0x06,
    ];
    const DIGITS: [u16; 10] = [0x1D, 0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19];
    const FKEYS: [u16; 20] = [
        0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71,
        0x6A, 0x40, 0x4F, 0x50, 0x5A,
    ];
    let v = vk.0;
    if (b'A' as u16..=b'Z' as u16).contains(&v) {
        return Some(LETTERS[(v - b'A' as u16) as usize]);
    }
    if (b'0' as u16..=b'9' as u16).contains(&v) {
        return Some(DIGITS[(v - b'0' as u16) as usize]);
    }
    if (VK_F1.0..VK_F1.0 + 20).contains(&v) {
        return Some(FKEYS[(v - VK_F1.0) as usize]);
    }
    Some(match vk {
        VK_RETURN => 0x24,
        VK_TAB => 0x30,
        VK_SPACE => 0x31,
        VK_BACK => 0x33,
        VK_ESCAPE => 0x35,
        VK_DELETE => 0x75,
        VK_HOME => 0x73,
        VK_END => 0x77,
        VK_PRIOR => 0x74,
        VK_NEXT => 0x79,
        VK_LEFT => 0x7B,
        VK_RIGHT => 0x7C,
        VK_DOWN => 0x7D,
        VK_UP => 0x7E,
        VK_OEM_3 => 0x32,
        VK_OEM_PLUS => 0x18,
        VK_OEM_MINUS => 0x1B,
        VK_OEM_PERIOD => 0x2F,
        VK_OEM_COMMA => 0x2B,
        VK_OEM_2 => 0x2C,
        VK_OEM_5 => 0x2A,
        VK_OEM_1 => 0x29,
        VK_OEM_4 => 0x21,
        VK_OEM_6 => 0x1E,
        VK_OEM_7 => 0x27,
        VK_VOLUME_UP => 0x48,
        VK_VOLUME_DOWN => 0x49,
        VK_VOLUME_MUTE => 0x4A,
        _ => return None,
    })
}

/// Cờ `CGEventFlags` của các phím bổ trợ (`Win` = ⌘ Command trên Mac).
pub fn mac_flags(mods: &[VIRTUAL_KEY]) -> u64 {
    mods.iter().fold(0, |f, m| {
        f | match *m {
            VK_CONTROL => FLAG_CONTROL,
            VK_SHIFT => FLAG_SHIFT,
            VK_MENU => FLAG_OPTION,
            VK_LWIN => FLAG_COMMAND,
            _ => 0,
        }
    })
}

/// `"Ctrl+Shift+T"` → (keycode, cờ). Phím không có trên Mac → `None`.
pub fn mac_combo(s: &str) -> Option<(u16, u64)> {
    let (mods, key) = crate::profiles::parse_keys(s)?;
    Some((mac_keycode(key)?, mac_flags(&mods)))
}

/// Cờ của Carbon `RegisterEventHotKey` (cmdKey / shiftKey / optionKey / controlKey).
pub fn carbon_mods(flags: u64) -> u32 {
    let mut m = 0;
    if flags & FLAG_COMMAND != 0 {
        m |= 0x0100;
    }
    if flags & FLAG_SHIFT != 0 {
        m |= 0x0200;
    }
    if flags & FLAG_OPTION != 0 {
        m |= 0x0800;
    }
    if flags & FLAG_CONTROL != 0 {
        m |= 0x1000;
    }
    m
}

/// Phím kích hoạt cho chọn trong menu.
pub const HOTKEYS: [&str; 4] = ["Alt+Q", "Alt+Space", "Ctrl+Alt+Space", "Alt+`"];

/// Tên hiển thị kiểu Mac: `Alt+Q` → `⌥Q`.
pub fn hotkey_label(s: &str) -> String {
    s.split('+')
        .map(|p| match p.trim().to_ascii_lowercase().as_str() {
            "alt" | "option" | "opt" => "⌥".to_string(),
            "ctrl" | "control" => "⌃".to_string(),
            "shift" => "⇧".to_string(),
            "win" | "cmd" | "command" => "⌘".to_string(),
            "space" => "Space".to_string(),
            k => k.to_uppercase(),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Toạ độ
// ---------------------------------------------------------------------------

/// Rect Cocoa (x, y dưới-trái, w, h) → `Rect` Quartz (gốc trên-trái màn hình chính).
pub fn cocoa_to_quartz(x: f64, y: f64, w: f64, h: f64, main_h: f64) -> Rect {
    let top = main_h - (y + h);
    Rect::new(
        x.round() as i32,
        top.round() as i32,
        (x + w).round() as i32,
        (top + h).round() as i32,
    )
}

/// Màn hình (vùng làm việc) chứa điểm giữa của `frame`; không có → màn hình đầu.
pub fn screen_of(frame: &Rect, screens: &[Rect]) -> Option<Rect> {
    let cx = (frame.left + frame.right) / 2;
    let cy = (frame.top + frame.bottom) / 2;
    screens
        .iter()
        .find(|s| cx >= s.left && cx < s.right && cy >= s.top && cy < s.bottom)
        .or_else(|| screens.first())
        .copied()
}

/// Giữ nguyên kích thước + vị trí tương đối khi chuyển sang màn hình `to`.
pub fn move_to_screen(frame: &Rect, from: &Rect, to: &Rect) -> Rect {
    let w = frame.width().min(to.width());
    let h = frame.height().min(to.height());
    let rx = (frame.left - from.left) as f64 / from.width().max(1) as f64;
    let ry = (frame.top - from.top) as f64 / from.height().max(1) as f64;
    let l = (to.left + (rx * to.width() as f64) as i32).min(to.right - w);
    let t = (to.top + (ry * to.height() as f64) as i32).min(to.bottom - h);
    Rect::new(l, t, l + w, t + h)
}

/// Màn hình kế tiếp (vòng tròn) sau `cur` trong danh sách.
pub fn next_screen(cur: &Rect, screens: &[Rect]) -> Option<Rect> {
    if screens.len() < 2 {
        return None;
    }
    let i = screens.iter().position(|s| s == cur).unwrap_or(0);
    Some(screens[(i + 1) % screens.len()])
}

// ---------------------------------------------------------------------------
// Cập nhật
// ---------------------------------------------------------------------------

/// `"v2.10.0"` → (2, 10, 0). Phần không phải số bị bỏ (`"2.5.0-ci"` → (2, 5, 0)).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let mut it = s.split(['.', '-', '+']).map(|p| p.parse::<u32>());
    Some((
        it.next()?.ok()?,
        it.next()?.ok()?,
        it.next().and_then(|x| x.ok()).unwrap_or(0),
    ))
}

/// Bản `latest` trên GitHub có mới hơn bản đang chạy không.
pub fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse_version(latest), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// Tên bản mới trong JSON `releases/latest` của GitHub (`tag_name`).
pub fn latest_tag(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("tag_name")?.as_str().map(str::to_string)
}

/// File `.zip` bản macOS trong JSON release: (url, kích thước, sha256 hex).
pub fn mac_asset(json: &str) -> Option<(String, u64, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("assets")?.as_array()?.iter().find_map(|a| {
        let name = a.get("name")?.as_str()?.to_ascii_lowercase();
        if !(name.contains("macos") && name.ends_with(".zip")) {
            return None;
        }
        let url = a.get("browser_download_url")?.as_str()?.to_string();
        let size = a.get("size")?.as_u64()?;
        let sha = a
            .get("digest")?
            .as_str()?
            .strip_prefix("sha256:")?
            .to_ascii_lowercase();
        let repo = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/");
        (sha.len() == 64 && crate::is_release_url(&url, repo)).then_some((url, size, sha))
    })
}

/// Chu kỳ kiểm tra bản mới tự động (24 giờ).
pub const UPDATE_INTERVAL_SECS: u64 = 24 * 60 * 60;

/// Đã đến hạn kiểm tra bản mới chưa (chống gọi API mỗi lần mở lại app trong ngày).
pub fn update_due(enabled: bool, last_check: u64, now: u64) -> bool {
    enabled && now.saturating_sub(last_check) >= UPDATE_INTERVAL_SECS
}

/// Tách chuỗi tham số kiểu POSIX (tôn trọng `'...'`, `"..."`, `\`) rồi thay `{text}` / `{file}`
/// trực tiếp trong từng phần tử `Vec<String>` — không bao giờ chạy qua `/bin/sh -c`.
pub fn split_posix_args(template: &str, text: &str, file: &str) -> Vec<String> {
    let mut raw_tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    if let Some(&next) = chars.peek() {
                        if matches!(next, '"' | '\\') {
                            cur.push(chars.next().unwrap());
                        } else {
                            cur.push(c);
                        }
                    } else {
                        cur.push(c);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    in_token = true;
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        raw_tokens.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                _ => {
                    in_token = true;
                    cur.push(c);
                }
            },
            Some(_) => unreachable!(),
        }
    }
    if in_token {
        raw_tokens.push(cur);
    }
    raw_tokens
        .into_iter()
        .map(|tok| replace_once_placeholders(&tok, text, file))
        .collect()
}

/// Thay `{text}` và `{file}` trong một lượt (giá trị chèn vào không bị thay lần 2).
fn replace_once_placeholders(s: &str, text: &str, file: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let next = [("{text}", text), ("{file}", file)]
            .into_iter()
            .filter_map(|(k, v)| rest.find(k).map(|i| (i, k, v)))
            .min_by_key(|(i, _, _)| *i);
        let Some((i, k, v)) = next else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..i]);
        out.push_str(v);
        rest = &rest[i + k.len()..];
    }
}

/// Thư mục `.app` chứa file chạy (`…/PieWheel.app/Contents/MacOS/piewheel` → `…/PieWheel.app`).
pub fn bundle_of(exe: &str) -> Option<&str> {
    exe.find(".app/Contents/MacOS/").map(|i| &exe[..i + 4])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundles_classify() {
        assert_eq!(classify_bundle("com.apple.finder"), AppKind::Explorer);
        assert_eq!(classify_bundle("com.google.Chrome"), AppKind::Browser);
        assert_eq!(classify_bundle("com.microsoft.VSCode"), AppKind::Code);
        assert_eq!(classify_bundle("com.apple.TextEdit"), AppKind::Other);
        assert!(browser_script("com.apple.Safari")
            .unwrap()
            .contains("front document"));
        assert!(browser_script("com.google.Chrome")
            .unwrap()
            .contains("active tab"));
        assert_eq!(browser_script("org.mozilla.firefox"), None);
    }

    #[test]
    fn md_link_escapes() {
        assert_eq!(
            md_link("A [b]", "https://x.y/(z)"),
            "[A \\[b\\]](https://x.y/%28z%29)"
        );
        assert_eq!(md_link(" ", "https://a"), "[https://a](https://a)");
    }

    #[test]
    fn every_petal_has_label_and_chips_fit() {
        for kind in [
            AppKind::Explorer,
            AppKind::Browser,
            AppKind::Code,
            AppKind::Other,
        ] {
            for slot in Slot::ALL {
                for vi in [true, false] {
                    let (label, _) = petal(slot, kind, TextMode::PlainPaste, vi);
                    assert!(!label.is_empty());
                    assert!(label.chars().count() <= 16, "{label}");
                    let c = chips(slot, kind, vi);
                    assert!(c.len() <= 6);
                    for ch in &c {
                        assert!(ch.label.chars().count() <= 14, "{}", ch.label);
                    }
                    // Chip không trùng hành động chính.
                    let (_, main) = petal(slot, kind, TextMode::FormatJson, vi);
                    assert!(c
                        .iter()
                        .all(|x| x.action != main || slot == Slot::TextTools));
                }
            }
        }
        assert!(MacAction::Snap(Side::Left).needs_window());
        assert!(!MacAction::Lens.needs_window());
    }

    #[test]
    fn tracker_opens_sub_after_dwell_and_picks_chip() {
        let mut t = Tracker::default();
        // Trỏ lên 12h, chưa đủ thời gian.
        assert_eq!(t.update(0.0, -90.0, 0, 0), Track::Moved);
        assert_eq!(t.current, Some(Slot::Pin));
        assert_eq!(t.update(0.0, -90.0, 100, 0), Track::Moved);
        assert_eq!(t.update(0.0, -90.0, 300, 0), Track::WantSub(Slot::Pin));
        t.open_sub(Slot::Pin);
        // Ra vòng chip giữa → chip 1 / 3.
        t.update(0.0, -geometry::SUB_R, 320, 3);
        assert_eq!(t.sub_current, Some(1));
        assert_eq!(t.current, Some(Slot::Pin));
        // Sang cánh 6h → đóng vòng phụ.
        let (x, y) = geometry::polar(0.0, 0.0, 90.0, Slot::Smart.angle());
        t.update(x, y, 400, 3);
        assert_eq!(t.sub_slot, None);
        assert_eq!(t.current, Some(Slot::Smart));
        // Cánh không có chip → không hỏi lại.
        assert_eq!(t.update(x, y, 700, 0), Track::WantSub(Slot::Smart));
        t.no_sub(Slot::Smart);
        assert_eq!(t.update(x, y, 5000, 0), Track::Moved);
        // Về tâm.
        t.update(0.0, 5.0, 5100, 0);
        assert_eq!(t.current, None);
    }

    #[test]
    fn keys_map_to_mac() {
        assert_eq!(
            mac_combo("Ctrl+Shift+T"),
            Some((0x11, FLAG_CONTROL | FLAG_SHIFT))
        );
        assert_eq!(mac_combo("Win+Space"), Some((0x31, FLAG_COMMAND)));
        assert_eq!(mac_combo("Cmd+C"), Some((0x08, FLAG_COMMAND)));
        assert_eq!(mac_combo("Option+F12"), Some((0x6F, FLAG_OPTION)));
        assert_eq!(mac_combo("Alt+`"), Some((0x32, FLAG_OPTION)));
        assert_eq!(mac_combo("Ctrl+1"), Some((0x12, FLAG_CONTROL)));
        assert_eq!(mac_combo("PrtSc"), None);
        assert_eq!(carbon_mods(FLAG_OPTION), 0x0800);
        assert_eq!(carbon_mods(FLAG_COMMAND | FLAG_CONTROL), 0x1100);
        for h in HOTKEYS {
            assert!(mac_combo(h).is_some(), "{h}");
        }
        assert_eq!(hotkey_label("Ctrl+Alt+Space"), "⌃⌥Space");
        assert_eq!(hotkey_label("Alt+Q"), "⌥Q");
    }

    #[test]
    fn versions_compare() {
        assert!(is_newer("v2.10.0", "2.9.9"));
        assert!(is_newer("v3.0", "2.99.1"));
        assert!(!is_newer("v2.5.0", "2.5.0"));
        assert!(!is_newer("v2.4.9", "2.5.0"));
        assert!(!is_newer("garbage", "2.5.0"));
        assert_eq!(parse_version("2.5.0-ci"), Some((2, 5, 0)));
        assert_eq!(
            latest_tag(r#"{"tag_name":"v2.6.0","name":"x"}"#).as_deref(),
            Some("v2.6.0")
        );
        assert_eq!(latest_tag("{}"), None);
    }

    #[test]
    fn mic_and_note() {
        assert_eq!(mic_toggle(60, None), (0, Some(60)));
        assert_eq!(mic_toggle(0, Some(60)), (60, None));
        assert_eq!(mic_toggle(0, None), (75, None));
        assert_eq!(mic_toggle(0, Some(0)), (75, None));
        let t = crate::zipstore::DosTime {
            year: 2026,
            month: 12,
            day: 11,
            hour: 9,
            minute: 5,
            second: 0,
        };
        assert_eq!(note_entry("  ", t), None);
        assert_eq!(
            note_entry(" Ôn DSA\nchương 3 ", t).as_deref(),
            Some("- [2026-12-11 09:05] Ôn DSA\n  chương 3\n")
        );
        // Cánh 6h của mọi loại app đều có chip Ghi chú.
        for k in [
            AppKind::Explorer,
            AppKind::Browser,
            AppKind::Code,
            AppKind::Other,
        ] {
            assert!(chips(Slot::Smart, k, true)
                .iter()
                .any(|c| c.action == MacAction::QuickNote));
        }
    }

    #[test]
    fn mac_asset_and_bundle() {
        let j = r#"{"tag_name":"v2.6.0","assets":[
          {"name":"PieWheel-Windows-v2.6.0-x64.exe","size":1,"browser_download_url":"https://x/w.exe","digest":"sha256:aa"},
          {"name":"PieWheel-macOS-v2.6.0-universal.zip","size":714696,
           "browser_download_url":"https://github.com/thanhlampro1012/PieWheel-Windows/releases/download/v2.6.0/m.zip",
           "digest":"sha256:C86E4952EFE548C3C032D235AE86749041F011248CB52D7BC2E37E9B333E4AA8"}]}"#;
        let (url, size, sha) = mac_asset(j).unwrap();
        for bad in [
            "http://github.com",
            "https://example.com",
            "https://github.com/other",
            "https://user@github.com",
            "https://github.com:443",
        ] {
            assert!(
                mac_asset(&j.replace("https://github.com", bad)).is_none(),
                "{bad}"
            );
        }
        assert!(url.ends_with("m.zip"));
        assert_eq!(size, 714696);
        assert_eq!(&sha[..6], "c86e49");
        // Thiếu digest → không cập nhật mù.
        assert_eq!(
            mac_asset(
                r#"{"assets":[{"name":"PieWheel-macOS.zip","size":1,"browser_download_url":"https://a"}]}"#
            ),
            None
        );
        assert_eq!(
            bundle_of("/Applications/PieWheel.app/Contents/MacOS/piewheel"),
            Some("/Applications/PieWheel.app")
        );
        assert_eq!(bundle_of("/usr/local/bin/piewheel"), None);
    }

    #[test]
    fn coordinates_and_screens() {
        // Màn hình chính 1440×900, vùng làm việc bỏ menu bar 25 px.
        let work = cocoa_to_quartz(0.0, 0.0, 1440.0, 875.0, 900.0);
        assert_eq!(work, Rect::new(0, 25, 1440, 900));
        // Màn hình phụ bên phải, cao hơn.
        let ext = cocoa_to_quartz(1440.0, -180.0, 1920.0, 1080.0, 900.0);
        assert_eq!(ext, Rect::new(1440, 0, 3360, 1080));
        let screens = [work, ext];
        let win = Rect::new(100, 100, 700, 500);
        assert_eq!(screen_of(&win, &screens), Some(work));
        assert_eq!(next_screen(&work, &screens), Some(ext));
        assert_eq!(next_screen(&work, &screens[..1]), None);
        let moved = move_to_screen(&win, &work, &ext);
        assert_eq!((moved.width(), moved.height()), (600, 400));
        assert!(moved.left >= ext.left && moved.right <= ext.right);
        // Cửa sổ to hơn màn hình đích → co lại vừa.
        let big = Rect::new(0, 25, 1440, 900);
        let small = Rect::new(0, 0, 800, 600);
        let m = move_to_screen(&big, &work, &small);
        assert!(m.width() <= 800 && m.height() <= 600);
    }

    #[test]
    fn posix_args_split_safely_without_shell() {
        assert_eq!(
            split_posix_args(
                r#"-c "hello world" {text} --file={file}"#,
                "$(rm -rf /); echo hi",
                "/Users/a/My File.pdf"
            ),
            vec![
                "-c",
                "hello world",
                "$(rm -rf /); echo hi",
                "--file=/Users/a/My File.pdf",
            ]
        );
        // Không thay đệ quy {file} nằm trong {text}.
        assert_eq!(
            split_posix_args("{text} '{file}'", "{file}", "F"),
            vec!["{file}", "F"]
        );
        assert!(split_posix_args("   ", "a", "b").is_empty());
    }

    #[test]
    fn mac_update_throttle() {
        assert!(update_due(true, 0, 100_000));
        assert!(!update_due(true, 100_000, 100_000 + 3600));
        assert!(update_due(true, 100_000, 100_000 + UPDATE_INTERVAL_SECS));
        assert!(!update_due(false, 0, 100_000));
    }
}
