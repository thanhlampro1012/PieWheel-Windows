//! Đặt tên nộp bài 1 chạm.
//!
//! - 1 file  → đổi tên theo mẫu (giữ phần mở rộng).
//! - nhiều file / thư mục → nén thành `<mẫu>.zip`.
//! - Đã có bài nộp cũ trùng tên → dời vào `_DaNop/` kèm timestamp, **không bao giờ ghi đè**.
//! - Chế độ `Copy`: giữ nguyên file gốc, tạo bản nộp trong thư mục `NopBai/`.

use crate::zipstore::{self, DosTime};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubmitMode {
    /// Đổi tên trực tiếp, bản cũ cất vào `_DaNop/`.
    Rename,
    /// Tạo bản sao vào `NopBai/`, giữ nguyên file gốc.
    Copy,
}

pub const ARCHIVE_DIR: &str = "_DaNop";
pub const COPY_DIR: &str = "NopBai";

#[derive(Debug, PartialEq)]
pub struct SubmitResult {
    /// File đã sẵn sàng để upload.
    pub final_path: PathBuf,
    /// Bài nộp cũ đã được cất đi (nếu có).
    pub archived: Option<PathBuf>,
}

impl DosTime {
    /// Timestamp dùng trong tên file lưu trữ: `2026-12-09_0851`.
    pub fn stamp(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}_{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute
        )
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    // NTFS không phân biệt hoa/thường.
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Tìm tên chưa tồn tại: `stem_stamp.ext`, `stem_stamp_2.ext`, ...
fn unique_archive_path(dir: &Path, stem: &str, ext: Option<&str>, stamp: &str) -> PathBuf {
    let make = |n: u32| {
        let suffix = if n <= 1 {
            String::new()
        } else {
            format!("_{n}")
        };
        let name = match ext {
            Some(e) => format!("{stem}_{stamp}{suffix}.{e}"),
            None => format!("{stem}_{stamp}{suffix}"),
        };
        dir.join(name)
    };
    let mut n = 1;
    while make(n).exists() {
        n += 1;
    }
    make(n)
}

/// Thực hiện nộp bài. `base_name` = tên đã điền mẫu (chưa có phần mở rộng).
pub fn submit(
    paths: &[PathBuf],
    base_name: &str,
    mode: SubmitMode,
    when: DosTime,
) -> Result<SubmitResult, String> {
    let first = paths.first().ok_or("Chưa chọn file nào")?;
    if base_name.trim().is_empty() {
        return Err("Tên nộp bài trống (chưa cài MSSV/Họ tên?)".into());
    }
    let dir = first
        .parent()
        .ok_or("Không xác định được thư mục chứa file")?
        .to_path_buf();
    let single_file = paths.len() == 1 && first.is_file();
    let ext: Option<String> = if single_file {
        first.extension().map(|e| e.to_string_lossy().to_string())
    } else {
        Some("zip".to_string())
    };
    let file_name = match &ext {
        Some(e) => format!("{base_name}.{e}"),
        None => base_name.to_string(),
    };
    let out_dir = match mode {
        SubmitMode::Rename => dir.clone(),
        SubmitMode::Copy => dir.join(COPY_DIR),
    };
    fs::create_dir_all(&out_dir).map_err(|e| format!("Không tạo được thư mục: {e}"))?;
    let dest = out_dir.join(&file_name);

    // File đang chọn đã đúng tên rồi → chỉ cần copy đường dẫn.
    if single_file && mode == SubmitMode::Rename && same_path(first, &dest) {
        return Ok(SubmitResult {
            final_path: dest,
            archived: None,
        });
    }

    let mut archived = None;
    if dest.exists() {
        let archive_dir = out_dir.join(ARCHIVE_DIR);
        fs::create_dir_all(&archive_dir)
            .map_err(|e| format!("Không tạo được {ARCHIVE_DIR}: {e}"))?;
        let target = unique_archive_path(&archive_dir, base_name, ext.as_deref(), &when.stamp());
        fs::rename(&dest, &target).map_err(|e| format!("Không cất được bài cũ (đang mở?): {e}"))?;
        archived = Some(target);
    }

    let result = if single_file {
        match mode {
            SubmitMode::Rename => fs::rename(first, &dest).map(|_| ()),
            SubmitMode::Copy => fs::copy(first, &dest).map(|_| ()),
        }
        .map_err(|e| format!("Không đổi tên được (file đang mở?): {e}"))
    } else {
        zipstore::write_zip(&dest, paths, when).map_err(|e| format!("Lỗi nén zip: {e}"))
    };

    if let Err(e) = result {
        // Hoàn tác: trả bài cũ về chỗ cũ để không mất gì.
        if let Some(a) = &archived {
            let _ = fs::rename(a, &dest);
        }
        return Err(e);
    }
    Ok(SubmitResult {
        final_path: dest,
        archived,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: DosTime = DosTime {
        year: 2026,
        month: 12,
        day: 9,
        hour: 8,
        minute: 51,
        second: 0,
    };

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pw_submit_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn stamp_format() {
        assert_eq!(WHEN.stamp(), "2026-12-09_0851");
    }

    #[test]
    fn rename_archives_old_submission() {
        let d = tmp("rename");
        fs::write(d.join("2212345_NguyenVanA.pdf"), b"old").unwrap();
        fs::write(d.join("baitap_moi.pdf"), b"new").unwrap();
        let r = submit(
            &[d.join("baitap_moi.pdf")],
            "2212345_NguyenVanA",
            SubmitMode::Rename,
            WHEN,
        )
        .unwrap();
        assert_eq!(r.final_path, d.join("2212345_NguyenVanA.pdf"));
        assert_eq!(fs::read(&r.final_path).unwrap(), b"new");
        let a = r.archived.unwrap();
        assert_eq!(
            a,
            d.join(ARCHIVE_DIR)
                .join("2212345_NguyenVanA_2026-12-09_0851.pdf")
        );
        assert_eq!(fs::read(a).unwrap(), b"old");
        assert!(!d.join("baitap_moi.pdf").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn archive_never_overwrites() {
        let d = tmp("dedupe");
        fs::create_dir_all(d.join(ARCHIVE_DIR)).unwrap();
        fs::write(d.join(ARCHIVE_DIR).join("22_2026-12-09_0851.pdf"), b"older").unwrap();
        fs::write(d.join("22.pdf"), b"old").unwrap();
        fs::write(d.join("x.pdf"), b"new").unwrap();
        let r = submit(&[d.join("x.pdf")], "22", SubmitMode::Rename, WHEN).unwrap();
        assert_eq!(
            r.archived.unwrap(),
            d.join(ARCHIVE_DIR).join("22_2026-12-09_0851_2.pdf")
        );
        assert_eq!(
            fs::read(d.join(ARCHIVE_DIR).join("22_2026-12-09_0851.pdf")).unwrap(),
            b"older"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn already_named_is_noop() {
        let d = tmp("noop");
        fs::write(d.join("22.pdf"), b"x").unwrap();
        let r = submit(&[d.join("22.pdf")], "22", SubmitMode::Rename, WHEN).unwrap();
        assert_eq!(r.archived, None);
        assert!(d.join("22.pdf").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copy_mode_keeps_original() {
        let d = tmp("copy");
        fs::write(d.join("bai.docx"), b"v1").unwrap();
        let r = submit(&[d.join("bai.docx")], "22_A", SubmitMode::Copy, WHEN).unwrap();
        assert_eq!(r.final_path, d.join(COPY_DIR).join("22_A.docx"));
        assert!(d.join("bai.docx").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn multiple_files_are_zipped() {
        let d = tmp("zip");
        fs::write(d.join("a.cpp"), b"int main(){}").unwrap();
        fs::write(d.join("b.h"), b"#pragma once").unwrap();
        let r = submit(
            &[d.join("a.cpp"), d.join("b.h")],
            "22_A",
            SubmitMode::Rename,
            WHEN,
        )
        .unwrap();
        assert_eq!(r.final_path, d.join("22_A.zip"));
        assert!(r.final_path.exists());
        assert!(d.join("a.cpp").exists(), "file gốc vẫn còn khi nén");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_inputs_rejected() {
        assert!(submit(&[], "22", SubmitMode::Rename, WHEN).is_err());
        assert!(submit(&[PathBuf::from("C:\\x.pdf")], " ", SubmitMode::Rename, WHEN).is_err());
    }
}
