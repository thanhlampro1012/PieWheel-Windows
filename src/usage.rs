//! Đếm số lần mỗi miếng bánh được chọn, để trang Xếp bánh cho biết miếng nào hay dùng.
//! Chỉ lưu con số trong `usage.json` ở thư mục dữ liệu của PieWheel, không gửi đi đâu.

use crate::geometry::Slot;
use crate::profiles::SLOTS;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Tên miếng (`profiles::SLOTS`) → số lần.
    pub slices: BTreeMap<String, u32>,
}

impl Usage {
    pub fn add(&mut self, slot: Slot) {
        let n = self.slices.entry(SLOTS[slot.index()].into()).or_default();
        *n = n.saturating_add(1);
    }

    pub fn count(&self, slot: Slot) -> u32 {
        self.slices.get(SLOTS[slot.index()]).copied().unwrap_or(0)
    }

    pub fn total(&self) -> u32 {
        self.slices.values().fold(0, |a, n| a.saturating_add(*n))
    }

    /// Miếng được chọn nhiều nhất (chưa dùng lần nào → `None`).
    pub fn favourite(&self) -> Option<Slot> {
        Slot::ALL
            .into_iter()
            .rev()
            .max_by_key(|s| self.count(*s))
            .filter(|s| self.count(*s) > 0)
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(&tmp, path)
    }
}

pub fn path() -> PathBuf {
    crate::config::app_data_dir().join("usage.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_finds_the_favourite() {
        let mut u = Usage::default();
        assert_eq!((u.favourite(), u.total()), (None, 0));
        u.add(Slot::SnapLens);
        u.add(Slot::SnapLens);
        u.add(Slot::Pin);
        assert_eq!(u.favourite(), Some(Slot::SnapLens));
        assert_eq!((u.count(Slot::SnapLens), u.total()), (2, 3));
        // Bằng nhau → miếng đứng trước.
        u.add(Slot::Pin);
        assert_eq!(u.favourite(), Some(Slot::Pin));
    }

    #[test]
    fn survives_a_round_trip_and_bad_files() {
        let dir = std::env::temp_dir().join(format!("piewheel_usage_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("usage.json");
        let mut u = Usage::default();
        u.add(Slot::TextTools);
        u.save_to(&file).unwrap();
        assert_eq!(Usage::load_from(&file), u);
        std::fs::write(&file, "{hỏng").unwrap();
        assert_eq!(Usage::load_from(&file), Usage::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
