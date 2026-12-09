//! Máy trạng thái cho phím kích hoạt "giữ CapsLock" (logic thuần → test được).
//!
//! - Giữ CapsLock lâu hơn `HOLD_MS` → mở vòng tròn; thả ra → chạy hành động. Đèn CapsLock không đổi.
//! - Bấm nhanh → bật/tắt chữ HOA như bình thường (PieWheel tự gửi lại phím CapsLock khi nhả).
//! - Đang giữ CapsLock mà gõ phím khác (gõ nhanh nối tiếp) → bật/tắt chữ HOA ngay rồi mới
//!   cho phím kia đi qua, để thứ tự chữ không bị đảo.

/// Giữ bao lâu (ms) thì tính là "giữ" thay vì "bấm nhanh".
pub const HOLD_MS: u32 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapsState {
    /// Không giữ CapsLock.
    Idle,
    /// Đang giữ, chưa đủ thời gian để mở.
    Pending,
    /// Đã mở vòng tròn.
    Open,
    /// Đã xử lý như bấm thường (đã bật/tắt chữ HOA), chờ nhả phím.
    Consumed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Cho sự kiện đi tiếp như bình thường.
    Pass,
    /// Nuốt sự kiện.
    Swallow,
    /// Nuốt + bắt đầu đếm giờ `HOLD_MS`.
    SwallowArm,
    /// Nuốt + gửi lại 1 lần bấm CapsLock (bật/tắt chữ HOA).
    SwallowToggle,
    /// Nuốt + báo thả (chạy hành động trên vòng tròn).
    SwallowRelease,
    /// Nuốt phím hiện tại, gửi CapsLock rồi gửi lại đúng phím hiện tại (giữ thứ tự).
    ToggleThenReplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerAction {
    Nothing,
    /// Mở vòng tròn.
    Open,
    /// Không được mở (vd đang fullscreen) → bật/tắt chữ HOA như bình thường.
    Toggle,
}

#[derive(Debug)]
pub struct Caps {
    pub state: CapsState,
}

impl Default for Caps {
    fn default() -> Self {
        Self {
            state: CapsState::Idle,
        }
    }
}

impl Caps {
    pub fn on_caps_down(&mut self) -> KeyAction {
        match self.state {
            CapsState::Idle => {
                self.state = CapsState::Pending;
                KeyAction::SwallowArm
            }
            // Auto-repeat khi đang giữ.
            _ => KeyAction::Swallow,
        }
    }

    pub fn on_caps_up(&mut self) -> KeyAction {
        let prev = self.state;
        self.state = CapsState::Idle;
        match prev {
            CapsState::Idle => KeyAction::Pass,
            CapsState::Pending => KeyAction::SwallowToggle,
            CapsState::Open => KeyAction::SwallowRelease,
            CapsState::Consumed => KeyAction::Swallow,
        }
    }

    /// Một phím khác được nhấn.
    pub fn on_other_key_down(&mut self) -> KeyAction {
        if self.state == CapsState::Pending {
            self.state = CapsState::Consumed;
            KeyAction::ToggleThenReplay
        } else {
            KeyAction::Pass
        }
    }

    /// Hết thời gian `HOLD_MS`. `can_open` = false khi bị chặn (fullscreen, vòng tròn đang mở).
    pub fn on_timer(&mut self, can_open: bool) -> TimerAction {
        if self.state != CapsState::Pending {
            return TimerAction::Nothing;
        }
        if can_open {
            self.state = CapsState::Open;
            TimerAction::Open
        } else {
            self.state = CapsState::Consumed;
            TimerAction::Toggle
        }
    }

    /// Vòng tròn đã đóng bằng cách khác (click, Esc) khi vẫn đang giữ CapsLock.
    pub fn on_wheel_closed(&mut self) {
        if self.state == CapsState::Open {
            self.state = CapsState::Consumed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_tap_toggles_caps() {
        let mut c = Caps::default();
        assert_eq!(c.on_caps_down(), KeyAction::SwallowArm);
        assert_eq!(c.on_caps_up(), KeyAction::SwallowToggle);
        assert_eq!(c.state, CapsState::Idle);
        // Timer đến muộn sau khi đã nhả → không làm gì.
        assert_eq!(c.on_timer(true), TimerAction::Nothing);
    }

    #[test]
    fn hold_opens_and_release_selects() {
        let mut c = Caps::default();
        c.on_caps_down();
        assert_eq!(c.on_caps_down(), KeyAction::Swallow, "auto-repeat bị nuốt");
        assert_eq!(c.on_timer(true), TimerAction::Open);
        assert_eq!(c.on_other_key_down(), KeyAction::Pass);
        assert_eq!(c.on_caps_up(), KeyAction::SwallowRelease);
    }

    #[test]
    fn typing_while_pending_keeps_order() {
        let mut c = Caps::default();
        c.on_caps_down();
        assert_eq!(c.on_other_key_down(), KeyAction::ToggleThenReplay);
        assert_eq!(c.on_other_key_down(), KeyAction::Pass);
        assert_eq!(c.on_timer(true), TimerAction::Nothing);
        assert_eq!(c.on_caps_up(), KeyAction::Swallow, "không bật/tắt lần 2");
    }

    #[test]
    fn blocked_hold_acts_like_normal_caps() {
        let mut c = Caps::default();
        c.on_caps_down();
        assert_eq!(c.on_timer(false), TimerAction::Toggle);
        assert_eq!(c.on_caps_up(), KeyAction::Swallow);
    }

    #[test]
    fn wheel_closed_by_click_then_release_does_nothing() {
        let mut c = Caps::default();
        c.on_caps_down();
        c.on_timer(true);
        c.on_wheel_closed();
        assert_eq!(c.on_caps_up(), KeyAction::Swallow);
    }

    #[test]
    fn up_without_down_passes() {
        let mut c = Caps::default();
        assert_eq!(c.on_caps_up(), KeyAction::Pass);
    }
}
