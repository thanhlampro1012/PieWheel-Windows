//! Smart Submit Pro (v2.0):
//! - Mẫu tên riêng theo thư mục môn học (`folder_templates` trong config, khớp thư mục cha gần nhất).
//! - `{ThuMuc}` = tên thư mục chứa bài, `{N}` = số tự tăng (quét bài đã nộp: `Lab1`, `Lab2` → `Lab3`).
//! - Kiểm tra trước khi nộp: file rỗng, file đang bị app khác giữ, vượt dung lượng.
//! - Nhật ký nộp bài `submissions_log.json`.

use crate::submit::{ARCHIVE_DIR, COPY_DIR};
use crate::textops;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Số dòng nhật ký tối đa (bỏ bớt dòng cũ nhất).
const LOG_MAX: usize = 500;

fn norm(p: &str) -> String {
    p.trim()
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

/// Mẫu tên cho thư mục `dir`: rule của thư mục (hoặc thư mục cha) gần nhất, không có thì mẫu chung.
pub fn template_for<'a>(
    rules: &'a BTreeMap<String, String>,
    global: &'a str,
    dir: &Path,
) -> &'a str {
    let d = norm(&dir.to_string_lossy());
    rules
        .iter()
        .filter(|(k, v)| {
            let k = norm(k);
            !k.is_empty() && !v.trim().is_empty() && (d == k || d.starts_with(&format!("{k}\\")))
        })
        .max_by_key(|(k, _)| norm(k).len())
        .map(|(_, v)| v.as_str())
        .unwrap_or(global)
}

/// Số `{N}` kế tiếp: lớn nhất trong các tên `<trước>N<sau>` đã có ở thư mục, `_DaNop/`, `NopBai/` + 1.
pub fn next_n(dir: &Path, name: &str) -> u32 {
    let Some(i) = name.find("{N}") else {
        return 1;
    };
    let pre = name[..i].to_lowercase();
    let post = name[i + 3..].replace("{N}", "").to_lowercase();
    let mut best = 0u32;
    for d in [
        dir.to_path_buf(),
        dir.join(ARCHIVE_DIR),
        dir.join(COPY_DIR),
        dir.join(COPY_DIR).join(ARCHIVE_DIR),
    ] {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let fname = e.file_name().to_string_lossy().to_lowercase();
            let Some(rest) = fname.strip_prefix(&pre) else {
                continue;
            };
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() || digits.len() > 6 {
                continue;
            }
            let after = &rest[digits.len()..];
            // Sau số phải là phần còn lại của mẫu (rồi tới `.ext` hoặc `_timestamp` khi đã lưu trữ).
            if !after.starts_with(&post) {
                continue;
            }
            let tail = &after[post.len()..];
            if !(tail.is_empty() || tail.starts_with('.') || tail.starts_with('_')) {
                continue;
            }
            if let Ok(n) = digits.parse::<u32>() {
                best = best.max(n);
            }
        }
    }
    best + 1
}

/// Điền nốt `{ThuMuc}` và `{N}` (tên đã qua `render_template`).
pub fn finalize(name: &str, dir: &Path) -> String {
    let folder = dir
        .file_name()
        .map(|f| textops::sanitize_filename(&f.to_string_lossy()))
        .unwrap_or_default();
    let name = name.replace("{ThuMuc}", &folder);
    if name.contains("{N}") {
        let n = next_n(dir, &name);
        textops::sanitize_filename(&name.replacen("{N}", &n.to_string(), 1).replace("{N}", ""))
    } else {
        name
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    Empty(String),
    Locked(String),
    TooBig { mb: f64, limit: u32 },
}

impl Problem {
    pub fn message(&self, vi: bool) -> String {
        match (self, vi) {
            (Problem::Empty(n), true) => format!("\"{n}\" rỗng (0 KB) — có thể chưa lưu bài"),
            (Problem::Empty(n), false) => format!("\"{n}\" is empty (0 KB)"),
            (Problem::Locked(n), true) => {
                format!("\"{n}\" đang mở trong app khác (Word/PDF…) — đóng file rồi nộp lại")
            }
            (Problem::Locked(n), false) => {
                format!("\"{n}\" is open in another app — close it first")
            }
            (Problem::TooBig { mb, limit }, true) => {
                format!("Bài nặng {mb:.1} MB, vượt giới hạn {limit} MB (đổi trong config.json)")
            }
            (Problem::TooBig { mb, limit }, false) => {
                format!("Submission is {mb:.1} MB, over the {limit} MB limit")
            }
        }
    }
}

/// File có đang bị process khác khoá ghi không (Word, Acrobat…).
/// macOS không khoá file kiểu Windows → luôn `false`.
#[cfg(not(windows))]
fn is_locked(_p: &Path) -> bool {
    false
}

/// File có đang bị process khác khoá ghi không (Word, Acrobat…).
#[cfg(windows)]
fn is_locked(p: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4; // READ | WRITE | DELETE
    match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(SHARE_ALL)
        .open(p)
    {
        Ok(_) => false,
        // 32 = ERROR_SHARING_VIOLATION, 33 = ERROR_LOCK_VIOLATION.
        Err(e) => matches!(e.raw_os_error(), Some(32) | Some(33)),
    }
}

const MAX_SCAN_DEPTH: usize = 16;
const MAX_SCAN_ENTRIES: usize = 10_000;

fn dir_size_bounded(p: &Path, depth: usize, remaining: &mut usize) -> u64 {
    if depth > MAX_SCAN_DEPTH || *remaining == 0 {
        return 0;
    }
    let Ok(rd) = fs::read_dir(p) else { return 0 };
    let mut total = 0u64;
    for entry in rd.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            total = total.saturating_add(dir_size_bounded(&entry.path(), depth + 1, remaining));
        } else if ft.is_file() {
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            total = total.saturating_add(sz);
        }
    }
    total
}

fn dir_size(p: &Path) -> u64 {
    let mut remaining = MAX_SCAN_ENTRIES;
    dir_size_bounded(p, 0, &mut remaining)
}

/// Kiểm tra trước khi nộp trong 1 lượt quét duy nhất (trả về `(total_bytes, problem)`).
fn inspect_paths(paths: &[PathBuf], max_mb: u32) -> (u64, Option<Problem>) {
    let mut total = 0u64;
    let mut first_problem: Option<Problem> = None;
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(meta) = fs::symlink_metadata(p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            total = total.saturating_add(dir_size(p));
            continue;
        }
        let len = meta.len();
        if first_problem.is_none() {
            if len == 0 {
                first_problem = Some(Problem::Empty(name));
            } else if is_locked(p) {
                first_problem = Some(Problem::Locked(name));
            }
        }
        total = total.saturating_add(len);
    }
    if first_problem.is_none() && max_mb > 0 {
        let mb = total as f64 / (1024.0 * 1024.0);
        if mb > max_mb as f64 {
            first_problem = Some(Problem::TooBig { mb, limit: max_mb });
        }
    }
    (total, first_problem)
}

/// Kiểm tra trước khi nộp. `max_mb = 0` → không giới hạn dung lượng.
pub fn check(paths: &[PathBuf], max_mb: u32) -> Option<Problem> {
    inspect_paths(paths, max_mb).1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LogEntry {
    /// `2026-12-09_0851`.
    pub time: String,
    pub from: Vec<String>,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<String>,
}

pub fn log_path() -> PathBuf {
    crate::config::app_data_dir().join("submissions_log.json")
}

/// Thêm 1 dòng vào nhật ký (file JSON mảng, mới nhất ở cuối).
pub fn append_log(path: &Path, entry: LogEntry) -> Result<(), String> {
    let mut list: Vec<LogEntry> = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.push(entry);
    if list.len() > LOG_MAX {
        let drop = list.len() - LOG_MAX;
        list.drain(..drop);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(path);
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Đọc nhật ký, mới nhất trước (file lỗi / chưa có → rỗng).
pub fn read_log(path: &Path) -> Vec<LogEntry> {
    let mut list: Vec<LogEntry> = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.reverse();
    list
}

/// `2026-12-09_0851` → `09/12/2026 08:51` (sai định dạng → giữ nguyên).
pub fn pretty_time(t: &str) -> String {
    let b = t.as_bytes();
    let digits = |r: std::ops::Range<usize>| {
        b.get(r.clone())
            .is_some_and(|x| x.iter().all(u8::is_ascii_digit))
    };
    if b.len() == 15 && digits(0..4) && digits(5..7) && digits(8..10) && digits(11..15) {
        format!(
            "{}/{}/{} {}:{}",
            &t[8..10],
            &t[5..7],
            &t[0..4],
            &t[11..13],
            &t[13..15]
        )
    } else {
        t.to_string()
    }
}

/// Thư mục để mở nhanh từ lần nộp gần nhất: `_DaNop/` (nếu có) → thư mục chứa bài đã nộp.
pub fn last_folder(log: &Path) -> Option<PathBuf> {
    let list: Vec<LogEntry> = serde_json::from_str(&fs::read_to_string(log).ok()?).ok()?;
    let last = list.last()?;
    let to = Path::new(&last.to);
    let dir = to.parent()?;
    let candidates = [
        last.archived
            .as_deref()
            .and_then(|a| Path::new(a).parent())
            .map(Path::to_path_buf),
        Some(dir.join(ARCHIVE_DIR)),
        Some(dir.to_path_buf()),
    ];
    candidates.into_iter().flatten().find(|p| p.is_dir())
}

/// Định dạng dung lượng ngắn gọn cho sublabel cánh 6h (`420 B`, `38 KB`, `2.4 MB`).
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Xem trước thông tin nộp bài cho danh sách file đang chọn trong Explorer.
#[derive(Clone, Debug, PartialEq)]
pub struct SubmitPreview {
    /// Tên file đầu ra dự kiến (kèm đuôi gốc hoặc `.zip`).
    pub filename: String,
    pub total_bytes: u64,
    pub problem: Option<Problem>,
}

impl SubmitPreview {
    /// Nhãn phụ gọn ngay trên cánh 6h: ưu tiên cảnh báo (file đang mở / rỗng / quá nặng),
    /// ngược lại hiện `tên_file · dung_lượng`.
    pub fn sublabel(&self, vi: bool) -> String {
        match &self.problem {
            Some(Problem::Locked(_)) => if vi { "⚠ File đang mở" } else { "⚠ File locked" }.into(),
            Some(Problem::Empty(_)) => if vi { "⚠ File rỗng 0 KB" } else { "⚠ Empty 0 KB" }.into(),
            Some(Problem::TooBig { mb, limit }) => format!("⚠ {mb:.1} > {limit} MB"),
            None => format!("{} · {}", self.filename, format_bytes(self.total_bytes)),
        }
    }
}

/// Tính trước tên file đích, tổng dung lượng và cảnh báo (khoá/rỗng/vượt MB) cho `paths`.
pub fn preview_for_paths(cfg: &crate::config::AppConfig, paths: &[PathBuf]) -> Option<SubmitPreview> {
    if paths.is_empty() {
        return None;
    }
    let base_global = preview_name(cfg)?;
    let base = match paths.first().and_then(|p| p.parent()) {
        Some(dir) => {
            let t = template_for(&cfg.folder_templates, &cfg.submit_template, dir);
            let named = if t == cfg.submit_template {
                base_global
            } else {
                textops::render_template(t, &cfg.mssv, &cfg.ho_ten)
            };
            finalize(&named, dir)
        }
        None => base_global,
    };
    if base.is_empty() {
        return None;
    }
    let filename = if paths.len() == 1 && paths[0].is_file() {
        match paths[0].extension().and_then(|e| e.to_str()) {
            Some(ext) if !ext.is_empty() => format!("{base}.{ext}"),
            _ => base,
        }
    } else {
        format!("{base}.zip")
    };
    let (total_bytes, problem) = inspect_paths(paths, cfg.submit_max_mb);
    Some(SubmitPreview {
        filename,
        total_bytes,
        problem,
    })
}

/// Tên nộp bài theo mẫu chung (để xem trước). `None` nếu mẫu cần MSSV mà chưa cài.
pub fn preview_name(cfg: &crate::config::AppConfig) -> Option<String> {
    if cfg.mssv.trim().is_empty() && cfg.submit_template.contains("{MSSV}") {
        return None;
    }
    let name = textops::render_template(&cfg.submit_template, &cfg.mssv, &cfg.ho_ten);
    (!name.is_empty()).then_some(name)
}

/// Cả luồng nộp bài (dùng cho macOS): mẫu tên theo thư mục → kiểm tra → đổi tên/sao chép → ghi nhật ký.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn submit_all(
    cfg: &crate::config::AppConfig,
    paths: &[PathBuf],
    when: crate::zipstore::DosTime,
    log: &Path,
) -> Result<crate::submit::SubmitResult, String> {
    let vi = cfg.is_vi();
    let Some(base) = preview_name(cfg) else {
        return Err(if vi {
            "Chưa cài MSSV / Họ tên (menu PieWheel → Cài đặt).".into()
        } else {
            "Student ID / name not set (PieWheel menu → Settings).".into()
        });
    };
    let base = match paths.first().and_then(|p| p.parent()) {
        Some(dir) => {
            let t = template_for(&cfg.folder_templates, &cfg.submit_template, dir);
            let named = if t == cfg.submit_template {
                base
            } else {
                textops::render_template(t, &cfg.mssv, &cfg.ho_ten)
            };
            finalize(&named, dir)
        }
        None => base,
    };
    if let Some(p) = check(paths, cfg.submit_max_mb) {
        return Err(p.message(vi));
    }
    let r = crate::submit::submit(paths, &base, cfg.submit_mode, when)?;
    let _ = append_log(
        log,
        LogEntry {
            time: when.stamp(),
            from: paths
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
            to: r.final_path.to_string_lossy().to_string(),
            archived: r.archived.as_ref().map(|a| a.to_string_lossy().to_string()),
        },
    );
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_all_renames_and_logs() {
        let d = tmp("all");
        let f = d.join("bai lam.docx");
        fs::write(&f, b"noi dung").unwrap();
        let log = d.join("log.json");
        let mut cfg = crate::config::AppConfig::default();
        let when = crate::zipstore::DosTime {
            year: 2026,
            month: 12,
            day: 11,
            hour: 9,
            minute: 5,
            second: 0,
        };
        // Chưa cài MSSV → báo lỗi, không đụng file.
        assert!(submit_all(&cfg, std::slice::from_ref(&f), when, &log).is_err());
        assert!(f.exists());
        cfg.mssv = "SV001".into();
        cfg.ho_ten = "Nguyễn Văn A".into();
        let r = submit_all(&cfg, std::slice::from_ref(&f), when, &log).unwrap();
        assert_eq!(
            r.final_path.file_name().unwrap().to_string_lossy(),
            "SV001_NguyenVanA.docx"
        );
        assert!(r.final_path.exists());
        let entries = read_log(&log);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].time, "2026-12-11_0905");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn read_log_newest_first() {
        let d = tmp("readlog");
        let log = d.join("log.json");
        assert!(read_log(&log).is_empty());
        for (t, to) in [("2026-12-01_0800", "a.pdf"), ("2026-12-09_0851", "b.pdf")] {
            let e = LogEntry {
                time: t.into(),
                from: vec!["x.pdf".into()],
                to: to.into(),
                archived: None,
            };
            append_log(&log, e).unwrap();
        }
        let list = read_log(&log);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].to, "b.pdf");
        assert_eq!(pretty_time(&list[0].time), "09/12/2026 08:51");
        assert_eq!(pretty_time("lạ"), "lạ");
        let _ = fs::remove_dir_all(&d);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pw_pro_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nearest_folder_rule_wins() {
        let mut rules = BTreeMap::new();
        rules.insert(r"D:\Hoc".to_string(), "{MSSV}".to_string());
        rules.insert(r"d:\hoc\DSA\".to_string(), "{MSSV}_Lab{N}".to_string());
        rules.insert(r"D:\Trong".to_string(), "  ".to_string());
        let g = "{MSSV}_{HoTen}";
        assert_eq!(
            template_for(&rules, g, Path::new(r"D:\Hoc\DSA\Tuan3")),
            "{MSSV}_Lab{N}"
        );
        assert_eq!(
            template_for(&rules, g, Path::new(r"D:\Hoc\BaoCao")),
            "{MSSV}"
        );
        assert_eq!(template_for(&rules, g, Path::new(r"D:\HocKy2")), g);
        assert_eq!(template_for(&rules, g, Path::new(r"D:\Trong")), g);
    }

    #[test]
    fn n_counts_up_across_archive() {
        let d = tmp("n");
        assert_eq!(next_n(&d, "22_Lab{N}"), 1);
        fs::write(d.join("22_Lab1.pdf"), b"x").unwrap();
        fs::write(d.join("22_lab2.zip"), b"x").unwrap();
        fs::create_dir_all(d.join(ARCHIVE_DIR)).unwrap();
        fs::write(
            d.join(ARCHIVE_DIR).join("22_Lab7_2026-12-09_0851.pdf"),
            b"x",
        )
        .unwrap();
        // Không khớp mẫu → bỏ qua.
        fs::write(d.join("22_Lab99x.pdf"), b"x").unwrap();
        fs::write(d.join("23_Lab50.pdf"), b"x").unwrap();
        assert_eq!(next_n(&d, "22_Lab{N}"), 8);
        assert_eq!(next_n(&d, "22_Lab{N}_DSA"), 1);
        assert_eq!(next_n(&d, "khongco"), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn finalize_fills_folder_and_n() {
        let d = tmp("fin").join("DSA");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("22_DSA_Lab3.pdf"), b"x").unwrap();
        assert_eq!(finalize("22_{ThuMuc}_Lab{N}", &d), "22_DSA_Lab4");
        assert_eq!(finalize("22_A", &d), "22_A");
        let _ = fs::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn checks_empty_size_and_lock() {
        let d = tmp("chk");
        let empty = d.join("rong.pdf");
        fs::write(&empty, b"").unwrap();
        assert_eq!(
            check(std::slice::from_ref(&empty), 20),
            Some(Problem::Empty("rong.pdf".into()))
        );
        let big = d.join("to.bin");
        fs::write(&big, vec![1u8; 2 * 1024 * 1024 + 10]).unwrap();
        assert!(matches!(
            check(std::slice::from_ref(&big), 2),
            Some(Problem::TooBig { limit: 2, .. })
        ));
        assert_eq!(check(std::slice::from_ref(&big), 0), None);
        // Giữ file như Word: mở không cho ghi chung.
        let ok = d.join("bai.docx");
        fs::write(&ok, b"data").unwrap();
        assert_eq!(check(std::slice::from_ref(&ok), 20), None);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _hold = fs::OpenOptions::new()
                .read(true)
                .share_mode(0x1)
                .open(&ok)
                .unwrap();
            assert_eq!(
                check(std::slice::from_ref(&ok), 20),
                Some(Problem::Locked("bai.docx".into()))
            );
        }
        assert!(Problem::TooBig {
            mb: 25.0,
            limit: 20
        }
        .message(true)
        .contains("20 MB"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn log_appends_and_caps() {
        let d = tmp("log");
        let p = d.join("submissions_log.json");
        let e = |i: usize| LogEntry {
            time: format!("t{i}"),
            from: vec!["a.pdf".into()],
            to: format!("22_{i}.pdf"),
            archived: None,
        };
        append_log(&p, e(0)).unwrap();
        append_log(&p, e(1)).unwrap();
        let list: Vec<LogEntry> = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(list, vec![e(0), e(1)]);
        for i in 2..LOG_MAX + 5 {
            append_log(&p, e(i)).unwrap();
        }
        let list: Vec<LogEntry> = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(list.len(), LOG_MAX);
        assert_eq!(list.last().unwrap().time, format!("t{}", LOG_MAX + 4));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn last_folder_prefers_archive() {
        let d = tmp("lastdir");
        let log = d.join("log.json");
        assert_eq!(last_folder(&log), None);
        let entry = |to: &Path| LogEntry {
            time: "t".into(),
            from: vec![],
            to: to.to_string_lossy().to_string(),
            archived: None,
        };
        append_log(&log, entry(&d.join("a.pdf"))).unwrap();
        assert_eq!(last_folder(&log), Some(d.clone()));
        fs::create_dir_all(d.join("_DaNop")).unwrap();
        assert_eq!(last_folder(&log), Some(d.join("_DaNop")));
        append_log(&log, entry(&d.join("mat").join("b.pdf"))).unwrap();
        assert_eq!(last_folder(&log), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn smart_submit_preview_shows_target_size_and_warnings() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");

        let d = tmp("preview").join("DSA");
        fs::create_dir_all(&d).unwrap();
        let f1 = d.join("draft.pdf");
        let f2 = d.join("code.rs");
        fs::write(&f1, vec![b'a'; 4096]).unwrap();
        fs::write(&f2, vec![b'b'; 2048]).unwrap();

        let mut cfg = crate::config::AppConfig {
            mssv: "2212345".into(),
            ho_ten: "Nguyễn Văn A".into(),
            ..Default::default()
        };
        cfg.folder_templates
            .insert(d.to_string_lossy().to_string(), "{MSSV}_{ThuMuc}_Lab{N}".into());

        // 1 file → giữ đuôi .pdf + dung lượng.
        let p = preview_for_paths(&cfg, std::slice::from_ref(&f1)).unwrap();
        assert_eq!(p.filename, "2212345_DSA_Lab1.pdf");
        assert_eq!(p.total_bytes, 4096);
        assert_eq!(p.problem, None);
        assert_eq!(p.sublabel(true), "2212345_DSA_Lab1.pdf · 4 KB");

        // Nhiều file → nén .zip + tổng dung lượng.
        let p2 = preview_for_paths(&cfg, &[f1.clone(), f2]).unwrap();
        assert_eq!(p2.filename, "2212345_DSA_Lab1.zip");
        assert_eq!(p2.total_bytes, 6144);
        assert_eq!(p2.sublabel(false), "2212345_DSA_Lab1.zip · 6 KB");

        // File rỗng → cảnh báo ngay trong sublabel.
        let empty = d.join("empty.docx");
        fs::write(&empty, b"").unwrap();
        let pe = preview_for_paths(&cfg, std::slice::from_ref(&empty)).unwrap();
        assert!(matches!(pe.problem, Some(Problem::Empty(_))));
        assert!(pe.sublabel(true).contains("rỗng"));

        // File bị khóa trên Windows → cảnh báo ngay trong sublabel.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _hold = fs::OpenOptions::new()
                .read(true)
                .share_mode(0x1)
                .open(&f1)
                .unwrap();
            let pl = preview_for_paths(&cfg, std::slice::from_ref(&f1)).unwrap();
            assert!(matches!(pl.problem, Some(Problem::Locked(_))));
            assert!(pl.sublabel(true).contains("đang mở"));
            assert!(pl.sublabel(false).contains("locked"));
        }

        let _ = fs::remove_dir_all(d.parent().unwrap());
    }
}
