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
    // Never autosave fallback settings over a file we could not load.
    #[serde(skip)]
    pub(crate) load_failed: bool,
    /// Ngôn ngữ giao diện: "vi" | "en".
    pub language: String,
    /// Kích hoạt mặc định: giữ `CapsLock` (bấm nhanh vẫn bật/tắt chữ HOA).
    pub trigger_caps_lock: bool,
    /// (Tùy chọn) Kích hoạt bằng vẩy chuột phải.
    pub right_flick: bool,
    /// Danh sách ứng dụng bỏ qua vẩy chuột phải (3D/CAD/Figma...) để không cản thao tác kéo.
    pub right_flick_exclude: Vec<String>,
    /// (Tùy chọn) Vẩy xuyên qua vành chính để bung nhanh vòng phụ không cần chờ 220ms.
    pub sub_flick: bool,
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
            load_failed: false,
            language: "vi".to_string(),
            trigger_caps_lock: true,
            right_flick: false,
            right_flick_exclude: default_right_flick_exclude(),
            sub_flick: false,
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

/// Ứng dụng mặc định bỏ qua "Vẩy chuột phải" (3D / CAD / thiết kế thường dùng kéo chuột phải).
pub fn default_right_flick_exclude() -> Vec<String> {
    [
        "blender.exe",
        "figma.exe",
        "acad.exe",
        "sldworks.exe",
        "solidworks.exe",
        "fusion360.exe",
        "maya.exe",
        "3dsmax.exe",
        "cinema 4d.exe",
        "houdini.exe",
        "zbrush.exe",
        "rhino.exe",
        "sketchup.exe",
        "unrealeditor.exe",
        "unity.exe",
        "godot.exe",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// Kiểm tra tên file `.exe` có nằm trong danh sách loại trừ `right_flick_exclude` không.
pub fn is_right_flick_excluded(exe: Option<&str>, exclude: &[String]) -> bool {
    let Some(exe) = exe.map(|s| s.trim().to_ascii_lowercase()) else {
        return false;
    };
    if exe.is_empty() {
        return false;
    }
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    exclude.iter().any(|entry| {
        let e = entry.trim().to_ascii_lowercase();
        !e.is_empty() && (e == exe || e == stem)
    })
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

const MAX_CONFIG_BYTES: u64 = 262_144;

fn read_config(path: &Path) -> Result<Option<AppConfig>, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if meta.len() > MAX_CONFIG_BYTES => return Err("Config too large".into()),
        Ok(_) => {}
    }
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_config(&content)
        .map(Some)
        .ok_or_else(|| "Invalid config".into())
}

pub fn load_config() -> AppConfig {
    load_from(config_file_path())
}

fn load_from(path: &Path) -> AppConfig {
    match read_config(path) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            let cfg = AppConfig::default();
            let _ = save_to(path, &cfg);
            cfg
        }
        Err(_) => AppConfig {
            load_failed: true,
            ..AppConfig::default()
        },
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    save_to(config_file_path(), cfg)
}

fn save_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if cfg.load_failed {
        return Err("Reload config before saving".into());
    }
    // A reset or import may supply a fresh config while the original is unreadable.
    read_config(path)?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    if json.len() as u64 > MAX_CONFIG_BYTES {
        return Err("Config too large".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), seq));
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod persistence_tests {
    use super::*;

    #[test]
    fn preserve_bad_config_even_on_autosave_and_recover_after_reload() {
        let path = std::env::temp_dir().join(format!(
            "wheel-config-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fresh = load_from(&path);
        assert!(!fresh.load_failed);
        let good = fs::read(&path).unwrap();
        for bad in [
            b"{".to_vec(),
            vec![0xff],
            vec![b' '; MAX_CONFIG_BYTES as usize + 1],
        ] {
            fs::write(&path, &bad).unwrap();
            let fallback = load_from(&path);
            assert!(save_to(&path, &fallback).is_err());
            assert!(save_to(&path, &fresh).is_err());
            assert_eq!(fs::read(&path).unwrap(), bad);
            fs::write(&path, &good).unwrap();
            assert!(save_to(&path, &fallback).is_err());
            save_to(&path, &load_from(&path)).unwrap();
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _lock = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap();
            assert!(save_to(&path, &fresh).is_err());
            assert_eq!(fs::read(&path).unwrap(), good);
        }
        fs::remove_file(path).unwrap();
    }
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

    #[test]
    fn right_flick_exclude_and_sub_flick_defaults() {
        let cfg = parse_config(r#"{}"#).unwrap();
        assert!(!cfg.sub_flick);
        assert!(cfg.right_flick_exclude.iter().any(|e| e == "blender.exe"));
        assert!(cfg.right_flick_exclude.iter().any(|e| e == "figma.exe"));
        assert!(is_right_flick_excluded(
            Some("Blender.EXE"),
            &cfg.right_flick_exclude
        ));
        assert!(is_right_flick_excluded(
            Some("figma.exe"),
            &["figma".to_string()]
        ));
        assert!(!is_right_flick_excluded(
            Some("chrome.exe"),
            &cfg.right_flick_exclude
        ));
        assert!(!is_right_flick_excluded(None, &cfg.right_flick_exclude));
    }
}
