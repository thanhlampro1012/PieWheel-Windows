//! Vòng phụ (v2.0): mỗi cánh có 2–4 hành động con, bung ra khi giữ yên trên cánh ~220ms.
//! Danh sách tuỳ theo cánh + loại app của cửa sổ đích.

use crate::context::AppKind;
use crate::geometry::Slot;
use crate::layout::{self, Place, Side};
use crate::textops::TextMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubAction {
    /// Hành động tự định nghĩa thứ `i` của profile đang dùng.
    Custom(usize),
    /// Chạy thẳng 1 chế độ Text Tools (khỏi phải cuộn chọn).
    Text(TextMode),
    /// Đặt độ mờ cửa sổ đích (%).
    Opacity(u8),
    Maximize,
    Minimize,
    /// Đặt cửa sổ đích vào 1/3, 2/3 hoặc giữa màn hình.
    Place(Place),
    /// Thẻ xem lại 10 kết quả SnapLens gần nhất.
    LensHistory,
    /// Khoanh vùng rồi ghim ảnh luôn (không OCR).
    LensPin,
    Magnifier,
    /// VS Code: Command Palette (Ctrl+Shift+P).
    CodePalette,
    /// VS Code: bật/tắt Terminal (Ctrl+`).
    CodeTerminal,
    ExplorerCopyPath,
    ExplorerTerminal,
    SubmitLog,
    /// Trình duyệt: copy link dạng Markdown `[tiêu đề](url)`.
    BrowserMdLink,
    /// Dynamic Island: ô Ghi chú nhanh & Hẹn giờ.
    IslandNote,
    DocumentSearch,
    SelectedSearch,
    /// Dynamic Island: tắt / bật micro toàn máy.
    IslandMic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubItem {
    pub label: String,
    pub action: SubAction,
}

fn item(vi: bool, v: &'static str, e: &'static str, action: SubAction) -> SubItem {
    SubItem {
        label: if vi { v } else { e }.to_string(),
        action,
    }
}

pub fn items_for(slot: Slot, kind: AppKind, vi: bool) -> Vec<SubItem> {
    use SubAction::*;
    match slot {
        Slot::Pin => vec![
            item(vi, "Mờ 80%", "80%", Opacity(80)),
            item(vi, "Mờ 50%", "50%", Opacity(50)),
            item(vi, "Rõ 100%", "100%", Opacity(100)),
        ],
        Slot::SnapLens => vec![
            item(vi, "Ghim vùng", "Pin region", LensPin),
            item(vi, "Kính lúp", "Magnifier", Magnifier),
            item(vi, "Lịch sử", "History", LensHistory),
        ],
        Slot::SnapLeft => vec![
            item(
                vi,
                "1/3 trái",
                "Left 1/3",
                Place(layout::Place::Third(Side::Left)),
            ),
            item(
                vi,
                "2/3 trái",
                "Left 2/3",
                Place(layout::Place::TwoThirds(Side::Left)),
            ),
            item(vi, "Giữa", "Center", Place(layout::Place::Center)),
            item(vi, "Phóng to", "Maximize", Maximize),
        ],
        Slot::SnapRight => vec![
            item(
                vi,
                "1/3 phải",
                "Right 1/3",
                Place(layout::Place::Third(Side::Right)),
            ),
            item(
                vi,
                "2/3 phải",
                "Right 2/3",
                Place(layout::Place::TwoThirds(Side::Right)),
            ),
            item(vi, "Giữa", "Center", Place(layout::Place::Center)),
            item(vi, "Thu nhỏ", "Minimize", Minimize),
        ],
        Slot::TextTools => TextMode::ALL
            .iter()
            .map(|m| SubItem {
                label: m.label(vi).to_string(),
                action: Text(*m),
            })
            .collect(),
        #[cfg(windows)]
        Slot::Island => vec![
            item(vi, "Tìm tài liệu", "Find docs", DocumentSearch),
            item(vi, "Tìm chữ chọn", "Find selected", SelectedSearch),
            item(vi, "Ghi chú", "Note", IslandNote),
            item(vi, "Mic", "Mic", IslandMic),
        ],
        #[cfg(windows)]
        Slot::History => vec![
            item(vi, "Chữ đã đọc", "Text read", LensHistory),
            item(vi, "Bài đã nộp", "Handed in", SubmitLog),
        ],
        Slot::Smart => match kind {
            AppKind::Explorer => vec![
                item(vi, "Chép path", "Copy path", ExplorerCopyPath),
                item(vi, "Terminal", "Terminal", ExplorerTerminal),
                item(vi, "Bài đã nộp", "Handed in", SubmitLog),
            ],
            AppKind::Browser => vec![
                item(vi, "Link Markdown", "Markdown link", BrowserMdLink),
                item(vi, "Kính lúp", "Magnifier", Magnifier),
            ],
            AppKind::Code => vec![
                item(vi, "Lệnh", "Commands", CodePalette),
                item(vi, "Terminal", "Terminal", CodeTerminal),
                item(vi, "Kính lúp", "Magnifier", Magnifier),
            ],
            AppKind::Other => Vec::new(),
        },
    }
}

/// Chip của Dynamic Island, thêm vào vòng phụ cánh 6h khi Island đang chạy.
pub fn island_items(vi: bool) -> Vec<SubItem> {
    vec![
        item(vi, "Ghi chú nhanh", "Quick note", SubAction::IslandNote),
        item(vi, "Bật tắt mic", "Mute mic", SubAction::IslandMic),
    ]
}

/// Hành động con có cần cửa sổ đích không (để làm mờ chip khi trỏ vào desktop).
pub fn needs_target(a: SubAction) -> bool {
    use SubAction::*;
    matches!(
        a,
        Opacity(_)
            | Place(_)
            | Maximize
            | Minimize
            | CodePalette
            | CodeTerminal
            | ExplorerCopyPath
            | ExplorerTerminal
            | BrowserMdLink
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_has_two_to_four_chips_or_none() {
        for kind in [
            AppKind::Explorer,
            AppKind::Browser,
            AppKind::Code,
            AppKind::Other,
        ] {
            for slot in Slot::ALL {
                for vi in [true, false] {
                    let n = items_for(slot, kind, vi).len();
                    assert!(n == 0 || (2..=4).contains(&n), "{slot:?} {kind:?}: {n}");
                }
            }
        }
        assert_eq!(items_for(Slot::TextTools, AppKind::Other, true).len(), 4);
        assert!(items_for(Slot::Smart, AppKind::Other, true).is_empty());
    }

    #[test]
    fn labels_are_short() {
        for kind in [AppKind::Explorer, AppKind::Browser, AppKind::Code] {
            for slot in Slot::ALL {
                for it in items_for(slot, kind, true) {
                    assert!(it.label.chars().count() <= 13, "{}", it.label);
                }
            }
        }
        for it in island_items(true).into_iter().chain(island_items(false)) {
            assert!(it.label.chars().count() <= 13, "{}", it.label);
            assert!(!needs_target(it.action));
        }
        assert!(needs_target(SubAction::Maximize));
        assert!(!needs_target(SubAction::Magnifier));
    }
}
