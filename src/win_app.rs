//! Frontend Windows: Rust + Win32 + Direct2D / DirectComposition / DirectWrite.

use crate::log_line;
use crate::{
    actions, caps, card, config, context, crashlog, geometry, hook, install, island, layout,
    overlay, pin, profiles, renderer, spring, studio, submit_pro, subs, textops, theme, tray,
    tutorial, update, window_ops, worker,
};

use config::AppConfig;
use geometry::{Slot, WINDOW_DIP};
use renderer::{Renderer, WheelView};
use spring::Spring;
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::Instant;
use textops::TextMode;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    KillTimer, LoadCursorW, PeekMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, HTTRANSPARENT,
    HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY, WM_DPICHANGED, WM_NCHITTEST, WM_QUIT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const TIMER_IDLE_TRIM: usize = 1;
const TIMER_CAPS_HOLD: usize = 2;
/// Chế độ dev `--overlay=...`: tự thoát khi overlay + thẻ kết quả đã đóng.
const TIMER_DEV_EXIT: usize = 3;
/// Island nhờ mở SnapLens → chờ chút cho Island thu panel lại rồi mới chụp màn hình.
const TIMER_ISLAND_SNAPLENS: usize = 4;
/// Kiểm tra bản mới: lần đầu sau 45 giây, sau đó mỗi 6 giờ (chỉ gọi mạng khi đã qua 1 ngày).
const TIMER_UPDATE: usize = 5;
const UPDATE_FIRST_MS: u32 = 45_000;
const UPDATE_EVERY_MS: u32 = 6 * 60 * 60 * 1000;
/// Bản mới đã tải nhưng lúc đó đang bận → thử thay lại.
const TIMER_APPLY_UPDATE: usize = 6;
/// Thả trong khoảng này (ms) mà chưa hất → chế độ chạm nhanh.
const TAP_MS: u64 = 300;
/// Sau khi ẩn bao lâu thì giải phóng GPU device + trim RAM (ms).
const IDLE_TRIM_MS: u32 = 20_000;

/// Chip hành động riêng của cánh `slot`, giữ thứ tự trong profile
/// (bỏ hàng `skip` = hàng đang thay cánh chính).
fn custom_items(
    actions: &[profiles::CustomAction],
    slot: Slot,
    skip: Option<usize>,
) -> Vec<subs::SubItem> {
    actions
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            Some(*i) != skip
                && profiles::slot_of(&a.slot) == Some(slot)
                && !a.label.trim().is_empty()
        })
        .map(|(i, a)| subs::SubItem {
            label: a.label.chars().take(14).collect(),
            action: subs::SubAction::Custom(i),
        })
        .collect()
}

/// Hẹn giải phóng RAM (sau khi đóng overlay / thẻ kết quả).
pub(crate) fn schedule_idle_trim() {
    let main = actions::main_hwnd();
    if main != 0 {
        unsafe {
            SetTimer(HWND(main as *mut _), TIMER_IDLE_TRIM, IDLE_TRIM_MS, None);
        }
    }
}

/// Cập nhật cache trạng thái cửa sổ foreground (fullscreen + danh sách loại trừ vẩy chuột phải)
/// trên worker nền — giữ LL hook hoàn toàn không gọi Win32 chặn.
fn refresh_foreground_state(exclude: Vec<String>) {
    let _ = worker::aux().try_submit(move || {
        let fs = window_ops::foreground_is_fullscreen();
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let exe = (!fg.0.is_null())
            .then(|| context::exe_name(fg))
            .flatten();
        let excluded = config::is_right_flick_excluded(exe.as_deref(), &exclude);
        hook::set_foreground_state(fs, excluded);
    });
}

/// Studio vừa lưu cấu hình → nạp lại ngay (phím kích hoạt, ngôn ngữ…).
pub(crate) fn reload_config() {
    with_app(|a| {
        a.cfg = config::load_config();
        a.cfg_mtime = config_mtime();
        if apply_hook_config(&a.cfg) {
            a.accent_changed();
        }
        refresh_foreground_state(a.cfg.right_flick_exclude.clone());
    });
}

/// Màu nhấn vừa đổi (Studio xem trước / hủy) → vẽ lại icon tray, tạo lại renderer.
pub(crate) fn accent_refresh() {
    with_app(|a| a.accent_changed());
}

fn trim_working_set() {
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

fn config_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(config::config_file_path())
        .and_then(|m| m.modified())
        .ok()
}

/// Áp dụng cấu hình phím kích hoạt + màu nhấn. Trả `true` nếu màu nhấn vừa đổi.
fn apply_hook_config(cfg: &AppConfig) -> bool {
    hook::CFG_CAPS.store(cfg.trigger_caps_lock, Ordering::Relaxed);
    hook::CFG_RIGHT_FLICK.store(cfg.right_flick, Ordering::Relaxed);
    hook::CFG_ALT_RIGHT.store(cfg.trigger_alt_right_click, Ordering::Relaxed);
    hook::CFG_ALT_Q.store(cfg.trigger_alt_q, Ordering::Relaxed);
    hook::CFG_FULLSCREEN_GUARD.store(cfg.fullscreen_guard, Ordering::Relaxed);
    island::ENABLED.store(cfg.island_hud, Ordering::Relaxed);
    theme::set_user_accent(theme::parse_hex(&cfg.accent_color))
}

struct App {
    hwnd: HWND,
    cfg: AppConfig,
    renderer: Option<Renderer>,
    visible: bool,
    closing: bool,
    /// Tâm vòng tròn (pixel vật lý trên màn hình).
    center: (i32, i32),
    dpi: f32,
    target: Option<HWND>,
    scale: Spring,
    opacity: Spring,
    hover: [Spring; 8],
    center_hover: Spring,
    current: Option<Slot>,
    pinned: bool,
    target_opacity: u8,
    pin_sub: String,
    last_frame: Instant,
    reduced_motion: bool,
    selected_text: Option<String>,
    selection: Option<std::sync::mpsc::Receiver<Option<String>>>,
    submit_preview_rx: Option<std::sync::mpsc::Receiver<Option<String>>>,
    opened_at: Instant,
    close_from: (Instant, f32, f32),
    sticky: bool,
    taskbar_created: u32,
    /// Loại app của cửa sổ đích → cánh 6h đổi hành động (Nộp bài / Copy link / Format / Kính lúp).
    kind: context::AppKind,
    smart_sub: String,
    text_sub: String,
    /// Thời điểm sửa config.json lần cuối (để tự nạp lại khi người dùng sửa bằng Notepad).
    cfg_mtime: Option<std::time::SystemTime>,
    /// Cánh đang được giữ yên (để bung vòng phụ) + từ lúc nào.
    dwell: Option<(Slot, Instant)>,
    /// Vòng phụ đang mở: cánh + danh sách chip.
    sub_slot: Option<Slot>,
    sub_items: Vec<subs::SubItem>,
    /// Chip đang được trỏ.
    sub_current: Option<usize>,
    sub_open: Spring,
    sub_hover: Vec<Spring>,
    /// Profile đang dùng (chỉ số trong `cfg.profiles`).
    profile: usize,
    /// `--preview-sub`: giữ nguyên hover (không đọc con trỏ) để chụp màn hình vòng phụ.
    frozen: bool,
    /// Hướng dẫn lần đầu đang ở bước nào (`None` = không chạy).
    tutorial: Option<usize>,
}

fn wheel_axis(point: i32, start: i32, end: i32, margin: i32) -> i32 {
    if end - start <= 2 * margin {
        start + (end - start) / 2
    } else {
        point.clamp(start + margin, end - margin)
    }
}

#[test]
fn wheel_centers_only_the_axis_that_cannot_fit() {
    assert_eq!(wheel_axis(-399, -400, 0, 250), -200);
    assert_eq!(wheel_axis(-1079, -1080, 0, 250), -830);
    assert_eq!(wheel_axis(1919, 0, 1920, 250), 1670);
    assert_eq!(wheel_axis(0, 0, 500, 250), 250);
}

impl App {
    fn new(hwnd: HWND, cfg: AppConfig) -> Self {
        let hover_spring = Spring::new(0.0, 520.0, 30.0);
        Self {
            hwnd,
            cfg,
            renderer: None,
            visible: false,
            closing: false,
            center: (0, 0),
            dpi: 96.0,
            target: None,
            scale: Spring::new(0.0, 420.0, 24.0),
            opacity: Spring::new(0.0, 600.0, 46.0),
            hover: [hover_spring; 8],
            center_hover: hover_spring,
            current: None,
            pinned: false,
            target_opacity: 100,
            pin_sub: String::new(),
            last_frame: Instant::now(),
            reduced_motion: false,
            selected_text: None,
            selection: None,
            submit_preview_rx: None,
            opened_at: Instant::now(),
            close_from: (Instant::now(), 1.0, 1.0),
            sticky: false,
            taskbar_created: 0,
            kind: context::AppKind::Other,
            smart_sub: String::new(),
            text_sub: String::new(),
            cfg_mtime: config_mtime(),
            dwell: None,
            sub_slot: None,
            sub_items: Vec::new(),
            sub_current: None,
            sub_open: Spring::new(0.0, 520.0, 34.0),
            sub_hover: Vec::new(),
            frozen: false,
            tutorial: None,
            profile: 0,
        }
    }

    fn k(&self) -> f32 {
        self.dpi / 96.0
    }

    fn phys_size(&self) -> i32 {
        (WINDOW_DIP * self.k()).ceil() as i32
    }

    fn ensure_renderer(&mut self) -> Result<(), String> {
        let phys = self.phys_size() as u32;
        match self.renderer.as_mut() {
            Some(r) if !r.device_lost => {
                r.resize(phys, self.dpi);
                Ok(())
            }
            _ => {
                self.renderer = None;
                self.renderer = Some(Renderer::new(self.hwnd, phys, self.dpi)?);
                Ok(())
            }
        }
    }

    fn refresh_pin_sub(&mut self) {
        self.pin_sub = format!("{}%", self.target_opacity);
    }

    fn text_mode(&self) -> TextMode {
        TextMode::from_index(self.cfg.text_mode)
    }

    fn refresh_text_sub(&mut self) {
        self.text_sub = format!("‹ {} ›", self.text_mode().label(self.cfg.is_vi()));
    }

    /// Nạp lại config.json nếu người dùng vừa sửa.
    fn maybe_reload_config(&mut self) {
        let m = config_mtime();
        if m != self.cfg_mtime {
            self.cfg_mtime = m;
            self.cfg = config::load_config();
            if apply_hook_config(&self.cfg) {
                self.accent_changed();
            }
        }
    }

    /// Màu nhấn vừa đổi → vẽ lại icon tray, tạo lại renderer.
    fn accent_changed(&mut self) {
        tray::refresh_icon(self.hwnd);
        self.renderer = None;
    }

    fn open(&mut self, x: i32, y: i32) {
        let main = self.hwnd.0 as isize;
        let _ = worker::aux().try_submit(move || {
            island::prewarm(HWND(main as *mut _));
        });
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
        }
        self.maybe_reload_config();
        self.target = window_ops::target_at(x, y, self.hwnd);
        self.reduced_motion = unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{
                SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            };
            let mut enabled = windows::Win32::Foundation::BOOL(1);
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some((&mut enabled as *mut windows::Win32::Foundation::BOOL).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
                && !enabled.as_bool()
        };
        self.selected_text = None;
        self.selection = self.target.and_then(|h| {
            let h = h.0 as isize;
            let (tx, rx) = std::sync::mpsc::channel();
            worker::query()
                .try_submit(move || {
                    let _ = tx.send(actions::selected_query(h));
                })
                .then_some(rx)
        });
        self.pinned = self.target.map(window_ops::is_topmost).unwrap_or(false);
        self.target_opacity = self.target.map(window_ops::opacity_percent).unwrap_or(100);
        self.refresh_pin_sub();
        self.refresh_text_sub();
        self.kind = self
            .target
            .map(context::detect)
            .unwrap_or(context::AppKind::Other);
        if island::sync_theme() {
            // Accent / font của Island vừa đổi → vẽ lại icon tray, tạo lại renderer với font mới.
            tray::refresh_icon(self.hwnd);
            self.renderer = None;
        }
        self.reduced_motion |= island::reduce_motion();
        let exe = self.target.and_then(context::exe_name);
        self.profile = profiles::pick(&self.cfg.profiles, self.cfg.active_profile, exe.as_deref());
        let vi = self.cfg.is_vi();
        self.smart_sub = match self.kind {
            context::AppKind::Explorer => actions::submit_preview(&self.cfg).unwrap_or_else(|| {
                if vi {
                    "Chưa cài MSSV"
                } else {
                    "Set ID first"
                }
                .to_string()
            }),
            context::AppKind::Browser => if vi { "Link tab này" } else { "This tab" }.to_string(),
            context::AppKind::Code => "Shift+Alt+F".to_string(),
            context::AppKind::Other => "HEX · px".to_string(),
        };
        // Smart Submit Preview bất đồng bộ qua worker giới hạn: hiện tên file đích + dung lượng / cảnh báo khoá.
        self.submit_preview_rx = if self.kind == context::AppKind::Explorer {
            self.target.and_then(|h| {
                let h = h.0 as isize;
                let cfg = self.cfg.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                worker::query()
                    .try_submit(move || {
                        let _ = tx.send(actions::submit_preview_for_explorer(h, &cfg));
                    })
                    .then_some(rx)
            })
        } else {
            None
        };

        let mon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let (mut dx, mut dy) = (96u32, 96u32);
        unsafe {
            if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
                dx = 96;
            }
        }
        self.dpi = dx.max(96) as f32;

        // Kẹp tâm vào trong màn hình để vòng tròn không bị cắt ở mép.
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut cx, mut cy) = (x, y);
        if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
            let m = mi.rcMonitor;
            // Cả nhãn, chip và hit-test cùng dùng tỷ lệ đã thu nhỏ ở DPI cao.
            let side = (m.right - m.left).min(m.bottom - m.top);
            if side > 0 {
                self.dpi = self.dpi.min(96.0 * side as f32 / WINDOW_DIP);
            }
            let margin = (self.phys_size() + 1) / 2;
            cx = wheel_axis(cx, m.left, m.right, margin);
            cy = wheel_axis(cy, m.top, m.bottom, margin);
        }
        self.center = (cx, cy);

        if let Err(e) = self.ensure_renderer() {
            log_line(&format!("Không tạo được renderer: {e}"));
            hook::set_inactive();
            return;
        }

        self.closing = false;
        self.sticky = false;
        let size = self.phys_size();
        if let Some(renderer) = self.renderer.as_mut() {
            let image = theme::glass_enabled()
                .then(|| crate::capture::wheel_backdrop(cx - size / 2, cy - size / 2, size))
                .flatten();
            renderer.set_backdrop(image);
        }
        self.opened_at = Instant::now();
        self.current = None;
        self.close_sub();
        self.dwell = None;
        self.scale.snap_to(0.85);
        self.scale.target = 1.0;
        self.opacity.snap_to(0.0);
        self.opacity.target = 1.0;
        for h in &mut self.hover {
            h.snap_to(0.0);
        }
        self.center_hover.snap_to(0.0);

        // Vẽ khung đầu (trong suốt) trước khi hiện để không nháy nội dung cũ.
        self.last_frame = Instant::now();
        self.render_frame();
        let size = self.phys_size();
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                cx - size / 2,
                cy - size / 2,
                size,
                size,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        self.visible = true;
        self.tutorial_event(tutorial::Event::Opened);
    }

    fn trigger_name(&self) -> &'static str {
        tutorial::trigger_name(
            self.cfg.trigger_caps_lock,
            self.cfg.trigger_alt_q,
            self.cfg.is_vi(),
        )
    }

    /// Bắt đầu (lại) hướng dẫn: thông báo bước 1, các bước sau hiện ngay trên vòng tròn.
    fn start_tutorial(&mut self) {
        self.tutorial = Some(0);
        let vi = self.cfg.is_vi();
        let body = tutorial::hint(0, vi, self.trigger_name()).unwrap_or_default();
        let title = if vi {
            "Hướng dẫn PieWheel"
        } else {
            "PieWheel tour"
        };
        actions::notify(self.hwnd.0 as isize, title, body, false);
    }

    /// Ghi nhận thao tác cho hướng dẫn. Bước đổi lúc vòng tròn đã đóng → báo bước kế bằng
    /// thông báo (lúc mở lại, gợi ý cũng hiện ở mép trên vòng tròn).
    fn tutorial_event(&mut self, ev: tutorial::Event) {
        let Some(step) = self.tutorial else {
            return;
        };
        let next = tutorial::advance(step, ev, !self.cfg.profiles.is_empty());
        if next == step {
            return;
        }
        let vi = self.cfg.is_vi();
        let main = self.hwnd.0 as isize;
        if next >= tutorial::STEPS {
            self.tutorial = None;
            let (title, body) = if vi {
                (
                    "Xong hướng dẫn 🎉",
                    "Gắn hành động riêng / thay cánh chính (★) ở Studio → Profiles.",
                )
            } else {
                (
                    "Tour complete 🎉",
                    "Add your own actions or replace petals (★) in Studio → Profiles.",
                )
            };
            actions::notify(main, title, body.to_string(), false);
            return;
        }
        self.tutorial = Some(next);
        if matches!(ev, tutorial::Event::Cancelled | tutorial::Event::Ran) {
            let hint = tutorial::hint(next, vi, self.trigger_name()).unwrap_or_default();
            let body = if vi {
                format!("Mở lại vòng tròn ({}) → {hint}", self.trigger_name())
            } else {
                format!("Open the wheel again ({}) → {hint}", self.trigger_name())
            };
            let title = if vi { "Tốt lắm!" } else { "Nice!" };
            actions::notify(main, title, body, false);
        }
    }

    fn begin_close(&mut self) {
        hook::set_inactive();
        hook::caps_wheel_closed();
        self.close_from = (Instant::now(), self.scale.value, self.opacity.value);
        self.closing = true;
        self.opacity.target = 0.0;
        self.scale.target = 0.9;
    }

    fn hide_now(&mut self) {
        if let Some(r) = self.renderer.as_mut() {
            r.clear();
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            SetTimer(self.hwnd, TIMER_IDLE_TRIM, IDLE_TRIM_MS, None);
        }
        if let Some(r) = self.renderer.as_mut() {
            r.set_backdrop(None);
        }
        self.visible = false;
        self.closing = false;
        self.target = None;
    }

    fn release(&mut self, number: Option<Slot>) {
        if !self.visible || self.closing {
            hook::set_inactive();
            return;
        }
        self.update_hover();
        let chosen = number.or(self.current);
        // Thả quá nhanh khi chưa hất (touchpad chạm 2 ngón, bấm nhanh Alt+Q)
        // → giữ vòng tròn mở, rê chuột tới cánh rồi click trái để chọn.
        // (Giữ CapsLock / Vẩy chuột phải không cần sticky: thả ở tâm = hủy.)
        if !self.sticky
            && hook::source() != hook::Source::Caps as u8
            && hook::source() != hook::Source::Flick as u8
            && chosen.is_none()
            && self.opened_at.elapsed() < std::time::Duration::from_millis(TAP_MS)
        {
            self.sticky = true;
            hook::set_sticky();
            return;
        }
        // Đang trỏ vào chip của vòng phụ → chạy hành động con.
        let chip = self
            .sub_slot
            .zip(self.sub_current)
            .and_then(|(_, i)| self.sub_items.get(i))
            .map(|it| it.action);
        self.begin_close();
        self.tutorial_event(if chip.is_some() || chosen.is_some() {
            tutorial::Event::Ran
        } else {
            tutorial::Event::Cancelled
        });
        if let Some(a) = chip.filter(|_| number.is_none()) {
            self.close_sub();
            self.run_sub(a);
            return;
        }
        self.close_sub();
        let Some(slot) = chosen else { return };
        let main = self.hwnd.0 as isize;
        // Cánh chính đã được thay bằng hành động riêng của profile → chạy hành động đó.
        if let Some((_, act)) = profiles::main_action(&self.cfg.profiles, self.profile, slot) {
            let act = act.clone();
            let t = self
                .target
                .filter(|t| window_ops::is_valid(*t))
                .map(|h| h.0 as isize);
            let explorer = self.kind == context::AppKind::Explorer;
            actions::spawn_custom(main, t, explorer, act, self.cfg.is_vi());
            return;
        }
        // SnapLens / kính lúp: ẩn vòng tròn ngay (không chờ hiệu ứng mờ dần) để nó không
        // lọt vào ảnh chụp màn hình, rồi mở overlay khoanh vùng.
        let lens_mode = match slot {
            Slot::SnapLens => Some(overlay::Mode::Lens),
            Slot::Smart if self.kind == context::AppKind::Other => Some(overlay::Mode::Pick),
            _ => None,
        };
        if let Some(mode) = lens_mode {
            self.hide_now();
            unsafe {
                let _ = DwmFlush();
            }
            if let Err(e) = overlay::start(mode, self.cfg.is_vi()) {
                log_line(&format!("SnapLens: {e}"));
            }
            return;
        }
        // Cánh không cần cửa sổ đích.
        if slot == Slot::TextTools {
            actions::spawn_text(main, self.text_mode(), self.cfg.is_vi());
            return;
        }
        if slot == Slot::Island {
            self.run_sub(subs::SubAction::DocumentSearch);
            return;
        }
        if slot == Slot::History {
            self.run_sub(subs::SubAction::LensHistory);
            return;
        }
        let Some(target) = self.target.filter(|t| window_ops::is_valid(*t)) else {
            return;
        };
        match slot {
            Slot::Pin => {
                self.pinned = window_ops::toggle_pin(target);
            }
            Slot::SnapLeft => window_ops::snap(target, layout::Side::Left),
            Slot::SnapRight => window_ops::snap(target, layout::Side::Right),
            Slot::Smart => match self.kind {
                context::AppKind::Explorer if actions::submit_preview(&self.cfg).is_none() => {
                    // Chưa có MSSV → mở Studio để điền trước.
                    studio::open();
                }
                context::AppKind::Explorer => {
                    actions::spawn_submit(main, target.0 as isize, self.cfg.clone());
                }
                context::AppKind::Browser => {
                    actions::spawn_browser_link(main, target.0 as isize, self.cfg.is_vi(), false);
                }
                context::AppKind::Code => actions::spawn_code_format(target.0 as isize),
                context::AppKind::Other => {}
            },
            _ => {}
        }
    }

    fn wheel(&mut self, delta: i16) {
        if !self.visible || self.closing {
            return;
        }
        if self.current.is_none() && !self.cfg.profiles.is_empty() {
            // Cuộn ở tâm → đổi profile (nhớ lại cho lần sau).
            let n = self.cfg.profiles.len();
            self.profile = if delta > 0 {
                (self.profile + n - 1) % n
            } else {
                (self.profile + 1) % n
            };
            self.cfg.active_profile = self.profile;
            let _ = config::save_config(&self.cfg);
            self.cfg_mtime = config_mtime();
            self.center_hover.velocity += 6.0;
            self.tutorial_event(tutorial::Event::ProfileScrolled);
            return;
        }
        // Cánh đã thay bằng hành động riêng → không cuộn đổi chế độ / độ mờ.
        if self
            .current
            .is_some_and(|c| profiles::main_action(&self.cfg.profiles, self.profile, c).is_some())
        {
            return;
        }
        if self.current == Some(Slot::TextTools) {
            // Cuộn trên cánh 10h → đổi chế độ Text Tools.
            let n = TextMode::ALL.len();
            let cur = self.text_mode().index();
            self.cfg.text_mode = if delta > 0 {
                (cur + n - 1) % n
            } else {
                (cur + 1) % n
            };
            self.refresh_text_sub();
            let _ = config::save_config(&self.cfg);
            self.cfg_mtime = config_mtime();
            self.hover[Slot::TextTools.index()].velocity += 6.0;
            return;
        }
        if self.current != Some(Slot::Pin) {
            return;
        }
        let Some(target) = self.target else {
            return;
        };
        let steps = if delta > 0 { 1 } else { -1 };
        self.target_opacity = window_ops::next_opacity(
            self.target_opacity,
            steps,
            self.cfg.opacity_step,
            self.cfg.opacity_min,
        );
        window_ops::set_opacity(target, self.target_opacity);
        self.refresh_pin_sub();
        // Nảy nhẹ cánh 12h để phản hồi thao tác cuộn.
        self.hover[Slot::Pin.index()].velocity += 6.0;
    }

    fn sector_angle(&self, slot: Slot) -> f32 {
        let position = self
            .cfg
            .wheel_order
            .iter()
            .position(|&i| i == slot.index())
            .unwrap_or(slot.index());
        Slot::ALL[position].angle()
    }

    fn update_hover(&mut self) {
        if self.frozen {
            return;
        }
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return;
        }
        let k = self.k();
        let dx = (p.x - self.center.0) as f32 / k;
        let dy = (p.y - self.center.1) as f32 / k;
        let main = geometry::hit_test(dx, dy).map(|s| Slot::ALL[self.cfg.wheel_order[s.index()]]);

        if let Some(s) = self.sub_slot {
            let hit = geometry::sub_hit(dx, dy, self.sector_angle(s), self.sub_items.len());
            if hit.is_some() {
                self.current = Some(s);
                self.sub_current = hit;
                return;
            }
            self.sub_current = None;
            if main != Some(s) {
                // Rời sang cánh khác → đóng vòng phụ, bắt đầu đếm giữ yên cho cánh mới.
                self.close_sub();
                self.dwell = main.map(|m| (m, Instant::now()));
            }
            self.current = main;
            return;
        }

        self.current = main;
        let (dwell_slot, dwell_ms) = match self.dwell {
            Some((d, t)) if Some(d) == main => (Some(d), t.elapsed().as_millis() as u64),
            _ => {
                self.dwell = main.map(|c| (c, Instant::now()));
                (main, 0)
            }
        };
        if !self.closing {
            match geometry::sub_open_trigger(
                dx,
                dy,
                main,
                dwell_slot,
                dwell_ms,
                self.cfg.sub_flick,
            ) {
                geometry::SubTrigger::Dwell(c) => self.open_sub(c),
                geometry::SubTrigger::FlickThrough(c) => {
                    // Đã kiểm tra không có vòng phụ cho cánh này ở lần trước thì bỏ qua.
                    let blocked = self
                        .dwell
                        .is_some_and(|(d, t)| d == c && t > Instant::now());
                    if !blocked {
                        self.open_sub(c);
                        if self.sub_slot == Some(c) {
                            self.sub_current = geometry::sub_hit(
                                dx,
                                dy,
                                self.sector_angle(c),
                                self.sub_items.len(),
                            );
                        }
                    }
                }
                geometry::SubTrigger::None => {}
            }
        }
    }

    fn open_sub(&mut self, slot: Slot) {
        let has_target = self.target.is_some();
        let builtin = subs::items_for(slot, self.kind, self.cfg.is_vi())
            .into_iter()
            .filter(|it| has_target || !subs::needs_target(it.action));
        let custom = self
            .cfg
            .profiles
            .get(self.profile)
            .map(|p| {
                let skip =
                    profiles::main_action(&self.cfg.profiles, self.profile, slot).map(|(i, _)| i);
                custom_items(&p.actions, slot, skip)
            })
            .unwrap_or_default();
        // Cánh 2h dành vị trí đầu cho tìm tài liệu khi profile bật tính năng này.
        // Các chip riêng tiếp theo, cuối cùng là hành động có sẵn (tổng tối đa 6).
        let mut items = custom;
        if slot == Slot::SnapLens
            && self
                .cfg
                .profiles
                .get(self.profile)
                .is_some_and(profiles::Profile::has_document_search)
        {
            items.insert(
                0,
                subs::SubItem {
                    label: if self.cfg.is_vi() {
                        "Tìm tài liệu"
                    } else {
                        "Find docs"
                    }
                    .into(),
                    action: subs::SubAction::SelectedSearch,
                },
            );
        }
        items.extend(builtin);
        if slot == Slot::Island {
            if let Some(value) = self.selection.as_ref().and_then(|rx| rx.try_recv().ok()) {
                self.selected_text = value.filter(|s| !s.is_empty());
            }
            if let Some(text) = self.selected_text.as_ref() {
                let prefix = if self.cfg.is_vi() { "Tìm" } else { "Find" };
                items.retain(|i| i.action != subs::SubAction::SelectedSearch);
                items.insert(
                    0,
                    subs::SubItem {
                        action: subs::SubAction::SelectedSearch,
                        label: format!("{prefix} ‘{}’", text.chars().take(8).collect::<String>()),
                    },
                );
            }
        }
        items.truncate(6);
        // Island không có phím tắt toàn máy → Ghi chú nhanh / Tắt mic mở từ cánh 6h
        // (xếp sau hành động riêng của profile, chỉ dùng chỗ còn trống).
        if slot == Slot::Smart && island::running() {
            let room = 6usize.saturating_sub(items.len());
            items.extend(subs::island_items(self.cfg.is_vi()).into_iter().take(room));
        }
        if items.is_empty() {
            // Không có vòng phụ → không thử lại cho tới khi đổi cánh.
            self.dwell = Some((slot, Instant::now() + std::time::Duration::from_secs(3600)));
            return;
        }
        let spring = Spring::new(0.0, 520.0, 30.0);
        self.sub_hover = vec![spring; items.len()];
        self.sub_items = items;
        self.sub_slot = Some(slot);
        self.sub_current = None;
        self.sub_open.snap_to(0.0);
        self.sub_open.target = 1.0;
        self.tutorial_event(tutorial::Event::SubOpened);
    }

    fn close_sub(&mut self) {
        self.sub_slot = None;
        self.sub_items.clear();
        self.sub_hover.clear();
        self.sub_current = None;
        self.sub_open.snap_to(0.0);
    }

    /// Chạy hành động của chip vòng phụ.
    fn run_sub(&mut self, a: subs::SubAction) {
        use subs::SubAction::*;
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_OEM_3, VK_P, VK_SHIFT};
        let main = self.hwnd.0 as isize;
        let vi = self.cfg.is_vi();
        let target = self.target.filter(|t| window_ops::is_valid(*t));
        let t = target.map(|h| h.0 as isize);
        match a {
            Text(m) => actions::spawn_text(main, m, vi),
            LensPin | Magnifier => {
                self.hide_now();
                unsafe {
                    let _ = DwmFlush();
                }
                let r = if a == LensPin {
                    overlay::start_pin(vi)
                } else {
                    overlay::start(overlay::Mode::Pick, vi)
                };
                if let Err(e) = r {
                    log_line(&format!("SnapLens: {e}"));
                }
            }
            SubmitLog => {
                self.hide_now();
                studio::open_history();
            }
            LensHistory => {
                self.hide_now();
                card::show_history(self.center, vi);
            }
            DocumentSearch | SelectedSearch => {
                actions::spawn_document_search(
                    main,
                    if a == SelectedSearch { t } else { None },
                    if a == SelectedSearch {
                        self.selected_text.clone()
                    } else {
                        None
                    },
                    vi,
                );
            }
            IslandNote | IslandMic => {
                let c = if a == IslandNote {
                    island::Command::QuickCapture
                } else {
                    island::Command::MicMute
                };
                self.hide_now();
                if !island::command(self.hwnd, c) {
                    log_line("Island không nhận lệnh (chưa chạy hoặc bản cũ)");
                }
            }
            Custom(i) => {
                if let Some(act) = self
                    .cfg
                    .profiles
                    .get(self.profile)
                    .and_then(|p| p.actions.get(i))
                {
                    let explorer = self.kind == context::AppKind::Explorer;
                    actions::spawn_custom(main, t, explorer, act.clone(), vi);
                }
            }
            _ => {
                let (Some(h), Some(t)) = (target, t) else {
                    return;
                };
                match a {
                    Opacity(p) => {
                        window_ops::set_opacity(h, p);
                        self.target_opacity = p;
                    }
                    Maximize => window_ops::toggle_maximize(h),
                    Place(p) => window_ops::place(h, p),
                    Minimize => window_ops::minimize(h),
                    CodePalette => actions::spawn_keys(t, vec![VK_CONTROL, VK_SHIFT], VK_P),
                    CodeTerminal => actions::spawn_keys(t, vec![VK_CONTROL], VK_OEM_3),
                    ExplorerCopyPath => actions::spawn_explorer_copy_path(main, t, vi),
                    ExplorerTerminal => actions::spawn_explorer_terminal(main, t, vi),
                    BrowserMdLink => actions::spawn_browser_link(main, t, vi, true),
                    _ => {}
                }
            }
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32();
        self.last_frame = now;

        if !self.closing {
            self.update_hover();
            if let Some(rx) = self.submit_preview_rx.as_ref() {
                if let Ok(preview) = rx.try_recv() {
                    if let Some(sub) = preview {
                        self.smart_sub = sub;
                    }
                    self.submit_preview_rx = None;
                }
            }
        }
        for (i, slot) in Slot::ALL.iter().enumerate() {
            self.hover[i].target = if self.current == Some(*slot) {
                1.0
            } else {
                0.0
            };
            self.hover[i].step(dt);
        }
        self.center_hover.target = if self.current.is_none() { 1.0 } else { 0.0 };
        self.center_hover.step(dt);
        if self.closing {
            let (since, scale, opacity) = self.close_from;
            let t = (since.elapsed().as_secs_f32() / 0.090).min(1.0);
            self.opacity.value = opacity * (1.0 - t);
            self.scale.value = scale + (0.9 - scale) * t;
        } else {
            let t = (self.opened_at.elapsed().as_secs_f32() / 0.120).min(1.0);
            let ease = 1.0 - (1.0 - t).powi(3);
            self.opacity.value = ease;
            self.scale.value = 0.85 + 0.15 * ease;
        }
        if self.reduced_motion {
            self.scale.value = 1.0;
            self.sub_open.snap_to(self.sub_open.target);
        } else {
            self.sub_open.step(dt);
        }
        for (i, h) in self.sub_hover.iter_mut().enumerate() {
            h.target = if self.sub_current == Some(i) {
                1.0
            } else {
                0.0
            };
            h.step(dt);
        }
        let chips: Vec<renderer::Chip> = match self.sub_slot {
            Some(s) => geometry::chip_angles(self.sector_angle(s), self.sub_items.len())
                .into_iter()
                .zip(self.sub_items.iter().zip(&self.sub_hover))
                .map(|(angle, (it, h))| renderer::Chip {
                    label: &it.label,
                    angle,
                    hover: h.value,
                })
                .collect(),
            None => Vec::new(),
        };

        let vi = self.cfg.is_vi();
        let mut labels = [""; 8];
        let mut subs: [Option<&str>; 8] = [None; 8];
        let has_target = self.target.is_some();
        let available: [bool; 8] = std::array::from_fn(|i| match Slot::ALL[i] {
            Slot::Pin | Slot::SnapLeft | Slot::SnapRight => has_target,
            Slot::Island | Slot::History | Slot::TextTools | Slot::Smart | Slot::SnapLens => true,
        });
        for (i, slot) in Slot::ALL.iter().enumerate() {
            labels[i] = match slot {
                Slot::Pin if self.pinned => theme::unpin_label(vi),
                Slot::Smart => theme::smart_label(self.kind, vi),
                _ => theme::slot_label(*slot, vi),
            };
        }
        let icons: [&str; 8] = std::array::from_fn(|i| match Slot::ALL[i] {
            Slot::Smart => theme::smart_icon(self.kind),
            s => theme::slot_icon(s),
        });
        if self.current == Some(Slot::Island) {
            subs[Slot::Island.index()] = Some(if vi {
                "Tìm tài liệu"
            } else {
                "Find documents"
            });
        }
        subs[Slot::SnapLens.index()] = Some("OCR · QR");
        subs[Slot::Smart.index()] = Some(self.smart_sub.as_str());
        subs[Slot::TextTools.index()] = Some(self.text_sub.as_str());
        if has_target {
            subs[Slot::Pin.index()] = Some(self.pin_sub.as_str());
        }
        let mut icons = icons;
        let mut available = available;
        let mut pinned = self.pinned;
        for (i, slot) in Slot::ALL.iter().enumerate() {
            if let Some((_, a)) = profiles::main_action(&self.cfg.profiles, self.profile, *slot) {
                labels[i] = a.label.as_str();
                icons[i] = theme::kind_icon(&a.kind);
                subs[i] = None;
                available[i] = true;
                if *slot == Slot::Pin {
                    pinned = false;
                }
            }
        }
        let hint = self
            .tutorial
            .and_then(|st| tutorial::hint(st, vi, self.trigger_name()))
            .or_else(|| {
                self.dwell
                    .filter(|(slot, t)| {
                        Some(*slot) == self.current && t.elapsed().as_millis() >= 250
                    })
                    .map(|(slot, _)| {
                        format!(
                            "{} · {}",
                            labels[slot.index()],
                            if vi {
                                "Thả để chọn"
                            } else {
                                "Release to select"
                            }
                        )
                    })
            });
        let view = WheelView {
            reduced_motion: self.reduced_motion,
            order: self.cfg.wheel_order,
            scale: self.scale.value,
            opacity: self.opacity.value,
            hover: std::array::from_fn(|i| self.hover[i].value),
            center_hover: self.center_hover.value,
            labels,
            icons,
            chips: &chips,
            center_label: self.cfg.profiles.get(self.profile).map(|p| p.name.as_str()),
            chips_open: self.sub_open.value,
            sublabels: subs,
            pinned,
            available,
            hint: hint.as_deref(),
        };
        let mut lost = false;
        if let Some(r) = self.renderer.as_mut() {
            r.draw(&view);
            lost = r.device_lost;
        }
        if lost {
            log_line("GPU device lost → tạo lại renderer");
            self.renderer = None;
            if self.ensure_renderer().is_err() {
                self.begin_close();
                self.hide_now();
                return;
            }
        }
        if self.closing && self.opacity.value < 0.03 {
            self.hide_now();
        }
    }

    fn idle_trim(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_IDLE_TRIM);
        }
        if !self.visible {
            self.renderer = None;
            trim_working_set();
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Chạy `f` với App nếu đang không bị mượn (tránh panic khi message lồng nhau).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        WM_DPICHANGED => return LRESULT(0), // tự quản lý kích thước theo DPI
        hook::PW_OPEN => {
            if with_app(|a| a.cfg.fullscreen_guard).unwrap_or(false)
                && window_ops::foreground_is_fullscreen()
            {
                if let Some(exclude) = with_app(|a| a.cfg.right_flick_exclude.clone()) {
                    refresh_foreground_state(exclude);
                }
                hook::set_inactive();
                return LRESULT(0);
            }
            hook::send_mask_key();
            let (x, y) = hook::unpack_point(lparam.0);
            log_line(&format!(
                "Mở vòng tròn tại ({x}, {y}), nguồn = {}",
                wparam.0
            ));
            with_app(|a| a.open(x, y));
            return LRESULT(0);
        }
        hook::PW_NUMBER => {
            with_app(|a| {
                if let Some(&i) = a.cfg.wheel_order.get(wparam.0) {
                    a.release(Some(Slot::ALL[i]));
                }
            });
            return LRESULT(0);
        }
        hook::PW_RELEASE => {
            with_app(|a| a.release(None));
            return LRESULT(0);
        }
        hook::PW_CANCEL => {
            with_app(|a| {
                if a.visible {
                    a.begin_close();
                } else {
                    hook::set_inactive();
                }
            });
            return LRESULT(0);
        }
        hook::PW_WHEEL => {
            let delta = wparam.0 as u16 as i16;
            with_app(|a| a.wheel(delta));
            return LRESULT(0);
        }
        hook::PW_CAPS_ARM => {
            SetTimer(hwnd, TIMER_CAPS_HOLD, caps::HOLD_MS, None);
            return LRESULT(0);
        }
        hook::PW_FG_CHANGED => {
            hook::ack_foreground_refresh();
            if let Some(exclude) = with_app(|a| a.cfg.right_flick_exclude.clone()) {
                refresh_foreground_state(exclude);
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_CAPS_HOLD => {
            let _ = KillTimer(hwnd, TIMER_CAPS_HOLD);
            match hook::caps_timer(hook::can_open_now()) {
                caps::TimerAction::Open => {
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    hook::set_active(hook::Source::Caps);
                    log_line(&format!(
                        "Mở vòng tròn tại ({}, {}), nguồn = CapsLock",
                        p.x, p.y
                    ));
                    with_app(|a| a.open(p.x, p.y));
                }
                caps::TimerAction::Toggle => hook::send_caps_toggle(),
                caps::TimerAction::Nothing => {}
            }
            return LRESULT(0);
        }
        actions::PW_NOTIFY => {
            if lparam.0 != 0 {
                let n = Box::from_raw(lparam.0 as *mut actions::Notice);
                // Ưu tiên hiện trên Dynamic Island; Island không chạy/không nhận → balloon tray.
                let island = with_app(|a| a.cfg.island_hud).unwrap_or(false)
                    && island::send(hwnd, &n.title, &n.body, n.error);
                if !island {
                    tray::balloon(hwnd, &n.title, &n.body, n.error);
                }
                if n.error {
                    log_line(&format!("{}: {}", n.title, n.body));
                }
            }
            return LRESULT(0);
        }
        actions::PW_CARD => {
            if lparam.0 != 0 {
                let data = Box::from_raw(lparam.0 as *mut card::CardData);
                let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
                card::show(*data, vi);
                schedule_idle_trim();
            }
            return LRESULT(0);
        }
        WM_COPYDATA => {
            use windows::Win32::System::DataExchange::COPYDATASTRUCT;
            let cds = lparam.0 as *const COPYDATASTRUCT;
            if cds.is_null() {
                return LRESULT(0);
            }
            let cds = &*cds;
            if cds.dwData != island::MAGIC || cds.lpData.is_null() || cds.cbData > 4096 {
                return LRESULT(0);
            }
            let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
            return match island::parse_request(bytes) {
                Some(island::Request::SnapLens) => {
                    // Trả lời ngay (Island đang chờ), chụp sau ~180ms khi panel Island đã thu lại.
                    let _ = SetTimer(hwnd, TIMER_ISLAND_SNAPLENS, 180, None);
                    LRESULT(1)
                }
                None => LRESULT(0),
            };
        }
        WM_TIMER if wparam.0 == TIMER_ISLAND_SNAPLENS => {
            let _ = KillTimer(hwnd, TIMER_ISLAND_SNAPLENS);
            log_line("Island yêu cầu mở SnapLens");
            let vi = with_app(|a| {
                if a.visible {
                    a.hide_now();
                }
                a.cfg.is_vi()
            })
            .unwrap_or(true);
            if let Err(e) = overlay::start(overlay::Mode::Lens, vi) {
                log_line(&format!("SnapLens (Island): {e}"));
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_DEV_EXIT => {
            if !overlay::is_open() && !card::is_open() && !studio::is_open() && pin::count() == 0 {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_IDLE_TRIM => {
            with_app(|a| a.idle_trim());
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_UPDATE => {
            SetTimer(hwnd, TIMER_UPDATE, UPDATE_EVERY_MS, None);
            let due = with_app(|a| {
                update::due(
                    a.cfg.check_updates,
                    a.cfg.update_checked_at,
                    update::now_secs(),
                )
            })
            .unwrap_or(false);
            update::cleanup();
            if due {
                update::spawn_check(hwnd.0 as isize, update::Mode::Auto);
            }
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_APPLY_UPDATE => {
            let _ = KillTimer(hwnd, TIMER_APPLY_UPDATE);
            try_apply_update(hwnd);
            return LRESULT(0);
        }
        install::PW_ACTIVATE => {
            studio::open();
            return LRESULT(0);
        }
        update::PW_UPDATE_READY => {
            if lparam.0 != 0 {
                let st = Box::from_raw(lparam.0 as *mut update::Staged);
                on_update_ready(hwnd, *st);
            }
            return LRESULT(0);
        }
        update::PW_UPDATE => {
            if lparam.0 != 0 {
                let out = Box::from_raw(lparam.0 as *mut update::Outcome);
                on_update_result(hwnd, *out);
            }
            return LRESULT(0);
        }
        tray::WM_TRAY => {
            let ev = (lparam.0 & 0xffff) as u32;
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
                match tray::show_menu(hwnd, vi) {
                    tray::CMD_QUIT => {
                        let _ = DestroyWindow(hwnd);
                    }
                    tray::CMD_CONFIG => tray::open_config(),
                    tray::CMD_STUDIO => studio::open(),
                    tray::CMD_ABOUT => {
                        let exe = std::env::current_exe().unwrap_or_default();
                        let position = with_app(|a| {
                            a.cfg
                                .wheel_order
                                .iter()
                                .position(|&i| i == Slot::Island.index())
                        })
                        .flatten();
                        let position = position.map(|i| (i + 1).to_string()).unwrap_or_default();
                        let ready = island::prewarm(hwnd);
                        let label = match (ready, vi) {
                            (true, true) => "Island đã nhận yêu cầu tìm kiếm.",
                            (true, false) => "Island supports document search.",
                            (false, true) => "Mở Dynamic Island v1.8.0 trở lên để kết nối.",
                            (false, false) => "Start Dynamic Island v1.8.0 or later to connect.",
                        };
                        let wheel = if vi {
                            "Vị trí cánh Island (1–8)"
                        } else {
                            "Island sector (1–8)"
                        };
                        let msg = format!(
                            "PieWheel {}\n{}\n{}: {}\n{}",
                            env!("CARGO_PKG_VERSION"),
                            exe.display(),
                            wheel,
                            position,
                            label
                        );
                        if ready {
                            install::info(&msg, false);
                        } else {
                            let question = if vi {
                                "Mở trang tải Dynamic Island?"
                            } else {
                                "Open the Dynamic Island downloads page?"
                            };
                            if install::ask(&format!("{msg}\n\n{question}")) {
                                unsafe {
                                    windows::Win32::UI::Shell::ShellExecuteW(hwnd,w!("open"),w!("https://github.com/thanhlampro1012/Dynamic-Island-Windows/releases/latest"),None,None,windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
                                }
                            }
                        }
                    }
                    tray::CMD_TUTORIAL => {
                        with_app(|a| a.start_tutorial());
                    }
                    tray::CMD_LOG => studio::open_history(),
                    tray::CMD_SUBMITTED => {
                        if let Some(d) = submit_pro::last_folder(&submit_pro::log_path()) {
                            tray::open_folder(&d);
                        }
                    }
                    tray::CMD_UPDATE => update::spawn_check(hwnd.0 as isize, update::Mode::Manual),
                    tray::CMD_INSTALL => match install::install(false) {
                        Ok(exe) => {
                            if install::launch(&exe, &["--wait", "--installed"]).is_ok() {
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                        Err(e) => install::info(&e, true),
                    },
                    tray::CMD_APPLOG => {
                        log_line(&format!("Mở nhật ký (v{})", env!("CARGO_PKG_VERSION")));
                        tray::open_in_notepad(&config::app_data_dir().join("piewheel.log"));
                    }
                    tray::CMD_EXPORT => tray::export_profiles(hwnd, vi),
                    tray::CMD_IMPORT if tray::import_profiles(hwnd, vi) => reload_config(),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            hook::uninstall();
            tray::remove(hwnd);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    // Explorer khởi động lại → thêm lại icon tray.
    let tb = with_app(|a| a.taskbar_created).unwrap_or(0);
    if tb != 0 && msg == tb {
        tray::add(hwnd);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_window() -> Result<HWND, String> {
    unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let class = w!("PieWheelOverlay");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW thất bại".into());
        }
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_TRANSPARENT
                | WS_EX_NOACTIVATE,
            class,
            w!("PieWheel"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW: {e}"))
    }
}

fn dispatch(msg: &MSG) {
    // Studio: Tab / Enter / Esc giữa các ô nhập.
    if studio::pre_translate(msg) {
        return;
    }
    unsafe {
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

/// Vòng lặp chính: khi vòng tròn hiện thì render theo vsync (60–144Hz),
/// khi ẩn thì ngủ hẳn trong `GetMessageW` (0% CPU/GPU).
fn run_loop(self_test_frames: Option<u32>) -> i32 {
    let mut msg = MSG::default();
    let mut frames = 0u32;
    loop {
        let visible = with_app(|a| a.visible).unwrap_or(false);
        if visible {
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return msg.wParam.0 as i32;
                    }
                    dispatch(&msg);
                }
            }
            with_app(|a| {
                if a.visible {
                    a.render_frame();
                }
            });
            if let Some(limit) = self_test_frames {
                frames += 1;
                if frames == limit / 2 {
                    with_app(|a| a.begin_close());
                }
                if frames >= limit {
                    return 0;
                }
            }
        } else {
            if self_test_frames.is_some() {
                return if frames > 0 { 0 } else { 3 };
            }
            unsafe {
                let r = GetMessageW(&mut msg, None, 0, 0);
                if r.0 <= 0 {
                    return msg.wParam.0 as i32;
                }
                dispatch(&msg);
            }
        }
    }
}

/// `--self-test`: mở vòng tròn ở giữa màn hình chính, render ~120 khung, đóng và thoát.
/// Dùng cho smoke-test tự động (exit code 0 = OK).
fn self_test(hwnd: HWND, preview_sub: bool) -> i32 {
    let mut ok = false;
    with_app(|a| {
        let (sw, sh) = unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
            };
            (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
        };
        hook::set_active(hook::Source::Mouse);
        a.open(sw / 2, sh / 2);
        if preview_sub {
            // `--preview-sub=6h` → vòng phụ cánh 6h (có chip Island nếu Island đang chạy).
            // `--preview-sub=9h` / `=2h`: chip snap 1/3 · 2/3 / lịch sử SnapLens;
            // `--preview-sub=tour`: kèm dải gợi ý hướng dẫn (bước vòng phụ).
            let arg = |v: &str| std::env::args().any(|x| x == v);
            let slot = if arg("--preview-sub=6h") {
                Slot::Smart
            } else if arg("--preview-sub=9h") {
                Slot::SnapLeft
            } else if arg("--preview-sub=2h") {
                Slot::SnapLens
            } else {
                Slot::TextTools
            };
            if arg("--preview-sub=tour") {
                a.tutorial = Some(3);
            }
            a.frozen = true;
            a.current = Some(slot);
            a.open_sub(slot);
            a.sub_current = Some(1);
        }
        ok = a.visible && a.renderer.is_some();
    });
    if !ok {
        log_line("self-test: không mở được vòng tròn");
        return 2;
    }
    // Preview: ~3 giây ở 60Hz rồi đóng (đủ thời gian chụp màn hình).
    let code = run_loop(Some(if preview_sub { 360 } else { 120 }));
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    log_line(&format!("self-test kết thúc, code = {code}"));
    code
}

thread_local! {
    /// Bản mới đã tải xong nhưng đang bận (vòng tròn / Studio / ảnh ghim mở) → chờ rảnh mới thay.
    static PENDING_UPDATE: RefCell<Option<(update::Release, std::path::PathBuf)>> = const { RefCell::new(None) };
}

fn is_update_busy(studio: bool, overlay: bool, card: bool, pins: usize, wheel: bool) -> bool {
    studio || overlay || card || pins > 0 || wheel
}

fn open_releases_page() {
    let url = windows::core::HSTRING::from(update::releases_url());
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            w!("open"),
            &url,
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

/// Kết quả kiểm tra bản mới (chạy trên thread chính).
fn on_update_result(hwnd: HWND, out: update::Outcome) {
    let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
    let main = hwnd.0 as isize;
    let cur = update::current_version();
    let t = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    let manual = out.mode == update::Mode::Manual;
    let rel = match out.latest {
        Ok(r) => r,
        Err(e) => {
            log_line(&format!("Kiểm tra bản mới lỗi: {e}"));
            if manual {
                actions::notify(
                    main,
                    &t("Không kiểm tra được bản mới", "Couldn't check for updates"),
                    e,
                    true,
                );
            }
            return;
        }
    };
    let tag = rel.tag.clone();
    let newer = update::is_newer(&tag, &cur);
    let mut cfg = config::load_config();
    cfg.update_checked_at = update::now_secs();
    let first_time = cfg.update_notified != tag;
    if newer {
        cfg.update_notified = tag.clone();
    }
    let _ = config::save_config(&cfg);
    reload_config();
    log_line(&format!("Kiểm tra bản mới: {tag} (đang dùng v{cur})"));
    if !newer {
        if manual {
            actions::notify(
                main,
                "PieWheel",
                format!(
                    "{} (v{cur})",
                    t("Bạn đang dùng bản mới nhất", "You're on the latest version")
                ),
                false,
            );
        }
        return;
    }
    match out.mode {
        update::Mode::Force => update::spawn_download(main, rel, out.mode),
        update::Mode::Manual => {
            if !rel.installable() {
                open_releases_page();
                return;
            }
            let q = if vi {
                format!("Đã có PieWheel {tag} (đang dùng v{cur}).\n\nTải và cập nhật ngay? PieWheel sẽ tự khởi động lại.")
            } else {
                format!("PieWheel {tag} is available (you have v{cur}).\n\nDownload and update now? PieWheel will restart.")
            };
            if install::ask(&q) {
                actions::notify(
                    main,
                    &format!("PieWheel {tag}"),
                    t("Đang tải bản mới…", "Downloading update…"),
                    false,
                );
                update::spawn_download(main, rel, out.mode);
            }
        }
        update::Mode::Auto => {
            // Bản đã cài: tự tải + thay khi rảnh. Bản portable: chỉ báo (1 lần mỗi phiên bản).
            if install::is_installed_copy() && rel.installable() {
                update::spawn_download(main, rel, out.mode);
            } else if first_time {
                actions::notify(
                    main,
                    &format!("PieWheel {tag}"),
                    t(
                        "Đã có bản mới — menu khay → Kiểm tra bản mới…",
                        "Update available — tray menu → Check for updates…",
                    ),
                    false,
                );
            }
        }
    }
}

/// Tải bản mới xong (thread chính).
fn on_update_ready(hwnd: HWND, st: update::Staged) {
    let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
    match st.result {
        Ok((rel, path)) => {
            log_line(&format!("Đã tải {}, SHA-256 khớp", rel.tag));
            PENDING_UPDATE.with(|p| *p.borrow_mut() = Some((rel, path)));
            try_apply_update(hwnd);
        }
        Err(e) => {
            log_line(&format!("Tải bản mới lỗi: {e}"));
            if st.mode != update::Mode::Auto {
                actions::notify(
                    hwnd.0 as isize,
                    if vi {
                        "Không cập nhật được"
                    } else {
                        "Update failed"
                    },
                    e,
                    true,
                );
                open_releases_page();
            }
        }
    }
}

/// Thay exe + khởi động lại nếu đang rảnh; bận thì hẹn 1 phút sau thử lại.
fn try_apply_update(hwnd: HWND) {
    let busy = is_update_busy(
        studio::is_open(),
        overlay::is_open(),
        card::is_open(),
        pin::count(),
        with_app(|a| a.visible).unwrap_or(false),
    );
    if busy {
        unsafe {
            SetTimer(hwnd, TIMER_APPLY_UPDATE, 60_000, None);
        }
        return;
    }
    let Some((rel, staged)) = PENDING_UPDATE.with(|p| p.borrow_mut().take()) else {
        return;
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return log_line(&format!("Cập nhật: {e}")),
    };
    let arg = format!("--updated={}", rel.tag);
    match update::apply_and_launch(&exe, &staged, &rel, |p| {
        install::launch(p, &["--wait", &arg])
    }) {
        Ok(()) => {
            log_line(&format!("Cập nhật lên {}: khởi động lại", rel.tag));
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        Err(e) => log_line(&format!("Cập nhật lỗi: {e}")),
    }
}

/// Xử lý hết message đang chờ (dùng cho kiểm thử không có vòng lặp chính).
fn pump() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            dispatch(&msg);
        }
    }
}

/// (GDI objects, USER objects, private bytes, working set) của process này.
fn resource_usage() -> (u32, u32, usize, usize) {
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};
    unsafe {
        let p = GetCurrentProcess();
        let mut m = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let _ = K32GetProcessMemoryInfo(p, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, m.cb);
        (
            GetGuiResources(p, GR_GDIOBJECTS),
            GetGuiResources(p, GR_USEROBJECTS),
            m.PrivateUsage,
            m.WorkingSetSize,
        )
    }
}

/// `--soak`: mở/đóng Studio và vòng tròn nhiều lần, so số GDI/USER object trước–sau
/// để bắt rò rỉ tài nguyên. Kết quả ghi vào piewheel.log; exit 5 nếu rò rỉ.
fn soak_test() -> i32 {
    let (sw, sh) = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    let wheel = || {
        hook::set_active(hook::Source::Mouse);
        with_app(|a| a.open(sw / 2, sh / 2));
        run_loop(Some(40));
    };
    let studio_cycle = |i: usize| {
        match i % 3 {
            0 => studio::open_page(false),
            1 => studio::open_page(true),
            _ => studio::open_history(),
        }
        pump();
        studio::close_now();
        pump();
    };
    // Khởi động trước: font, icon, renderer được tạo lần đầu (cache hợp lệ, không phải rò rỉ).
    for i in 0..2 {
        studio_cycle(i);
        wheel();
    }
    with_app(|a| a.idle_trim());
    let before = resource_usage();
    for i in 0..30 {
        studio_cycle(i);
    }
    for _ in 0..5 {
        wheel();
    }
    with_app(|a| a.idle_trim());
    trim_working_set();
    let after = resource_usage();
    let gdi = after.0 as i64 - before.0 as i64;
    let user = after.1 as i64 - before.1 as i64;
    let private_kb = (after.2 as i64 - before.2 as i64) / 1024;
    let leak = gdi > 6 || user > 6;
    log_line(&format!(
        "soak: GDI {}→{} ({gdi:+}), USER {}→{} ({user:+}), private {:+} KB, working set sau trim {} KB → {}",
        before.0,
        after.0,
        before.1,
        after.1,
        private_kb,
        after.3 / 1024,
        if leak { "RÒ RỈ" } else { "OK" }
    ));
    if leak {
        5
    } else {
        0
    }
}

pub fn main() {
    crashlog::install();
    if let Some(k) =
        std::env::args().find_map(|a| a.strip_prefix("--crash-test=").map(String::from))
    {
        crashlog::crash_test(&k);
    }
    let soak = std::env::args().any(|a| a == "--soak");
    let preview_sub = std::env::args().any(|a| a.starts_with("--preview-sub"));
    let self_test_mode = preview_sub || std::env::args().any(|a| a == "--self-test");
    // Dev/smoke-test: mở thẳng overlay (không hook, không tray) — `--overlay=lens` | `--overlay=pick`.
    // `--studio` = mở Studio; `--studio=profiles` = mở thẳng tab Profiles.
    let dev_studio_arg = std::env::args().find(|a| a.starts_with("--studio"));
    let dev_studio = dev_studio_arg.is_some();
    let dev_overlay = std::env::args().find_map(|a| match a.as_str() {
        "--overlay=lens" => Some(overlay::Mode::Lens),
        "--overlay=pick" => Some(overlay::Mode::Pick),
        _ => None,
    });
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let has = |flag: &str| std::env::args().any(|a| a == flag);
    // Gỡ cài đặt (Settings → Apps gọi `PieWheel.exe --uninstall`).
    if has("--uninstall") {
        let vi = config::load_config().is_vi();
        std::process::exit(install::uninstall(vi, has("--quiet")));
    }
    let updated_to = std::env::args().find_map(|a| a.strip_prefix("--updated=").map(String::from));

    // Lần đầu chạy (chưa có config) → hướng dẫn ngắn + mở Studio.
    let dev_mode = self_test_mode || dev_overlay.is_some() || dev_studio || soak;
    let first_run = !dev_mode && !config::config_file_path().exists();
    let mut cfg = config::load_config();

    // Chạy file tải về (chưa phải bản đã cài) → hỏi cài vào máy. `--install` = cài không hỏi.
    if !dev_mode && !install::is_installed_copy() && updated_to.is_none() && !has("--wait") {
        let silent = has("--install");
        let already = install::is_installed();
        if silent
            || ((cfg.ask_install || already)
                && install::ask(install::prompt_text(cfg.is_vi(), already)))
        {
            let code = match install::install(true) {
                Ok(exe) => match install::launch(&exe, &["--wait", "--installed"]) {
                    Ok(()) => 0,
                    Err(e) => {
                        log_line(&format!("Cài đặt: không chạy được bản đã cài: {e}"));
                        1
                    }
                },
                Err(e) => {
                    log_line(&format!("Cài đặt lỗi: {e}"));
                    if !silent {
                        install::info(&e, true);
                    }
                    1
                }
            };
            std::process::exit(code);
        } else if cfg.ask_install {
            // Chọn chạy portable → không hỏi lại.
            cfg.ask_install = false;
            let _ = config::save_config(&cfg);
        }
    }

    // Single instance (self-test được phép chạy song song). Sau cài / cập nhật: chờ bản cũ thoát.
    let _mutex = if dev_mode {
        None
    } else {
        let wait = if has("--wait") { 15_000 } else { 0 };
        match install::acquire_instance(wait) {
            Some(m) => Some(m),
            None => {
                install::activate_running();
                return;
            }
        }
    };
    if !dev_mode {
        update::cleanup();
    }
    let _ = apply_hook_config(&cfg);

    let hwnd = match create_window() {
        Ok(h) => h,
        Err(e) => {
            log_line(&format!("Lỗi tạo cửa sổ: {e}"));
            std::process::exit(1);
        }
    };
    actions::set_main_hwnd(hwnd);
    // Cho Island gửi WM_COPYDATA (nút Chụp vùng) kể cả khi PieWheel chạy quyền Admin.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::ChangeWindowMessageFilterEx(
            hwnd,
            WM_COPYDATA,
            windows::Win32::UI::WindowsAndMessaging::MSGFLT_ALLOW,
            None,
        );
    }
    let mut app = App::new(hwnd, cfg);
    app.taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    APP.with(|c| *c.borrow_mut() = Some(app));

    if soak {
        let code = soak_test();
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        shutdown();
        std::process::exit(code);
    }

    if self_test_mode {
        let code = self_test(hwnd, preview_sub);
        shutdown();
        std::process::exit(code);
    }

    if dev_studio {
        match dev_studio_arg.as_deref() {
            Some("--studio=history") => studio::open_history(),
            a => studio::open_page(a == Some("--studio=profiles")),
        }
        unsafe {
            SetTimer(hwnd, TIMER_DEV_EXIT, 500, None);
        }
        let code = run_loop(None);
        shutdown();
        std::process::exit(code);
    }

    if let Some(mode) = dev_overlay {
        let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
        if let Err(e) = overlay::start(mode, vi) {
            log_line(&format!("overlay: {e}"));
            std::process::exit(4);
        }
        unsafe {
            SetTimer(hwnd, TIMER_DEV_EXIT, 500, None);
        }
        let code = run_loop(None);
        shutdown();
        std::process::exit(code);
    }

    if let Err(e) = hook::install(hwnd) {
        log_line(&format!("Lỗi cài hook: {e}"));
        std::process::exit(1);
    }
    if let Some(exclude) = with_app(|a| a.cfg.right_flick_exclude.clone()) {
        refresh_foreground_state(exclude);
    }
    island::sync_theme();
    tray::add(hwnd);
    // Trim RAM ngay sau khởi động để đạt mục tiêu < 6 MB khi rảnh.
    unsafe {
        SetTimer(hwnd, TIMER_IDLE_TRIM, 1500, None);
        SetTimer(hwnd, TIMER_UPDATE, UPDATE_FIRST_MS, None);
    }
    if first_run {
        // Hướng dẫn từng bước ngay trên vòng tròn (bước 1 hiện bằng thông báo).
        with_app(|a| a.start_tutorial());
        studio::open();
    }
    if has("--installed") && !first_run {
        let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
        let (title, body) = if vi {
            (
                "Đã cài PieWheel",
                "PieWheel chạy ở khay hệ thống. Giữ CapsLock để mở vòng tròn; mở lại app để vào Studio.",
            )
        } else {
            (
                "PieWheel installed",
                "PieWheel runs in the tray. Hold CapsLock to open the wheel; launch it again for Studio.",
            )
        };
        actions::notify(hwnd.0 as isize, title, body.to_string(), false);
    }
    if let Some(tag) = &updated_to {
        let vi = with_app(|a| a.cfg.is_vi()).unwrap_or(true);
        let body = if vi {
            format!("Đã cập nhật lên {tag}")
        } else {
            format!("Updated to {tag}")
        };
        actions::notify(hwnd.0 as isize, "PieWheel", body, false);
    }
    // Dev: `--update-now [--pretend-version=0.0.1]` → kiểm tra + cài bản mới ngay, không hỏi.
    if has("--update-now") {
        update::spawn_check(hwnd.0 as isize, update::Mode::Force);
    }
    log_line(&format!(
        "PieWheel v{} khởi động ({})",
        env!("CARGO_PKG_VERSION"),
        if install::is_installed_copy() {
            "bản cài đặt"
        } else {
            "portable"
        }
    ));
    let code = run_loop(None);
    shutdown();
    std::process::exit(code);
}

/// Giải phóng renderer (D3D/D2D/DComp) trước khi thoát process.
fn shutdown() {
    let app = APP.with(|c| c.borrow_mut().take());
    drop(app);
}

#[test]
fn update_busy_respects_pinned_screenshots() {
    assert!(!is_update_busy(false, false, false, 0, false));
    assert!(is_update_busy(false, false, false, 1, false));
    assert!(is_update_busy(true, false, false, 0, false));
    assert!(is_update_busy(false, false, false, 0, true));
}
