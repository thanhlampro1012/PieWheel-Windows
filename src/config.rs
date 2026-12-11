//! Cấu hình người dùng, lưu tại `%APPDATA%\PieWheel\config.json`.
//! Pattern ghi file an toàn (ghi file tạm rồi rename) lấy từ Dynamic-Island-Windows.

use crate::submit::SubmitMode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    /// Ngôn ngữ giao diện: "vi" | "en".
    pub language: String,
    /// Kích hoạt mặc định: giữ `CapsLock` (bấm nhanh vẫn bật/tắt chữ HOA).
    pub trigger_caps_lock: bool,
    /// (Tùy chọn) Kích hoạt bằng giữ `Alt + Chuột phải`.
    pub right_flick: bool,
    pub wheel_order: [usize; 8],
    pub trigger_alt_right_click: bool,
    /// (Tùy chọn) Kích hoạt bằng giữ `Alt + Q`.
    pub trigger_alt_q: bool,
    /// Bỏ qua kích hoạt khi app đang chạy toàn màn hình (game/phim).
    pub fullscreen_guard: bool,
    /// Bước chỉnh độ mờ cửa sổ mỗi nấc cuộn (%).
    pub opacity_step: u8,
    /// Độ mờ tối thiểu cho phép (%).
    pub opacity_min: u8,
    /// Mã số sinh viên.
    pub mssv: String,
    /// Họ tên (có dấu cũng được, `{HoTen}` sẽ tự bỏ dấu và viết liền).
    pub ho_ten: String,
    /// Mẫu tên nộp bài: `{MSSV}`, `{HoTen}`, `{HoTenCoDau}`.
    pub submit_template: String,
    /// "rename" = đổi tên trực tiếp + cất bản cũ vào `_DaNop/`; "copy" = tạo bản sao vào `NopBai/`.
    pub submit_mode: SubmitMode,
    /// Chế độ Text Tools đang chọn (0 Dán thuần, 1 HOA/thường, 2 Bỏ dấu, 3 Format JSON).
    pub text_mode: usize,
    /// Gửi thông báo lên Dynamic Island (nếu đang chạy) thay cho balloon khay hệ thống.
    pub island_hud: bool,
    /// Mẫu tên riêng theo thư mục môn học: `{"D:\Hoc\DSA": "{MSSV}_Lab{N}"}`.
    pub folder_templates: BTreeMap<String, String>,
    /// Chặn nộp nếu tổng dung lượng vượt (MB). 0 = không giới hạn.
    pub submit_max_mb: u32,
    /// Smart Profiles (Học tập / Lập trình / Thiết kế + tự định nghĩa).
    pub profiles: Vec<crate::profiles::Profile>,
    /// Profile đang chọn khi app đích không khớp profile nào.
    pub active_profile: usize,
    /// Kiểm tra bản mới trên GitHub Releases (tối đa 1 lần/ngày, chỉ đọc số phiên bản).
    pub check_updates: bool,
    /// Lần kiểm tra gần nhất (giây Unix).
    pub update_checked_at: u64,
    /// Phiên bản đã báo cho người dùng (không báo lại cùng 1 bản).
    pub update_notified: String,
    /// Hỏi "Cài vào máy?" khi chạy bản portable (chọn No → không hỏi lại).
    pub ask_install: bool,
    /// Màu nhấn "#rrggbb" chọn trong Studio; rỗng = Tự động theo Dynamic Island.
    pub accent_color: String,
    /// (macOS) Phím giữ để mở vòng tròn, vd "Alt+Q" (= ⌥Q).
    pub mac_hotkey: String,
    /// (macOS) Ẩn icon thanh menu (mặc định bật, RAM nghỉ ~1,6 MB). Mở lại PieWheel.app → Cài đặt.
    pub mac_hide_icon: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "vi".to_string(),
            trigger_caps_lock: true,
            right_flick: false,
            wheel_order: std::array::from_fn(|i| i),
            trigger_alt_right_click: false,
            trigger_alt_q: false,
            fullscreen_guard: true,
            opacity_step: 10,
            opacity_min: 30,
            mssv: String::new(),
            ho_ten: String::new(),
            submit_template: "{MSSV}_{HoTen}".to_string(),
            submit_mode: SubmitMode::Rename,
            text_mode: 0,
            island_hud: true,
            folder_templates: BTreeMap::new(),
            submit_max_mb: 20,
            profiles: crate::profiles::defaults(),
            active_profile: 0,
            check_updates: true,
            update_checked_at: 0,
            update_notified: String::new(),
            ask_install: true,
            accent_color: String::new(),
            mac_hotkey: "Alt+Q".to_string(),
            // macOS: mặc định ẩn icon → khi nghỉ chỉ còn helper ~1,6 MB (icon tốn ~3 MB của AppKit).
            mac_hide_icon: true,
        }
    }
}

impl AppConfig {
    pub fn is_vi(&self) -> bool {
        self.language != "en"
    }
}

/// Windows: `%APPDATA%\PieWheel`. macOS: `~/Library/Application Support/PieWheel`.
/// Biến `PIEWHEEL_DATA` (nếu có) ghi đè — dùng cho test / soak.
pub fn app_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("PIEWHEEL_DATA") {
        return PathBuf::from(d);
    }
    #[cfg(windows)]
    let base = std::env::var("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    base.unwrap_or_else(|_| PathBuf::from(".")).join("PieWheel")
}

pub fn config_file_path() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| app_data_dir().join("config.json"))
}

/// Parse cấu hình từ chuỗi JSON; thiếu trường nào dùng mặc định trường đó.
pub fn parse_config(json: &str) -> Option<AppConfig> {
    let mut cfg = serde_json::from_str::<AppConfig>(json).ok()?;
    let mut sorted = cfg.wheel_order;
    sorted.sort_unstable();
    let identity = std::array::from_fn(|i| i);
    if sorted != identity {
        cfg.wheel_order = identity;
    }
    Some(cfg)
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    if let Ok(meta) = fs::metadata(path) {
        // Chặn file hỏng/quá lớn (tối đa 256 KB).
        if meta.len() <= 262_144 {
            if let Some(cfg) = fs::read_to_string(path).ok().and_then(|s| parse_config(&s)) {
                return cfg;
            }
        }
    }
    let default = AppConfig::default();
    let _ = save_config(&default);
    default
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_saved_wheel_layout() {
        let cfg = parse_config(r#"{"wheel_order":[4,1,2,3,0,5,6,7]}"#).unwrap();
        assert_eq!(cfg.wheel_order[0], 4);
        let bad = parse_config(r#"{"wheel_order":[4,1,2,3,4,5,6,99]}"#).unwrap();
        assert_eq!(bad.wheel_order, AppConfig::default().wheel_order);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let cfg = parse_config(r#"{"language":"en"}"#).unwrap();
        assert_eq!(cfg.language, "en");
        assert!(cfg.trigger_caps_lock);
        assert!(!cfg.trigger_alt_right_click);
        assert_eq!(cfg.opacity_min, 30);
        assert!(!cfg.is_vi());
        assert_eq!(cfg.submit_mode, SubmitMode::Rename);
        assert_eq!(cfg.submit_template, "{MSSV}_{HoTen}");
        assert!(cfg.island_hud);
        assert_eq!(cfg.submit_max_mb, 20);
        assert!(cfg.folder_templates.is_empty());
        assert_eq!(cfg.profiles.len(), 3);
    }

    #[test]
    fn submit_mode_parses() {
        let cfg = parse_config(r#"{"submit_mode":"copy","mssv":"22"}"#).unwrap();
        assert_eq!(cfg.submit_mode, SubmitMode::Copy);
        assert_eq!(cfg.mssv, "22");
    }

    #[test]
    fn roundtrip() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        assert_eq!(parse_config(&json).unwrap(), cfg);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(parse_config("not json").is_none());
    }
}
