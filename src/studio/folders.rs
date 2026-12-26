//! Quản lý `folder_templates` trong Studio: mẫu tên nộp bài riêng theo từng thư mục môn học.
//! Hỗ trợ thêm / sửa / xóa / chọn thư mục bằng hộp thoại chuẩn Windows, xem trước ngay tên file.

use crate::{explorer, textops};
use std::collections::BTreeMap;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

/// Số dòng thư mục nhìn thấy cùng lúc trong trang `Page::Folders`.
pub(super) const FOLDER_ROWS: usize = 6;
/// Tối đa số quy tắc thư mục có thể chỉnh sửa trong Studio.
pub(super) const MAX_FOLDER_RULES: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FolderRule {
    pub dir: String,
    pub template: String,
}

impl FolderRule {
    pub fn is_blank(&self) -> bool {
        self.dir.trim().is_empty() && self.template.trim().is_empty()
    }
}

/// Chuyển `folder_templates` từ config sang danh sách dòng để chỉnh sửa (luôn có ít nhất 1 dòng trống nếu rỗng).
pub(super) fn from_map(map: &BTreeMap<String, String>) -> Vec<FolderRule> {
    let mut rows: Vec<FolderRule> = map
        .iter()
        .map(|(dir, template)| FolderRule {
            dir: dir.clone(),
            template: template.clone(),
        })
        .collect();
    if rows.is_empty() {
        rows.push(FolderRule::default());
    }
    rows
}

/// Đếm số quy tắc đã nhập đủ đường dẫn + mẫu tên (để hiện số trên nút ở tab Chung).
pub(super) fn active_count(rules: &[FolderRule]) -> usize {
    rules
        .iter()
        .filter(|r| !r.dir.trim().is_empty() && !r.template.trim().is_empty())
        .count()
}

/// Kiểm tra các dòng quy tắc và gom thành `BTreeMap` sạch để lưu vào `config.json`.
/// Dòng trống hoàn toàn bị bỏ qua; dòng thiếu 1 trong 2 vế trả về `(chỉ_số_dòng, thiếu_dir, thông_báo)`.
pub(super) fn validate_rules(
    rules: &[FolderRule],
    vi: bool,
) -> Result<BTreeMap<String, String>, (usize, bool, String)> {
    let mut map = BTreeMap::new();
    for (i, r) in rules.iter().enumerate() {
        if r.is_blank() {
            continue;
        }
        let dir = r.dir.trim();
        let tmpl = r.template.trim();
        let row = i + 1;
        if dir.is_empty() {
            let msg = if vi {
                format!("Dòng {row}: thiếu đường dẫn thư mục")
            } else {
                format!("Row {row}: missing folder path")
            };
            return Err((i, true, msg));
        }
        if tmpl.is_empty() {
            let msg = if vi {
                format!("Dòng {row}: thiếu mẫu tên nộp bài")
            } else {
                format!("Row {row}: missing file name template")
            };
            return Err((i, false, msg));
        }
        map.insert(dir.to_string(), tmpl.to_string());
    }
    Ok(map)
}

/// Xem trước tên file mẫu cho 1 quy tắc thư mục (điền `{ThuMuc}` từ tên thư mục cuối, `{N}` = `1`).
pub(super) fn preview_rule(rule: &FolderRule, mssv: &str, ho_ten: &str) -> Option<String> {
    let tmpl = rule.template.trim();
    if tmpl.is_empty() {
        return None;
    }
    if mssv.trim().is_empty() && tmpl.contains("{MSSV}") {
        return None;
    }
    let rendered = textops::render_template(tmpl, mssv, ho_ten);
    let folder = Path::new(rule.dir.trim())
        .file_name()
        .map(|f| textops::sanitize_filename(&f.to_string_lossy()))
        .unwrap_or_default();
    let with_folder = rendered.replace("{ThuMuc}", &folder);
    let with_n = with_folder.replace("{N}", "1");
    let final_name = textops::sanitize_filename(&with_n);
    (!final_name.is_empty()).then(|| format!("{final_name}.pdf"))
}

/// Hộp thoại chọn thư mục chuẩn Windows (`IFileOpenDialog` + `FOS_PICKFOLDERS`).
pub(super) fn pick_folder(owner: HWND, title: &str) -> Option<String> {
    let _com = explorer::ComGuard::new();
    unsafe {
        let dlg: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        let _ = dlg.SetTitle(&HSTRING::from(title));
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const _));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_rules_roundtrip_and_validate() {
        let mut map = BTreeMap::new();
        map.insert(r"D:\Hoc\DSA".into(), "{MSSV}_Lab{N}".into());
        map.insert(r"D:\Hoc\OS".into(), "{MSSV}_{ThuMuc}_{HoTen}".into());
        let rows = from_map(&map);
        assert_eq!(rows.len(), 2);
        assert_eq!(active_count(&rows), 2);
        assert_eq!(validate_rules(&rows, true).unwrap(), map);

        // Bản đồ rỗng → sinh 1 dòng trống để người dùng gõ ngay, nhưng lưu ra vẫn rỗng.
        let empty = from_map(&BTreeMap::new());
        assert_eq!(empty.len(), 1);
        assert_eq!(active_count(&empty), 0);
        assert!(validate_rules(&empty, true).unwrap().is_empty());

        // Thiếu mẫu tên hoặc thiếu thư mục → báo lỗi đúng dòng và trường.
        let missing_tmpl = vec![FolderRule {
            dir: r"D:\Hoc\DSA".into(),
            template: "  ".into(),
        }];
        let err = validate_rules(&missing_tmpl, false).unwrap_err();
        assert_eq!((err.0, err.1), (0, false));
        assert!(err.2.contains("Row 1"));

        let missing_dir = vec![FolderRule {
            dir: "".into(),
            template: "{MSSV}_Lab{N}".into(),
        }];
        let err = validate_rules(&missing_dir, true).unwrap_err();
        assert_eq!((err.0, err.1), (0, true));
        assert!(err.2.contains("Dòng 1"));
    }

    #[test]
    fn preview_fills_folder_and_counter() {
        let rule = FolderRule {
            dir: r"D:\Hoc\DSA".into(),
            template: "{MSSV}_{ThuMuc}_Lab{N}".into(),
        };
        assert_eq!(
            preview_rule(&rule, "2212345", "Nguyễn Văn A").as_deref(),
            Some("2212345_DSA_Lab1.pdf")
        );
        assert_eq!(preview_rule(&rule, "", "Nguyễn Văn A"), None);
    }
}
