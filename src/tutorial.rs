//! Hướng dẫn lần đầu: dạy từng thao tác ngay trên vòng tròn thật.
//! Mỗi bước hiện 1 dòng gợi ý ở mép trên vòng tròn; làm đúng thao tác mới sang bước sau.
//! Không lưu tiến độ — mở lại bất cứ lúc nào từ menu khay → *Hướng dẫn sử dụng*.

/// Thao tác người dùng vừa làm trên vòng tròn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Vòng tròn vừa mở.
    Opened,
    /// Thả ở tâm (Hủy).
    Cancelled,
    /// Thả trên 1 cánh / chip → chạy hành động.
    Ran,
    /// Vòng phụ vừa bung.
    SubOpened,
    /// Cuộn chuột ở tâm để đổi profile.
    ProfileScrolled,
}

/// Bước `i` chờ thao tác `WAIT[i]`.
const WAIT: [Event; 5] = [
    Event::Opened,
    Event::Cancelled,
    Event::Ran,
    Event::SubOpened,
    Event::ProfileScrolled,
];

pub const STEPS: usize = WAIT.len();

/// Bước kế tiếp sau thao tác `ev` (sai thao tác → giữ nguyên bước).
/// `has_profiles = false` → bỏ qua bước đổi profile.
pub fn advance(step: usize, ev: Event, has_profiles: bool) -> usize {
    let mut next = if WAIT.get(step) == Some(&ev) {
        step + 1
    } else {
        step
    };
    if next == STEPS - 1 && !has_profiles {
        next = STEPS;
    }
    next
}

/// Tên phím kích hoạt đang bật (ưu tiên CapsLock).
pub fn trigger_name(caps: bool, alt_q: bool, vi: bool) -> &'static str {
    match (caps, alt_q, vi) {
        (true, _, _) => "CapsLock",
        (false, true, _) => "Alt+Q",
        (false, false, true) => "Alt + chuột phải",
        (false, false, false) => "Alt + right click",
    }
}

/// Gợi ý của bước `step` (`None` = đã xong).
pub fn hint(step: usize, vi: bool, trigger: &str) -> Option<String> {
    let n = STEPS - 1;
    let (v, e) = match step {
        0 => {
            return Some(if vi {
                format!("Giữ {trigger} để mở vòng tròn")
            } else {
                format!("Hold {trigger} to open the wheel")
            })
        }
        1 => {
            return Some(if vi {
                format!("1/{n} · Đưa trỏ về tâm ✕ rồi thả {trigger} để hủy")
            } else {
                format!("1/{n} · Point to the center ✕ and release {trigger}")
            })
        }
        2 => (
            "Hất chuột về 1 cánh rồi thả để chạy",
            "Flick toward a petal and release to run it",
        ),
        3 => (
            "Giữ yên trên 1 cánh ~0,2 giây để bung vòng phụ",
            "Rest on a petal ~0.2 s to open its chips",
        ),
        4 => (
            "Cuộn chuột ở tâm để đổi profile",
            "Scroll on the center to switch profile",
        ),
        _ => return None,
    };
    let body = if vi { v } else { e };
    Some(format!("{step}/{n} · {body}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_advance_only_on_the_right_action() {
        let mut s = 0;
        s = advance(s, Event::Ran, true);
        assert_eq!(s, 0, "chưa mở vòng tròn");
        s = advance(s, Event::Opened, true);
        assert_eq!(s, 1);
        s = advance(s, Event::Opened, true);
        assert_eq!(s, 1, "mở lại không tính là hủy");
        for ev in [Event::Cancelled, Event::Ran, Event::SubOpened] {
            s = advance(s, ev, true);
        }
        assert_eq!(s, 4);
        assert!(hint(s, true, "CapsLock").unwrap().contains("profile"));
        s = advance(s, Event::ProfileScrolled, true);
        assert_eq!(s, STEPS);
        assert_eq!(hint(s, true, "CapsLock"), None);
        // Không có profile → bỏ bước cuộn profile.
        assert_eq!(advance(3, Event::SubOpened, false), STEPS);
    }

    #[test]
    fn hints_mention_trigger_and_progress() {
        assert!(hint(0, true, "Alt+Q").unwrap().contains("Alt+Q"));
        assert!(hint(2, false, "x").unwrap().starts_with("2/4"));
        assert_eq!(trigger_name(false, true, true), "Alt+Q");
        assert_eq!(trigger_name(true, true, false), "CapsLock");
        for i in 0..STEPS {
            for vi in [true, false] {
                // Vừa 1 dòng trên dải gợi ý (~420 DIP).
                assert!(hint(i, vi, "CapsLock").unwrap().chars().count() <= 60);
            }
        }
    }
}
