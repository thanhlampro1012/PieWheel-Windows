//! Thư viện hành động có sẵn để gắn vào chip vòng phụ (Studio → Profiles → "Chọn…").
//!
//! Chia theo nhóm nhu cầu để chọn nhanh; mỗi mục là 1 `CustomAction` dựng sẵn
//! (`keys` / `url` / `open` / `run`). Tên ≤ 14 ký tự cho vừa chip.
//! Lưu ý: `Win+L` không gửi được bằng `SendInput` → khóa máy dùng `rundll32`.

use crate::profiles::CustomAction;

/// (Tiếng Việt, English).
pub const CATS: [(&str, &str); 11] = [
    ("Cửa sổ", "Windows"),
    ("Hệ thống", "System"),
    ("Cài đặt Win", "Win settings"),
    ("Nhạc & âm", "Media"),
    ("Trình duyệt", "Browser"),
    ("Soạn thảo", "Editing"),
    ("Lập trình", "Coding"),
    ("File & thư mục", "Files"),
    ("Web", "Web"),
    ("Học tập", "Study"),
    ("Ứng dụng", "Apps"),
];

pub struct Preset {
    pub cat: usize,
    pub vi: &'static str,
    pub en: &'static str,
    pub kind: &'static str,
    pub value: &'static str,
    pub args: &'static str,
}

impl Preset {
    pub fn label(&self, vi: bool) -> &'static str {
        if vi {
            self.vi
        } else {
            self.en
        }
    }

    /// Chữ phụ hiện bên phải trong danh sách (tổ hợp phím / địa chỉ rút gọn).
    pub fn detail(&self) -> String {
        let v = self
            .value
            .trim_start_matches("https://")
            .trim_start_matches("www.");
        match self.args {
            "" => v.to_string(),
            a => format!("{v} {a}"),
        }
    }

    pub fn action(&self, vi: bool, slot: &str) -> CustomAction {
        CustomAction {
            label: self.label(vi).to_string(),
            slot: slot.to_string(),
            kind: self.kind.to_string(),
            value: self.value.to_string(),
            args: self.args.to_string(),
            main: false,
        }
    }
}

const fn p(
    cat: usize,
    vi: &'static str,
    en: &'static str,
    kind: &'static str,
    value: &'static str,
    args: &'static str,
) -> Preset {
    Preset {
        cat,
        vi,
        en,
        kind,
        value,
        args,
    }
}
const fn k(cat: usize, vi: &'static str, en: &'static str, keys: &'static str) -> Preset {
    p(cat, vi, en, "keys", keys, "")
}
const fn u(cat: usize, vi: &'static str, en: &'static str, url: &'static str) -> Preset {
    p(cat, vi, en, "url", url, "")
}
const fn o(cat: usize, vi: &'static str, en: &'static str, path: &'static str) -> Preset {
    p(cat, vi, en, "open", path, "")
}
const fn r(cat: usize, vi: &'static str, en: &'static str, exe: &'static str) -> Preset {
    p(cat, vi, en, "run", exe, "")
}

const WIN: usize = 0;
const SYS: usize = 1;
const SET: usize = 2;
const MEDIA: usize = 3;
const WEB_B: usize = 4;
const EDIT: usize = 5;
const CODE: usize = 6;
const FILES: usize = 7;
const WEB: usize = 8;
const STUDY: usize = 9;
const APPS: usize = 10;

pub static PRESETS: &[Preset] = &[
    // ── Cửa sổ ──
    k(WIN, "Task View", "Task View", "Win+Tab"),
    k(WIN, "Ra Desktop", "Show desktop", "Win+D"),
    k(WIN, "Thu nhỏ hết", "Minimize all", "Win+M"),
    k(WIN, "Đóng cửa sổ", "Close window", "Alt+F4"),
    k(WIN, "Đổi cửa sổ", "Switch window", "Alt+Tab"),
    k(WIN, "Phóng to", "Maximize", "Win+Up"),
    k(WIN, "Thu nhỏ", "Minimize", "Win+Down"),
    k(WIN, "Snap trái", "Snap left", "Win+Left"),
    k(WIN, "Snap phải", "Snap right", "Win+Right"),
    k(WIN, "Snap layouts", "Snap layouts", "Win+Z"),
    k(WIN, "Sang màn hình", "Next monitor", "Win+Shift+Right"),
    k(WIN, "Desktop mới", "New desktop", "Win+Ctrl+D"),
    k(WIN, "Desktop kế", "Next desktop", "Win+Ctrl+Right"),
    k(WIN, "Desktop trước", "Prev desktop", "Win+Ctrl+Left"),
    k(WIN, "Đóng desktop", "Close desktop", "Win+Ctrl+F4"),
    k(WIN, "Kính lúp +", "Magnifier +", "Win+Plus"),
    k(WIN, "Kính lúp -", "Magnifier -", "Win+Minus"),
    k(WIN, "Tắt kính lúp", "Magnifier off", "Win+Esc"),
    // ── Hệ thống ──
    p(
        SYS,
        "Khóa máy",
        "Lock PC",
        "run",
        "rundll32.exe",
        "user32.dll,LockWorkStation",
    ),
    r(SYS, "Task Manager", "Task Manager", "taskmgr.exe"),
    k(SYS, "Explorer", "Explorer", "Win+E"),
    k(SYS, "Hộp Run", "Run box", "Win+R"),
    k(SYS, "Tìm kiếm", "Search", "Win+S"),
    k(SYS, "Thông báo", "Notif. center", "Win+N"),
    k(SYS, "Quick Settings", "Quick Settings", "Win+A"),
    k(SYS, "Emoji", "Emoji", "Win+Period"),
    k(SYS, "Clipboard", "Clipboard", "Win+V"),
    k(SYS, "Chụp vùng", "Snip area", "Win+Shift+S"),
    k(SYS, "Chụp toàn màn", "Screenshot", "Win+PrtSc"),
    k(SYS, "Quay màn hình", "Record screen", "Win+Alt+R"),
    k(SYS, "Game Bar", "Game Bar", "Win+G"),
    k(SYS, "Máy chiếu", "Project", "Win+P"),
    k(SYS, "Gõ bằng giọng", "Voice typing", "Win+H"),
    k(SYS, "Menu Win+X", "Power menu", "Win+X"),
    r(SYS, "Bàn phím ảo", "On-screen kbd", "osk.exe"),
    r(SYS, "Control Panel", "Control Panel", "control.exe"),
    o(SYS, "Device Manager", "Device Manager", "devmgmt.msc"),
    r(SYS, "Dọn ổ đĩa", "Disk Cleanup", "cleanmgr.exe"),
    r(SYS, "Resource Mon.", "Resource Mon.", "resmon.exe"),
    o(SYS, "Thùng rác", "Recycle Bin", "shell:RecycleBinFolder"),
    // ── Cài đặt Windows ──
    k(SET, "Cài đặt", "Settings", "Win+I"),
    u(SET, "Wi-Fi", "Wi-Fi", "ms-settings:network-wifi"),
    u(SET, "Bluetooth", "Bluetooth", "ms-settings:bluetooth"),
    u(SET, "Mạng", "Network", "ms-settings:network-status"),
    u(SET, "VPN", "VPN", "ms-settings:network-vpn"),
    u(SET, "Âm thanh", "Sound", "ms-settings:sound"),
    u(
        SET,
        "Âm lượng app",
        "Volume mixer",
        "ms-settings:apps-volume",
    ),
    u(SET, "Màn hình", "Display", "ms-settings:display"),
    u(SET, "Ánh sáng đêm", "Night light", "ms-settings:nightlight"),
    u(SET, "Pin", "Battery", "ms-settings:batterysaver"),
    u(
        SET,
        "Windows Update",
        "Windows Update",
        "ms-settings:windowsupdate",
    ),
    u(SET, "Ứng dụng", "Apps", "ms-settings:appsfeatures"),
    u(
        SET,
        "App khởi động",
        "Startup apps",
        "ms-settings:startupapps",
    ),
    u(SET, "Lưu trữ", "Storage", "ms-settings:storagesense"),
    u(SET, "Màu & chế độ", "Colors", "ms-settings:colors"),
    u(
        SET,
        "Hình nền",
        "Background",
        "ms-settings:personalization-background",
    ),
    u(SET, "Ngôn ngữ", "Language", "ms-settings:regionlanguage"),
    u(SET, "Chuột", "Mouse", "ms-settings:mousetouchpad"),
    u(SET, "Máy in", "Printers", "ms-settings:printers"),
    u(
        SET,
        "Cài thông báo",
        "Notifications",
        "ms-settings:notifications",
    ),
    // ── Nhạc & âm lượng ──
    k(MEDIA, "Phát/Dừng", "Play/Pause", "PlayPause"),
    k(MEDIA, "Bài kế", "Next track", "MediaNext"),
    k(MEDIA, "Bài trước", "Prev track", "MediaPrev"),
    k(MEDIA, "Dừng phát", "Stop", "MediaStop"),
    k(MEDIA, "Tăng âm", "Volume up", "VolUp"),
    k(MEDIA, "Giảm âm", "Volume down", "VolDown"),
    k(MEDIA, "Tắt tiếng", "Mute", "VolMute"),
    u(MEDIA, "Spotify", "Spotify", "spotify:"),
    u(
        MEDIA,
        "YouTube Music",
        "YouTube Music",
        "https://music.youtube.com",
    ),
    u(MEDIA, "SoundCloud", "SoundCloud", "https://soundcloud.com"),
    // ── Trình duyệt ──
    k(WEB_B, "Tab mới", "New tab", "Ctrl+T"),
    k(WEB_B, "Mở lại tab", "Reopen tab", "Ctrl+Shift+T"),
    k(WEB_B, "Đóng tab", "Close tab", "Ctrl+W"),
    k(WEB_B, "Tab kế", "Next tab", "Ctrl+Tab"),
    k(WEB_B, "Tab trước", "Prev tab", "Ctrl+Shift+Tab"),
    k(WEB_B, "Cửa sổ mới", "New window", "Ctrl+N"),
    k(WEB_B, "Ẩn danh", "Incognito", "Ctrl+Shift+N"),
    k(WEB_B, "Lịch sử", "History", "Ctrl+H"),
    k(WEB_B, "Tải xuống", "Downloads", "Ctrl+J"),
    k(WEB_B, "Lưu dấu trang", "Bookmark", "Ctrl+D"),
    k(WEB_B, "Thanh địa chỉ", "Address bar", "Ctrl+L"),
    k(WEB_B, "Tải lại", "Reload", "F5"),
    k(WEB_B, "Tải lại sạch", "Hard reload", "Ctrl+F5"),
    k(WEB_B, "Tìm trên trang", "Find in page", "Ctrl+F"),
    k(WEB_B, "Zoom +", "Zoom in", "Ctrl+Plus"),
    k(WEB_B, "Zoom -", "Zoom out", "Ctrl+Minus"),
    k(WEB_B, "Zoom 100%", "Zoom 100%", "Ctrl+0"),
    k(WEB_B, "Quay lại", "Back", "Alt+Left"),
    k(WEB_B, "Tiến tới", "Forward", "Alt+Right"),
    k(WEB_B, "Toàn màn hình", "Fullscreen", "F11"),
    k(WEB_B, "DevTools", "DevTools", "F12"),
    k(WEB_B, "In trang", "Print page", "Ctrl+P"),
    // ── Soạn thảo (Word / Docs / hầu hết app) ──
    k(EDIT, "Lưu", "Save", "Ctrl+S"),
    k(EDIT, "Lưu thành", "Save as", "Ctrl+Shift+S"),
    k(EDIT, "Hoàn tác", "Undo", "Ctrl+Z"),
    k(EDIT, "Làm lại", "Redo", "Ctrl+Y"),
    k(EDIT, "Chọn tất cả", "Select all", "Ctrl+A"),
    k(EDIT, "Tìm & thay", "Replace", "Ctrl+H"),
    k(EDIT, "Dán thuần", "Paste plain", "Ctrl+Shift+V"),
    k(EDIT, "In", "Print", "Ctrl+P"),
    k(EDIT, "Đậm", "Bold", "Ctrl+B"),
    k(EDIT, "Nghiêng", "Italic", "Ctrl+I"),
    k(EDIT, "Gạch chân", "Underline", "Ctrl+U"),
    k(EDIT, "Căn trái", "Align left", "Ctrl+L"),
    k(EDIT, "Căn giữa", "Center", "Ctrl+E"),
    k(EDIT, "Căn phải", "Align right", "Ctrl+R"),
    k(EDIT, "Căn đều", "Justify", "Ctrl+J"),
    k(EDIT, "Chèn link", "Insert link", "Ctrl+K"),
    k(EDIT, "Chữ to hơn", "Bigger font", "Ctrl+Shift+Period"),
    k(EDIT, "Chữ nhỏ hơn", "Smaller font", "Ctrl+Shift+Comma"),
    k(EDIT, "Chỉ số trên", "Superscript", "Ctrl+Shift+Plus"),
    k(EDIT, "Chỉ số dưới", "Subscript", "Ctrl+Plus"),
    k(EDIT, "Xóa định dạng", "Clear format", "Ctrl+Space"),
    k(EDIT, "Ngắt trang", "Page break", "Ctrl+Enter"),
    k(EDIT, "Đếm từ (Word)", "Word count", "Ctrl+Shift+G"),
    // ── Lập trình (VS Code / Cursor) ──
    k(CODE, "Palette", "Cmd palette", "Ctrl+Shift+P"),
    k(CODE, "Mở nhanh file", "Quick open", "Ctrl+P"),
    k(CODE, "Terminal", "Terminal", "Ctrl+`"),
    k(CODE, "Format code", "Format code", "Shift+Alt+F"),
    k(CODE, "Comment", "Comment", "Ctrl+Slash"),
    k(CODE, "Đổi tên biến", "Rename symbol", "F2"),
    k(CODE, "Tới định nghĩa", "Go to def", "F12"),
    k(CODE, "Tới dòng", "Go to line", "Ctrl+G"),
    k(CODE, "Tìm toàn dự án", "Find in files", "Ctrl+Shift+F"),
    k(CODE, "Sidebar", "Sidebar", "Ctrl+B"),
    k(CODE, "Chia editor", "Split editor", "Ctrl+\\"),
    k(CODE, "Git", "Git", "Ctrl+Shift+G"),
    k(CODE, "Extensions", "Extensions", "Ctrl+Shift+X"),
    k(CODE, "Chạy debug", "Start debug", "F5"),
    k(CODE, "Dừng debug", "Stop debug", "Shift+F5"),
    k(CODE, "Nhân bản dòng", "Copy line", "Shift+Alt+Down"),
    k(CODE, "Dời dòng lên", "Move line up", "Alt+Up"),
    k(CODE, "Dời dòng xuống", "Move line down", "Alt+Down"),
    k(CODE, "Xóa dòng", "Delete line", "Ctrl+Shift+K"),
    k(CODE, "Gập code", "Fold", "Ctrl+Shift+["),
    k(CODE, "Mở gập code", "Unfold", "Ctrl+Shift+]"),
    k(CODE, "Xem Markdown", "MD preview", "Ctrl+Shift+V"),
    u(
        CODE,
        "Stack Overflow",
        "Stack Overflow",
        "https://stackoverflow.com",
    ),
    u(CODE, "MDN", "MDN", "https://developer.mozilla.org"),
    u(CODE, "Regex101", "Regex101", "https://regex101.com"),
    u(CODE, "Can I use", "Can I use", "https://caniuse.com"),
    // ── File & thư mục (Explorer) ──
    k(FILES, "Thư mục mới", "New folder", "Ctrl+Shift+N"),
    k(FILES, "Đổi tên", "Rename", "F2"),
    k(FILES, "Thuộc tính", "Properties", "Alt+Enter"),
    k(FILES, "Thư mục cha", "Up folder", "Alt+Up"),
    k(FILES, "Copy đường dẫn", "Copy path", "Ctrl+Shift+C"),
    k(FILES, "Xem trước", "Preview pane", "Alt+P"),
    k(FILES, "Khung chi tiết", "Details pane", "Alt+Shift+P"),
    o(FILES, "Downloads", "Downloads", "shell:Downloads"),
    o(FILES, "Tài liệu", "Documents", "shell:Personal"),
    o(FILES, "Desktop", "Desktop", "shell:Desktop"),
    o(FILES, "Ảnh", "Pictures", "shell:My Pictures"),
    o(FILES, "Video", "Videos", "shell:My Video"),
    o(FILES, "Nhạc", "Music", "shell:My Music"),
    o(FILES, "OneDrive", "OneDrive", "shell:OneDrive"),
    o(FILES, "This PC", "This PC", "shell:MyComputerFolder"),
    o(FILES, "AppData", "AppData", "shell:AppData"),
    o(FILES, "Startup", "Startup folder", "shell:Startup"),
    // ── Web ──
    u(WEB, "Google", "Google", "https://www.google.com"),
    u(WEB, "YouTube", "YouTube", "https://www.youtube.com"),
    u(WEB, "Gmail", "Gmail", "https://mail.google.com"),
    u(
        WEB,
        "Google Drive",
        "Google Drive",
        "https://drive.google.com",
    ),
    u(WEB, "Google Docs", "Google Docs", "https://docs.google.com"),
    u(
        WEB,
        "Google Sheets",
        "Google Sheets",
        "https://sheets.google.com",
    ),
    u(
        WEB,
        "Google Dịch",
        "Translate",
        "https://translate.google.com",
    ),
    u(WEB, "Google Maps", "Google Maps", "https://maps.google.com"),
    u(
        WEB,
        "Lịch Google",
        "Calendar",
        "https://calendar.google.com",
    ),
    u(WEB, "ChatGPT", "ChatGPT", "https://chatgpt.com"),
    u(WEB, "Claude", "Claude", "https://claude.ai"),
    u(WEB, "Gemini", "Gemini", "https://gemini.google.com"),
    u(WEB, "Facebook", "Facebook", "https://www.facebook.com"),
    u(WEB, "Messenger", "Messenger", "https://www.messenger.com"),
    u(WEB, "Zalo Web", "Zalo Web", "https://chat.zalo.me"),
    u(WEB, "Outlook", "Outlook", "https://outlook.live.com"),
    u(WEB, "Notion", "Notion", "https://www.notion.so"),
    u(WEB, "Canva", "Canva", "https://www.canva.com"),
    u(WEB, "GitHub", "GitHub", "https://github.com"),
    u(WEB, "Wikipedia", "Wikipedia", "https://www.wikipedia.org"),
    u(WEB, "Speedtest", "Speedtest", "https://www.speedtest.net"),
    // ── Học tập ──
    u(
        STUDY,
        "Classroom",
        "Classroom",
        "https://classroom.google.com",
    ),
    u(
        STUDY,
        "Google Meet",
        "Google Meet",
        "https://meet.google.com",
    ),
    u(STUDY, "Teams", "Teams", "https://teams.microsoft.com"),
    u(STUDY, "Quizlet", "Quizlet", "https://quizlet.com"),
    u(
        STUDY,
        "Wolfram Alpha",
        "Wolfram Alpha",
        "https://www.wolframalpha.com",
    ),
    u(
        STUDY,
        "Desmos",
        "Desmos",
        "https://www.desmos.com/calculator",
    ),
    u(
        STUDY,
        "GeoGebra",
        "GeoGebra",
        "https://www.geogebra.org/calculator",
    ),
    u(
        STUDY,
        "Google Scholar",
        "Google Scholar",
        "https://scholar.google.com",
    ),
    u(
        STUDY,
        "Từ điển Anh",
        "Dictionary",
        "https://dictionary.cambridge.org",
    ),
    u(STUDY, "Duolingo", "Duolingo", "https://www.duolingo.com"),
    u(STUDY, "Coursera", "Coursera", "https://www.coursera.org"),
    u(
        STUDY,
        "Khan Academy",
        "Khan Academy",
        "https://www.khanacademy.org",
    ),
    u(STUDY, "Overleaf", "Overleaf", "https://www.overleaf.com"),
    u(STUDY, "Hẹn giờ", "Timer", "ms-clock:"),
    // ── Ứng dụng ──
    r(APPS, "Notepad", "Notepad", "notepad.exe"),
    r(APPS, "Máy tính", "Calculator", "calc.exe"),
    r(APPS, "Paint", "Paint", "mspaint.exe"),
    r(APPS, "Terminal", "Terminal", "wt.exe"),
    r(APPS, "CMD", "CMD", "cmd.exe"),
    r(APPS, "PowerShell", "PowerShell", "powershell.exe"),
    r(APPS, "Snipping Tool", "Snipping Tool", "snippingtool.exe"),
    r(APPS, "Bảng ký tự", "Character Map", "charmap.exe"),
    o(APPS, "Word", "Word", "winword.exe"),
    o(APPS, "Excel", "Excel", "excel.exe"),
    o(APPS, "PowerPoint", "PowerPoint", "powerpnt.exe"),
    o(APPS, "Outlook (app)", "Outlook (app)", "outlook.exe"),
    u(APPS, "OneNote", "OneNote", "onenote:"),
    u(APPS, "Ảnh (Photos)", "Photos", "ms-photos:"),
    u(APPS, "Camera", "Camera", "microsoft.windows.camera:"),
    u(APPS, "Đồng hồ", "Clock", "ms-clock:"),
    u(APPS, "Store", "Store", "ms-windows-store:"),
];

/// Chuẩn hóa để tìm: thường + bỏ dấu ("Tìm" ~ "tim").
fn norm(s: &str) -> String {
    crate::textops::remove_accents(&s.to_lowercase())
}

/// Danh sách mục theo nhóm (`None` = tất cả) và từ khóa (tìm cả tên VI/EN lẫn giá trị).
pub fn filter(cat: Option<usize>, query: &str) -> Vec<usize> {
    let q = norm(query.trim());
    let words: Vec<&str> = q.split_whitespace().collect();
    PRESETS
        .iter()
        .enumerate()
        .filter(|(_, p)| cat.is_none_or(|c| p.cat == c))
        .filter(|(_, p)| {
            let hay = norm(&format!("{} {} {} {}", p.vi, p.en, p.value, CATS[p.cat].0));
            words.iter().all(|w| hay.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{self, Profile};

    #[test]
    fn all_presets_valid() {
        assert!(PRESETS.len() >= 190, "{}", PRESETS.len());
        for (i, p) in PRESETS.iter().enumerate() {
            for l in [p.vi, p.en] {
                assert!(!l.is_empty() && l.chars().count() <= 14, "{l}");
            }
            assert!(p.cat < CATS.len());
            let a = p.action(true, "6h");
            // Dùng chính bộ kiểm tra khi lưu của Studio.
            let prof = Profile {
                name: "x".into(),
                document_search: None,
                apps: vec![],
                actions: vec![a.clone()],
            };
            assert!(
                profiles::validate(&prof_list(prof), true).is_ok(),
                "#{i} {}",
                p.vi
            );
            // URL scheme không bị tự thêm https:// sai (ms-settings:, shell:…).
            if p.kind == "url" {
                assert!(profiles::has_scheme(p.value), "{}", p.value);
            }
            // Không trùng tên trong cùng nhóm.
            assert_eq!(
                PRESETS
                    .iter()
                    .filter(|q| q.cat == p.cat && q.vi == p.vi)
                    .count(),
                1,
                "{}",
                p.vi
            );
        }
        // Nhóm nào cũng có mục.
        for (c, (name, _)) in CATS.iter().enumerate() {
            assert!(PRESETS.iter().any(|p| p.cat == c), "{name}");
        }
    }

    fn prof_list(p: Profile) -> Vec<Profile> {
        vec![p]
    }

    #[test]
    fn search_ignores_accents_and_case() {
        let names = |v: Vec<usize>| v.iter().map(|i| PRESETS[*i].vi).collect::<Vec<_>>();
        assert!(names(filter(None, "khoa may")).contains(&"Khóa máy"));
        assert!(names(filter(None, "WIFI")).contains(&"Wi-Fi"));
        // Tìm theo tổ hợp phím.
        assert!(names(filter(None, "ctrl+shift+t")).contains(&"Mở lại tab"));
        // Nhiều từ = phải khớp hết.
        assert_eq!(names(filter(None, "tab mo lai")), vec!["Mở lại tab"]);
        // Lọc theo nhóm.
        let media = filter(Some(MEDIA), "");
        assert!(media.iter().all(|i| PRESETS[*i].cat == MEDIA));
        assert_eq!(filter(Some(MEDIA), "github"), Vec::<usize>::new());
        assert_eq!(filter(None, "").len(), PRESETS.len());
    }

    #[test]
    fn preset_to_action() {
        let i = filter(None, "khoa may")[0];
        let a = PRESETS[i].action(false, "12h");
        assert_eq!(a.label, "Lock PC");
        assert_eq!(a.slot, "12h");
        assert_eq!((a.kind.as_str(), a.value.as_str()), ("run", "rundll32.exe"));
        assert_eq!(a.args, "user32.dll,LockWorkStation");
        assert_eq!(
            PRESETS[i].detail(),
            "rundll32.exe user32.dll,LockWorkStation"
        );
    }
}
