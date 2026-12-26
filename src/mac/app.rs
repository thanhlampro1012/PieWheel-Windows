//! Vòng đời app macOS: phím nóng (Carbon) → vòng tròn (NSPanel trong suốt) → hành động.
//! Icon trên thanh menu chứa mọi tuỳ chọn (phím, ngôn ngữ, màu, profile, quyền, khởi động cùng máy).

use super::ffi::*;
use super::{draw, sys};
use crate::context::AppKind;
use crate::geometry::{self, Slot, WINDOW_DIP};
use crate::macplan::{self, Chip, MacAction, Track, Tracker};
use crate::spring::Spring;
use crate::textops::{self, TextMode};
use crate::{config, layout, log_line, profiles, theme, tutorial};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Kết quả SnapLens gần nhất (chỉ trong RAM).
static HISTORY: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const HISTORY_MAX: usize = 10;
/// Bản mới trên GitHub (tag) nếu có.
static NEW_VERSION: Mutex<Option<String>> = Mutex::new(None);
/// Theo dõi trạng thái vòng tròn cho thread nền (không gọi `exit(0)` khi vòng tròn đang mở).
static WHEEL_OPEN: AtomicBool = AtomicBool::new(false);

// Tag menu.
const TAG_TUTORIAL: isize = 1;
const TAG_AX: isize = 2;
const TAG_AUTOSTART: isize = 3;
const TAG_CONFIG: isize = 4;
const TAG_FOLDER: isize = 5;
const TAG_SETTINGS: isize = 12;
const TAG_HISTORY: isize = 6;
const TAG_SCREEN: isize = 7;
const TAG_UPDATE: isize = 8;
const TAG_QUIT: isize = 9;
const TAG_LANG_VI: isize = 10;
const TAG_LANG_EN: isize = 11;
const TAG_HOTKEY: isize = 20;
const TAG_PROFILE: isize = 40;
const TAG_ACCENT: isize = 60;
const TAG_ACCENT_AUTO: isize = 69;
const TAG_TEXTMODE: isize = 70;
const TAG_HIST_ITEM: isize = 1000;
const TAG_LOG_ITEM: isize = 2000;

struct App {
    cfg: config::AppConfig,
    panel: Id,
    view: Id,
    status_item: Id,
    target_obj: Id,
    hotkey: *mut c_void,
    timer: *mut c_void,
    open: bool,
    closing: bool,
    /// Thả phím quá nhanh khi chưa hất → giữ vòng tròn mở, click để chọn.
    sticky: bool,
    /// Tâm vòng tròn (Quartz).
    center: (f64, f64),
    target: Option<sys::Target>,
    kind: AppKind,
    profile: usize,
    tracker: Tracker,
    chips: Vec<Chip>,
    hover: [Spring; 6],
    center_hover: Spring,
    scale: Spring,
    opacity: Spring,
    sub_open: Spring,
    sub_hover: Vec<Spring>,
    last_frame: Instant,
    opened_at: Instant,
    tutorial: Option<usize>,
    /// Self-test: tự thoát sau thời điểm này với mã đã tính.
    self_test: Option<(Instant, i32)>,
    /// Mở từ helper (phím đã nhấn trước khi app chạy) → dò lúc thả phím bằng trạng thái HID.
    held_key: Option<u16>,
    /// Không giao lại cho helper (self-test / E2E).
    no_handoff: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn ms_since(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

impl App {
    fn vi(&self) -> bool {
        self.cfg.is_vi()
    }

    fn text_mode(&self) -> TextMode {
        TextMode::from_index(self.cfg.text_mode)
    }

    /// Hành động chính của cánh (ưu tiên hành động người dùng gắn ★ trong profile).
    fn petal(&self, slot: Slot) -> (String, &'static str, MacAction) {
        if let Some((i, a)) = profiles::main_action(&self.cfg.profiles, self.profile, slot) {
            let label: String = a.label.chars().take(14).collect();
            return (label, macplan::kind_icon(&a.kind), MacAction::Custom(i));
        }
        let (label, act) = macplan::petal(slot, self.kind, self.text_mode(), self.vi());
        (label.to_string(), macplan::slot_icon(slot, self.kind), act)
    }

    fn chips_for(&self, slot: Slot) -> Vec<Chip> {
        let has_target = self.target.is_some();
        let skip = profiles::main_action(&self.cfg.profiles, self.profile, slot).map(|(i, _)| i);
        let mut items: Vec<Chip> = self
            .cfg
            .profiles
            .get(self.profile)
            .map(|p| {
                p.actions
                    .iter()
                    .enumerate()
                    .filter(|(i, a)| {
                        Some(*i) != skip
                            && profiles::slot_of(&a.slot) == Some(slot)
                            && !a.label.trim().is_empty()
                    })
                    .map(|(i, a)| Chip {
                        label: a.label.chars().take(14).collect(),
                        action: MacAction::Custom(i),
                    })
                    .collect()
            })
            .unwrap_or_default();
        items.extend(
            macplan::chips(slot, self.kind, self.vi())
                .into_iter()
                .filter(|c| has_target || !c.action.needs_window()),
        );
        items.truncate(6);
        items
    }

    fn hint(&self) -> Option<String> {
        let step = self.tutorial?;
        tutorial::hint(
            step,
            self.vi(),
            &macplan::hotkey_label(&self.cfg.mac_hotkey),
        )
    }

    /// Dữ liệu vẽ của khung hiện tại → gọi `f`.
    fn with_view<R>(&self, f: impl FnOnce(&draw::View) -> R) -> R {
        let petals: Vec<(String, &'static str, MacAction)> =
            Slot::ALL.iter().map(|s| self.petal(*s)).collect();
        let labels: [&str; 6] = std::array::from_fn(|i| petals[i].0.as_str());
        let icons: [&str; 6] = std::array::from_fn(|i| petals[i].1);
        let has_target = self.target.is_some();
        let available: [bool; 6] =
            std::array::from_fn(|i| has_target || !petals[i].2.needs_window());
        let sublabels: [Option<&str>; 6] = std::array::from_fn(|i| {
            if matches!(petals[i].2, MacAction::Custom(_)) {
                None
            } else {
                macplan::sublabel(Slot::ALL[i], self.vi())
            }
        });
        let chips: Vec<draw::ChipView> = match self.tracker.sub_slot {
            Some(s) => geometry::chip_angles(s.angle(), self.chips.len())
                .into_iter()
                .zip(self.chips.iter().zip(&self.sub_hover))
                .map(|(angle, (c, h))| draw::ChipView {
                    label: &c.label,
                    angle,
                    hover: h.value,
                })
                .collect(),
            None => Vec::new(),
        };
        let profile_name = self
            .cfg
            .profiles
            .get(self.profile)
            .map(|p| p.name.as_str())
            .filter(|_| self.cfg.profiles.len() > 1);
        let hint = self.hint();
        let v = draw::View {
            scale: self.scale.value,
            opacity: self.opacity.value,
            hover: std::array::from_fn(|i| self.hover[i].value),
            center_hover: self.center_hover.value,
            labels,
            icons,
            sublabels,
            available,
            chips: &chips,
            chips_open: self.sub_open.value,
            center_label: profile_name,
            hint: hint.as_deref(),
        };
        f(&v)
    }

    /// Cập nhật chọn theo con trỏ + bước lò xo.
    fn step(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        if !self.closing {
            let (x, y) = sys::cursor();
            let (dx, dy) = ((x - self.center.0) as f32, (y - self.center.1) as f32);
            let n = self.chips.len();
            if let Track::WantSub(slot) = self.tracker.update(dx, dy, ms_since(self.opened_at), n) {
                let chips = self.chips_for(slot);
                if chips.is_empty() {
                    self.tracker.no_sub(slot);
                } else {
                    self.sub_hover = vec![Spring::new(0.0, 520.0, 30.0); chips.len()];
                    self.chips = chips;
                    self.sub_open = Spring::new(0.0, 520.0, 34.0);
                    self.sub_open.target = 1.0;
                    self.tracker.open_sub(slot);
                    self.tutorial_event(tutorial::Event::SubOpened);
                }
            }
            if self.tracker.sub_slot.is_none() {
                self.sub_open.target = 0.0;
            }
        }
        for (i, s) in Slot::ALL.iter().enumerate() {
            self.hover[i].target = if self.tracker.current == Some(*s) {
                1.0
            } else {
                0.0
            };
            self.hover[i].step(dt);
        }
        self.center_hover.target = if self.tracker.current.is_none() {
            1.0
        } else {
            0.0
        };
        self.center_hover.step(dt);
        for (i, h) in self.sub_hover.iter_mut().enumerate() {
            h.target = if self.tracker.sub_current == Some(i) {
                1.0
            } else {
                0.0
            };
            h.step(dt);
        }
        self.scale.step(dt);
        self.opacity.step(dt);
        self.sub_open.step(dt);
    }

    fn tutorial_event(&mut self, ev: tutorial::Event) {
        let Some(step) = self.tutorial else { return };
        let next = tutorial::advance(step, ev, false);
        if next == step {
            return;
        }
        if next >= tutorial::STEPS {
            self.tutorial = None;
            sys::notify(
                "PieWheel",
                if self.vi() {
                    "Xong hướng dẫn 🎉 Mở lại bất cứ lúc nào từ icon trên thanh menu."
                } else {
                    "Tour finished 🎉 Restart it any time from the menu bar icon."
                },
            );
        } else {
            self.tutorial = Some(next);
        }
    }
}

// ---------------------------------------------------------------------------
// Callback Objective-C / Carbon / CoreFoundation
// ---------------------------------------------------------------------------

extern "C" fn view_draw_rect(_this: Id, _s: Sel, _r: CGRect) {
    unsafe {
        let gc: Id = send(cls("NSGraphicsContext"), "currentContext");
        if gc.is_null() {
            return;
        }
        let ctx: CGContextRef = send(gc, "CGContext");
        CGContextClearRect(
            ctx,
            CGRect::new(0.0, 0.0, WINDOW_DIP as f64, WINDOW_DIP as f64),
        );
        APP.with(|a| {
            if let Ok(a) = a.try_borrow() {
                if let Some(app) = a.as_ref() {
                    if app.open || app.closing {
                        app.with_view(|v| draw::wheel(ctx, v));
                    }
                }
            }
        });
    }
}

extern "C" fn view_is_flipped(_this: Id, _s: Sel) -> Bool {
    YES
}

extern "C" fn view_accepts_first_mouse(_this: Id, _s: Sel, _e: Id) -> Bool {
    YES
}

/// Chế độ chạm nhanh: click trên vòng tròn = chọn cánh / chip / hủy ở tâm.
extern "C" fn view_mouse_down(_this: Id, _s: Sel, _e: Id) {
    finish_wheel(true);
}

extern "C" fn menu_action(_this: Id, _s: Sel, sender: Id) {
    let tag: isize = unsafe { send(sender, "tag") };
    on_menu(tag);
}

extern "C" fn menu_needs_update(_this: Id, _s: Sel, menu: Id) {
    with_app(|a| fill_menu(a, menu));
}

/// Mở lại PieWheel.app khi đang chạy (Finder / Spotlight / Dock) → hiện Cài đặt.
/// Cần thiết khi icon thanh menu đang ẩn.
extern "C" fn app_reopen(_this: Id, _s: Sel, _app: Id, _visible: Bool) -> Bool {
    open_settings_now();
    YES
}

/// Instance thứ hai (`open -n`, chạy thẳng binary) báo qua distributed notification.
extern "C" fn show_settings_note(_this: Id, _s: Sel, _note: Id) {
    open_settings_now();
}

const SHOW_SETTINGS_NOTE: &str = "io.github.piewheel.showSettings";

fn open_settings_now() {
    log_line("macOS: mở Cài đặt (mở lại app)");
    if let Some(cfg) = with_app(|a| a.cfg.clone()) {
        super::settings::open(cfg);
    }
}

/// Tạo / gỡ icon thanh menu theo `mac_hide_icon` (icon tốn ~3 MB RAM của AppKit).
fn sync_status_item(a: &mut App) {
    unsafe {
        let want = !a.cfg.mac_hide_icon;
        let bar: Id = send(cls("NSStatusBar"), "systemStatusBar");
        if want && a.status_item.is_null() {
            let item: Id = send1(bar, "statusItemWithLength:", -1.0f64);
            let _: Id = send(item, "retain");
            let menu: Id = send1(
                send(cls("NSMenu"), "alloc"),
                "initWithTitle:",
                ns_string("PieWheel"),
            );
            let _: () = send1(menu, "setDelegate:", a.target_obj);
            let _: () = send1(item, "setMenu:", menu);
            let _: () = send(menu, "release");
            a.status_item = item;
            set_status_icon(a);
        } else if !want && !a.status_item.is_null() {
            let _: () = send1(bar, "removeStatusItem:", a.status_item);
            let _: () = send(a.status_item, "release");
            a.status_item = NIL;
            sys::notify(
                "PieWheel",
                if a.vi() {
                    "Đã ẩn icon. Mở lại PieWheel (Spotlight / Applications) để hiện Cài đặt."
                } else {
                    "Icon hidden. Open PieWheel again (Spotlight / Applications) for Settings."
                },
            );
        }
    }
}

extern "C" fn on_hotkey(_call: *mut c_void, event: *mut c_void, _user: *mut c_void) -> i32 {
    match unsafe { GetEventKind(event) } {
        EVENT_HOTKEY_PRESSED => open_wheel(),
        EVENT_HOTKEY_RELEASED => release_wheel(),
        _ => {}
    }
    0
}

extern "C" fn on_tick(_t: *mut c_void, _info: *mut c_void) {
    let mut exit = None;
    let mut release = false;
    with_app(|a| {
        if let Some((at, code)) = a.self_test {
            if Instant::now() >= at {
                exit = Some(code);
                return;
            }
        }
        if !a.open {
            return;
        }
        if let Some(k) = a.held_key {
            if !unsafe { CGEventSourceKeyState(1, k) } {
                a.held_key = None;
                release = true;
                return;
            }
        }
        if a.sticky && a.opened_at.elapsed() > Duration::from_secs(8) {
            hide(a);
            return;
        }
        a.step();
        unsafe {
            let _: () = send1(a.view, "setNeedsDisplay:", YES);
        }
    });
    if let Some(code) = exit {
        log_line(&format!("macOS self-test kết thúc, mã {code}"));
        std::process::exit(code);
    }
    if release {
        release_wheel();
    }
}

// ---------------------------------------------------------------------------
// Cửa sổ vòng tròn
// ---------------------------------------------------------------------------

fn create_panel() -> (Id, Id) {
    unsafe {
        let view_cls = make_class(
            "PWWheelView",
            "NSView",
            &[
                (
                    "drawRect:",
                    view_draw_rect as *const c_void,
                    "v@:{CGRect={CGPoint=dd}{CGSize=dd}}",
                ),
                ("isFlipped", view_is_flipped as *const c_void, "c@:"),
                (
                    "acceptsFirstMouse:",
                    view_accepts_first_mouse as *const c_void,
                    "c@:@",
                ),
                ("mouseDown:", view_mouse_down as *const c_void, "v@:@"),
            ],
        );
        let rect = CGRect::new(0.0, 0.0, WINDOW_DIP as f64, WINDOW_DIP as f64);
        // NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel.
        let panel: Id = send4(
            send(cls("NSPanel"), "alloc"),
            "initWithContentRect:styleMask:backing:defer:",
            rect,
            1usize << 7,
            2usize,
            YES,
        );
        let _: () = send1(panel, "setOpaque:", NO);
        let _: () = send1(
            panel,
            "setBackgroundColor:",
            send::<Id>(cls("NSColor"), "clearColor"),
        );
        let _: () = send1(panel, "setHasShadow:", NO);
        let _: () = send1(panel, "setLevel:", 101isize); // NSPopUpMenuWindowLevel
        let _: () = send1(panel, "setIgnoresMouseEvents:", YES);
        let _: () = send1(panel, "setHidesOnDeactivate:", NO);
        let _: () = send1(panel, "setReleasedWhenClosed:", NO);
        // canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary.
        let _: () = send1(
            panel,
            "setCollectionBehavior:",
            1usize | 1 << 4 | 1 << 6 | 1 << 8,
        );
        let view: Id = send1(send(view_cls, "alloc"), "initWithFrame:", rect);
        let _: () = send1(panel, "setContentView:", view);
        (panel, view)
    }
}

fn start_timer(a: &mut App) {
    if !a.timer.is_null() {
        return;
    }
    unsafe {
        let t = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + 0.001,
            1.0 / 60.0,
            0,
            0,
            on_tick,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
        a.timer = t;
    }
}

fn stop_timer(a: &mut App) {
    if a.timer.is_null() || a.self_test.is_some() {
        return;
    }
    unsafe {
        CFRunLoopTimerInvalidate(a.timer);
        CFRelease(a.timer);
    }
    a.timer = std::ptr::null_mut();
}

fn show_at(a: &mut App, center: (f64, f64)) {
    a.center = center;
    let half = WINDOW_DIP as f64 / 2.0;
    let mh = sys::main_height();
    let frame = CGRect::new(
        center.0 - half,
        mh - center.1 - half,
        half * 2.0,
        half * 2.0,
    );
    a.tracker = Tracker::default();
    a.chips.clear();
    a.sub_hover.clear();
    a.sub_open = Spring::new(0.0, 520.0, 34.0);
    a.hover = [Spring::new(0.0, 520.0, 30.0); 6];
    a.center_hover = Spring::new(1.0, 520.0, 30.0);
    a.scale = Spring::new(0.82, 420.0, 24.0);
    a.scale.target = 1.0;
    a.opacity = Spring::new(0.0, 600.0, 46.0);
    a.opacity.target = 1.0;
    a.open = true;
    WHEEL_OPEN.store(true, Ordering::Release);
    a.closing = false;
    a.last_frame = Instant::now();
    a.opened_at = Instant::now();
    ensure_panel(a);
    unsafe {
        let _: () = send2(a.panel, "setFrame:display:", frame, NO);
        let _: () = send1(a.view, "setNeedsDisplay:", YES);
        let _: () = send(a.panel, "orderFrontRegardless");
    }
    start_timer(a);
}

/// Cửa sổ vòng tròn chỉ tạo khi cần (giữ RAM thấp lúc nghỉ).
fn ensure_panel(a: &mut App) {
    if a.panel.is_null() {
        let (p, v) = create_panel();
        a.panel = p;
        a.view = v;
    }
}

extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
}

/// Hẹn giải phóng cửa sổ vòng tròn + trả RAM rảnh cho hệ thống sau `secs` giây không dùng.
fn schedule_trim(secs: f64) {
    unsafe {
        let t = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + secs,
            0.0,
            0,
            0,
            on_trim,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
        CFRelease(t);
    }
}

extern "C" fn on_trim(_t: *mut c_void, _i: *mut c_void) {
    let (mut handoff, mut retry) = (false, false);
    with_app(|a| {
        let idle = !a.open && a.opened_at.elapsed() >= Duration::from_secs(IDLE_TRIM_SECS);
        if idle && !a.panel.is_null() && a.self_test.is_none() {
            unsafe {
                let _: () = send1(a.panel, "setContentView:", NIL);
                let _: () = send(a.view, "release");
                let _: () = send(a.panel, "close");
                let _: () = send(a.panel, "release");
            }
            a.panel = NIL;
            a.view = NIL;
        }
        if idle && a.cfg.mac_hide_icon && !a.no_handoff {
            if try_handoff(a) {
                handoff = true;
            } else {
                retry = true; // đang mở Cài đặt / hướng dẫn… → thử lại sau
            }
        }
    });
    if handoff {
        let _ = std::fs::remove_file(pid_path());
        log_line("macOS: nghỉ → giao phím nóng cho piewheel-hotkey, thoát UI");
        std::process::exit(0);
    }
    if retry {
        schedule_trim(IDLE_TRIM_SECS as f64);
    }
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

/// Thoát hẳn (cả helper nếu có).
pub(super) fn quit() -> ! {
    stop_helper();
    let _ = std::fs::remove_file(pid_path());
    std::process::exit(0);
}

fn helper_path() -> Option<std::path::PathBuf> {
    let p = std::env::current_exe()
        .ok()?
        .with_file_name("piewheel-hotkey");
    p.exists().then_some(p)
}

fn helper_pid_path() -> std::path::PathBuf {
    config::app_data_dir().join("hotkey.pid")
}

/// Chế độ ẩn icon: chạy helper nghe phím (không AppKit, < 6 MB) để UI thoát khi nghỉ.
/// Helper không tạo được event tap (thiếu quyền) → giữ UI chạy.
fn try_handoff(a: &App) -> bool {
    if a.open || super::settings::is_visible() || !sys::ax_trusted(false) {
        return false;
    }
    let (Some(helper), Ok(exe)) = (helper_path(), std::env::current_exe()) else {
        return false;
    };
    let mut cmd = std::process::Command::new(helper);
    cmd.arg(&a.cfg.mac_hotkey).arg(exe);
    if let Ok(d) = std::env::var("PIEWHEEL_DATA") {
        cmd.arg(format!("--data={d}"));
    }
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    std::thread::sleep(Duration::from_millis(300));
    if !matches!(child.try_wait(), Ok(None)) {
        log_line("macOS: piewheel-hotkey không chạy được (thiếu quyền?) → giữ UI");
        return false;
    }
    let _ = std::fs::write(helper_pid_path(), child.id().to_string());
    true
}

/// Dừng helper nếu đang chạy. Trả về `true` nếu có helper (= người dùng mở lại app).
fn stop_helper() -> bool {
    let Some(pid) = std::fs::read_to_string(helper_pid_path())
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
    else {
        return false;
    };
    let _ = std::fs::remove_file(helper_pid_path());
    let alive = std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("piewheel-hotkey"))
        .unwrap_or(false);
    if alive {
        unsafe {
            kill(pid, 15);
        }
    }
    alive
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Mở từ helper: phím nóng đang được giữ → mở vòng tròn ngay, dò lúc thả phím.
extern "C" fn on_helper_open(_t: *mut c_void, _i: *mut c_void) {
    log_line("macOS: mở vòng tròn từ piewheel-hotkey");
    open_wheel();
    with_app(|a| {
        a.held_key = macplan::mac_combo(&a.cfg.mac_hotkey).map(|(k, _)| k);
    });
}

const IDLE_TRIM_SECS: u64 = 20;

fn hide(a: &mut App) {
    a.open = false;
    WHEEL_OPEN.store(false, Ordering::Release);
    a.closing = false;
    a.sticky = false;
    if !a.panel.is_null() {
        unsafe {
            let _: () = send1(a.panel, "setIgnoresMouseEvents:", YES);
            let _: () = send1(a.panel, "orderOut:", NIL);
        }
    }
    stop_timer(a);
    schedule_trim(IDLE_TRIM_SECS as f64 + 0.5);
}

fn open_wheel() {
    with_app(|a| {
        if a.open {
            // Bấm lại phím khi đang ở chế độ chạm nhanh → đóng.
            if a.sticky {
                hide(a);
            }
            return;
        }
        a.target = sys::frontmost();
        let bundle = a
            .target
            .as_ref()
            .map(|t| t.bundle.clone())
            .unwrap_or_default();
        a.kind = macplan::classify_bundle(&bundle);
        let name = a
            .target
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_default();
        // Profile khớp app (bundle id hoặc tên app), không thì profile đang chọn.
        a.profile = a
            .cfg
            .profiles
            .iter()
            .position(|p| {
                p.apps.iter().any(|x| {
                    let x = x.trim();
                    !x.is_empty()
                        && (x.eq_ignore_ascii_case(&bundle) || x.eq_ignore_ascii_case(&name))
                })
            })
            .unwrap_or_else(|| profiles::pick(&a.cfg.profiles, a.cfg.active_profile, None));
        show_at(a, sys::cursor());
        a.tutorial_event(tutorial::Event::Opened);
    });
}

fn release_wheel() {
    finish_wheel(false);
}

/// Thả phím (`click = false`) hoặc click ở chế độ chạm nhanh (`click = true`) → chạy / hủy.
fn finish_wheel(click: bool) {
    let picked = with_app(|a| {
        if !a.open || (a.sticky && !click) {
            return None;
        }
        a.step();
        if !click
            && a.tracker.current.is_none()
            && a.opened_at.elapsed() < Duration::from_millis(300)
        {
            a.sticky = true;
            unsafe {
                let _: () = send1(a.panel, "setIgnoresMouseEvents:", NO);
            }
            return None;
        }
        let act = match (a.tracker.sub_slot, a.tracker.sub_current) {
            (Some(_), Some(i)) => a.chips.get(i).map(|c| c.action),
            _ => a.tracker.current.map(|s| a.petal(s).2),
        };
        let act = act.filter(|x| a.target.is_some() || !x.needs_window());
        hide(a);
        a.tutorial_event(if act.is_some() {
            tutorial::Event::Ran
        } else {
            tutorial::Event::Cancelled
        });
        if let Some(MacAction::Text(m)) = act {
            if a.cfg.text_mode != m.index() {
                a.cfg.text_mode = m.index();
                let _ = config::save_config(&a.cfg);
            }
        }
        act.map(|x| (x, a.target.clone(), a.cfg.clone(), a.profile))
    })
    .flatten();
    if let Some((act, target, cfg, profile)) = picked {
        run_action(act, target, &cfg, profile);
    }
}

// ---------------------------------------------------------------------------
// Hành động
// ---------------------------------------------------------------------------

fn need_ax(vi: bool) -> bool {
    if sys::ax_trusted(false) {
        return true;
    }
    sys::ax_trusted(true);
    sys::notify(
        "PieWheel",
        if vi {
            "Cần quyền Trợ năng: System Settings → Privacy & Security → Accessibility → bật PieWheel."
        } else {
            "Accessibility permission needed: System Settings → Privacy & Security → Accessibility."
        },
    );
    false
}

/// Thao tác cửa sổ đang focus của `pid`; trả về khung đích đã đặt.
pub(super) fn window_action(act: MacAction, pid: i32, vi: bool) -> Option<layout::Rect> {
    if !need_ax(vi) {
        return None;
    }
    if act == MacAction::Minimize {
        sys::minimize(pid);
        return None;
    }
    let Some(frame) = sys::window_frame(pid) else {
        sys::notify(
            "PieWheel",
            if vi {
                "Không tìm thấy cửa sổ đang mở."
            } else {
                "No focused window."
            },
        );
        return None;
    };
    let screens = sys::work_areas();
    let work = macplan::screen_of(&frame, &screens)?;
    let r = match act {
        MacAction::Maximize => work,
        MacAction::Snap(side) => layout::next_snap(side, &frame, &work, &screens),
        MacAction::Place(p) => layout::place(&work, p),
        MacAction::NextDisplay => {
            let to = macplan::next_screen(&work, &screens)?;
            macplan::move_to_screen(&frame, &work, &to)
        }
        _ => return None,
    };
    sys::set_window_frame(pid, r);
    Some(r)
}

fn push_history(s: &str) {
    if let Ok(mut h) = HISTORY.lock() {
        h.retain(|x| x != s);
        h.push_front(s.to_string());
        h.truncate(HISTORY_MAX);
    }
}

fn preview(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 90 {
        format!("{}…", one.chars().take(90).collect::<String>())
    } else {
        one
    }
}

fn lens(vi: bool) {
    std::thread::spawn(move || {
        let Some(path) = sys::capture_region(&sys::temp_dir()) else {
            return;
        };
        let Some(img) = sys::load_image(&path) else {
            return;
        };
        let (w, h, px) = sys::bgra(img);
        let qr = crate::qr::decode_bgra(w, h, &px);
        let text = match qr {
            Some(q) => q,
            None => sys::ocr(img),
        };
        unsafe { CGImageRelease(img) };
        let _ = std::fs::remove_file(&path);
        let text = text.trim().to_string();
        if text.is_empty() {
            sys::notify(
                "SnapLens",
                if vi {
                    "Không thấy chữ hay mã QR trong vùng đã chọn."
                } else {
                    "No text or QR code found."
                },
            );
            return;
        }
        sys::set_clipboard_text(&text);
        push_history(&text);
        let title = if vi {
            "SnapLens · đã copy"
        } else {
            "SnapLens · copied"
        };
        sys::notify(title, &preview(&text));
    });
}

/// Copy chữ đang chọn (⌘C) → đổi → dán lại (⌘V). `PlainPaste` = dán clipboard dạng chữ thuần.
fn text_action(mode: TextMode, vi: bool) {
    if !need_ax(vi) {
        return;
    }
    std::thread::spawn(move || text_job(mode, vi));
}

/// Phần chạy thật của Text Tools (đồng bộ; E2E gọi trực tiếp). Trả về chữ đã dán.
pub(super) fn text_job(mode: TextMode, vi: bool) -> Option<String> {
    let cmd = macplan::FLAG_COMMAND;
    let src = if mode == TextMode::PlainPaste {
        sys::clipboard_text()
    } else {
        // Xoá clipboard trước để biết chắc ⌘C có copy được chữ đang chọn hay không.
        sys::set_clipboard_text("");
        sys::post_keys(0x08, cmd); // ⌘C
        let mut got = String::new();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(50));
            got = sys::clipboard_text();
            if !got.is_empty() {
                break;
            }
        }
        got
    };
    if src.is_empty() {
        sys::notify(
            "PieWheel",
            if vi {
                "Chưa có chữ (hãy bôi đen chữ trước)."
            } else {
                "No text selected."
            },
        );
        return None;
    }
    let out = match mode {
        TextMode::PlainPaste => Some(src),
        TextMode::ToggleCase => Some(textops::toggle_case(&src)),
        TextMode::RemoveAccents => Some(textops::remove_accents(&src)),
        TextMode::FormatJson => textops::format_json(&src),
    };
    let Some(out) = out else {
        sys::notify(
            "PieWheel",
            if vi {
                "Chữ đang chọn không phải JSON hợp lệ."
            } else {
                "Not valid JSON."
            },
        );
        return None;
    };
    sys::set_clipboard_text(&out);
    std::thread::sleep(Duration::from_millis(60));
    sys::post_keys(0x09, cmd); // ⌘V
    Some(out)
}

fn browser_link(bundle: String, md: bool, vi: bool) {
    std::thread::spawn(move || {
        let got = macplan::browser_script(&bundle).and_then(|s| sys::osascript(&s));
        let (url, title) = match got {
            Some(s) => {
                let mut it = s.splitn(2, '\n');
                (
                    it.next().unwrap_or("").to_string(),
                    it.next().unwrap_or("").to_string(),
                )
            }
            None => {
                // Trình duyệt không hỗ trợ AppleScript (Firefox) → ⌘L, ⌘C, Esc.
                let cmd = macplan::FLAG_COMMAND;
                sys::post_keys(0x25, cmd);
                std::thread::sleep(Duration::from_millis(90));
                sys::post_keys(0x08, cmd);
                std::thread::sleep(Duration::from_millis(180));
                sys::post_keys(0x35, 0);
                (sys::clipboard_text().trim().to_string(), String::new())
            }
        };
        if !textops::is_url(&url) {
            sys::notify(
                "PieWheel",
                if vi {
                    "Không lấy được link của tab."
                } else {
                    "Could not read the tab URL."
                },
            );
            return;
        }
        let out = if md {
            macplan::md_link(&title, &url)
        } else {
            url
        };
        sys::set_clipboard_text(&out);
        sys::notify(
            if vi { "Đã copy link" } else { "Link copied" },
            &preview(&out),
        );
    });
}

fn finder(terminal: bool, vi: bool) {
    std::thread::spawn(move || {
        let script = if terminal {
            "tell application \"Finder\" to return POSIX path of (insertion location as alias)"
        } else {
            "tell application \"Finder\"\nset out to \"\"\nrepeat with f in (get selection)\n\
             set out to out & POSIX path of (f as alias) & linefeed\nend repeat\n\
             if out is \"\" then set out to POSIX path of (insertion location as alias)\n\
             return out\nend tell"
        };
        let Some(out) = sys::osascript(script) else {
            sys::notify(
                "PieWheel",
                if vi {
                    "Finder chưa cho phép điều khiển (System Settings → Automation)."
                } else {
                    "Finder automation not allowed."
                },
            );
            return;
        };
        let out = out.trim().to_string();
        if terminal {
            sys::open(&["-a", "Terminal", &out]);
        } else {
            sys::set_clipboard_text(&out);
            sys::notify(
                if vi {
                    "Đã copy đường dẫn"
                } else {
                    "Path copied"
                },
                &preview(&out),
            );
        }
    });
}

/// Finder → đổi tên file đang chọn theo mẫu nộp bài, copy đường dẫn để dán vào hộp thoại Upload.
fn finder_submit(cfg: config::AppConfig) {
    std::thread::spawn(move || {
        let vi = cfg.is_vi();
        let title = if vi { "Nộp bài" } else { "Submit" };
        let paths = match sys::finder_selection() {
            Some(p) if !p.is_empty() => p,
            Some(_) => {
                sys::notify(
                    title,
                    if vi {
                        "Hãy chọn file bài làm trong Finder trước."
                    } else {
                        "Select your file in Finder first."
                    },
                );
                return;
            }
            None => {
                sys::notify(
                    title,
                    if vi {
                        "Finder chưa cho phép điều khiển (System Settings → Automation)."
                    } else {
                        "Finder automation not allowed."
                    },
                );
                return;
            }
        };
        match crate::submit_pro::submit_all(
            &cfg,
            &paths,
            sys::now(),
            &crate::submit_pro::log_path(),
        ) {
            Ok(r) => {
                let path = r.final_path.to_string_lossy().into_owned();
                let copied = sys::set_clipboard_text(&path);
                let name = r
                    .final_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut body = format!("→ {name}");
                if r.archived.is_some() {
                    body.push_str(if vi {
                        " · bài cũ đã cất vào _DaNop"
                    } else {
                        " · old file moved to _DaNop"
                    });
                }
                if copied {
                    body.push_str(if vi {
                        " · đã copy đường dẫn (⌘V ở hộp thoại Upload)"
                    } else {
                        " · path copied (⌘V in the upload dialog)"
                    });
                }
                sys::notify(title, &body);
            }
            Err(e) => sys::notify(title, &e),
        }
    });
}

/// Ghi chú nhanh: hộp nhập native → nối vào `ghi_chu.md` trong thư mục dữ liệu.
fn quick_note(vi: bool) {
    autorelease(|| unsafe {
        let t = |v: &str, e: &str| ns_string(if vi { v } else { e });
        let prev = sys::frontmost();
        let alert: Id = send(send(cls("NSAlert"), "alloc"), "init");
        let _: () = send1(alert, "setMessageText:", t("Ghi chú nhanh", "Quick note"));
        let _: () = send1(
            alert,
            "setInformativeText:",
            t(
                "Lưu vào ghi_chu.md (menu → Thư mục dữ liệu).",
                "Saved to ghi_chu.md (menu → Data folder).",
            ),
        );
        let _: Id = send1(alert, "addButtonWithTitle:", t("Lưu", "Save"));
        let _: Id = send1(alert, "addButtonWithTitle:", t("Huỷ", "Cancel"));
        let field: Id = send1(
            send(cls("NSTextField"), "alloc"),
            "initWithFrame:",
            CGRect::new(0.0, 0.0, 340.0, 24.0),
        );
        let _: () = send1(alert, "setAccessoryView:", field);
        let _: () = send1(send(alert, "window"), "setInitialFirstResponder:", field);
        let app: Id = send(cls("NSApplication"), "sharedApplication");
        let _: () = send1(app, "activateIgnoringOtherApps:", YES);
        let r: isize = send(alert, "runModal");
        let text = from_ns_string(send(field, "stringValue"));
        let _: () = send(field, "release");
        let _: () = send(alert, "release");
        if let Some(p) = prev {
            let ra: Id = send1(
                cls("NSRunningApplication"),
                "runningApplicationWithProcessIdentifier:",
                p.pid,
            );
            if !ra.is_null() {
                let _: Bool = send1(ra, "activateWithOptions:", 0usize);
            }
        }
        if r != 1000 {
            return; // Huỷ
        }
        if let Some(line) = macplan::note_entry(&text, sys::now()) {
            let ok = append_note(&line);
            sys::notify(
                "PieWheel",
                match (ok, vi) {
                    (true, true) => "Đã lưu ghi chú",
                    (true, false) => "Note saved",
                    (false, true) => "Không lưu được ghi chú",
                    (false, false) => "Could not save note",
                },
            );
        }
    });
}

pub(super) fn notes_path() -> std::path::PathBuf {
    config::app_data_dir().join("ghi_chu.md")
}

pub(super) fn append_note(line: &str) -> bool {
    use std::io::Write;
    let _ = std::fs::create_dir_all(config::app_data_dir());
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(notes_path())
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .is_ok()
}

/// Tắt / bật mic bằng input volume (không cần quyền). Mức cũ nhớ trong `mic_saved.txt`.
fn mic_toggle(vi: bool) {
    std::thread::spawn(move || {
        let saved_path = config::app_data_dir().join("mic_saved.txt");
        let Some(cur) = sys::osascript("input volume of (get volume settings)")
            .and_then(|s| s.trim().parse::<u8>().ok())
        else {
            sys::notify(
                "PieWheel",
                if vi {
                    "Không đọc được mic"
                } else {
                    "Cannot read mic"
                },
            );
            return;
        };
        let saved = std::fs::read_to_string(&saved_path)
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok());
        let (new, remember) = macplan::mic_toggle(cur, saved);
        if sys::osascript(&format!("set volume input volume {new}")).is_none() {
            sys::notify(
                "PieWheel",
                if vi {
                    "Không đổi được mic"
                } else {
                    "Cannot change mic"
                },
            );
            return;
        }
        match remember {
            Some(v) => {
                let _ = std::fs::create_dir_all(config::app_data_dir());
                let _ = std::fs::write(&saved_path, v.to_string());
            }
            None => {
                let _ = std::fs::remove_file(&saved_path);
            }
        }
        let msg = match (new == 0, vi) {
            (true, true) => "🎙 Đã tắt mic".to_string(),
            (true, false) => "🎙 Mic muted".to_string(),
            (false, true) => format!("🎙 Đã bật mic ({new}%)"),
            (false, false) => format!("🎙 Mic on ({new}%)"),
        };
        sys::notify("PieWheel", &msg);
    });
}

fn custom(a: &profiles::CustomAction, vi: bool) {
    match a.kind.trim() {
        "keys" => {
            if need_ax(vi) && !sys::post_combo(&a.value) {
                sys::notify("PieWheel", &format!("{} ✕ {}", a.label, a.value));
            }
        }
        "url" => {
            sys::open(&[a.value.trim()]);
        }
        "open" => {
            let v = a.value.trim();
            if std::path::Path::new(v).exists() || v.contains("://") {
                sys::open(&[v]);
            } else {
                sys::open(&["-a", v]);
            }
        }
        "run" => {
            let act = a.clone();
            std::thread::spawn(move || {
                let prog = act.value.trim();
                if prog.is_empty() {
                    return;
                }
                let text = if act.args.contains("{text}") {
                    sys::clipboard_text()
                } else {
                    String::new()
                };
                let file = if act.args.contains("{file}") {
                    sys::finder_selection()
                        .and_then(|v| v.into_iter().next())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                // Tách tham số trực tiếp thành argv, không bao giờ gọi `/bin/sh -c`.
                let argv = macplan::split_posix_args(&act.args, &text, &file);
                if let Err(e) = std::process::Command::new(prog).args(&argv).spawn() {
                    sys::notify(&act.label, &format!("{prog}: {e}"));
                }
            });
        }
        other => {
            sys::notify(
                &a.label,
                &format!(
                    "{}: \"{other}\"",
                    if vi {
                        "Loại hành động không hỗ trợ"
                    } else {
                        "Unsupported action kind"
                    }
                ),
            );
        }
    }
}

fn run_action(
    act: MacAction,
    target: Option<sys::Target>,
    cfg: &config::AppConfig,
    profile: usize,
) {
    let vi = cfg.is_vi();
    log_line(&format!("macOS: chạy {act:?}"));
    let pid = target.as_ref().map(|t| t.pid).unwrap_or(0);
    let bundle = target.map(|t| t.bundle).unwrap_or_default();
    let cmd = macplan::FLAG_COMMAND;
    match act {
        MacAction::Maximize
        | MacAction::Minimize
        | MacAction::NextDisplay
        | MacAction::Snap(_)
        | MacAction::Place(_) => {
            window_action(act, pid, vi);
        }
        MacAction::Lens => lens(vi),
        MacAction::LensImage => {
            std::thread::spawn(sys::capture_region_to_clipboard);
        }
        MacAction::LensHistory => show_history_menu(vi),
        MacAction::FinderSubmit => finder_submit(cfg.clone()),
        MacAction::SubmitLog => show_submit_log(vi),
        MacAction::FinderCopyPath => finder(false, vi),
        MacAction::FinderTerminal => finder(true, vi),
        MacAction::BrowserCopyLink => browser_link(bundle, false, vi),
        MacAction::BrowserMdLink => browser_link(bundle, true, vi),
        MacAction::CodeFormat => {
            if need_ax(vi) {
                sys::post_keys(0x03, macplan::FLAG_SHIFT | macplan::FLAG_OPTION);
                // ⇧⌥F
            }
        }
        MacAction::CodePalette => {
            if need_ax(vi) {
                sys::post_keys(0x23, cmd | macplan::FLAG_SHIFT); // ⇧⌘P
            }
        }
        MacAction::CodeTerminal => {
            if need_ax(vi) {
                sys::post_keys(0x32, macplan::FLAG_CONTROL); // ⌃`
            }
        }
        MacAction::MissionControl => {
            sys::open(&["-a", "Mission Control"]);
        }
        MacAction::QuickNote => quick_note(vi),
        MacAction::MicToggle => mic_toggle(vi),
        MacAction::Text(m) => text_action(m, vi),
        MacAction::Custom(i) => {
            if let Some(a) = cfg.profiles.get(profile).and_then(|p| p.actions.get(i)) {
                custom(a, vi);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------

fn add_item(menu: Id, target: Id, title: &str, tag: isize, checked: bool) -> Id {
    unsafe {
        let action = if tag == 0 {
            std::ptr::null_mut()
        } else {
            sel("menuAction:")
        };
        let item: Id = send3(
            send(cls("NSMenuItem"), "alloc"),
            "initWithTitle:action:keyEquivalent:",
            ns_string(title),
            action,
            ns_string(""),
        );
        if tag != 0 {
            let _: () = send1(item, "setTarget:", target);
            let _: () = send1(item, "setTag:", tag);
        }
        if checked {
            let _: () = send1(item, "setState:", 1isize);
        }
        let _: () = send1(menu, "addItem:", item);
        let _: () = send(item, "release");
        item
    }
}

fn separator(menu: Id) {
    unsafe {
        let _: () = send1(
            menu,
            "addItem:",
            send::<Id>(cls("NSMenuItem"), "separatorItem"),
        );
    }
}

fn submenu(menu: Id, target: Id, title: &str) -> Id {
    unsafe {
        let item = add_item(menu, target, title, 0, false);
        let sub: Id = send1(
            send(cls("NSMenu"), "alloc"),
            "initWithTitle:",
            ns_string(title),
        );
        let _: () = send1(item, "setSubmenu:", sub);
        let _: () = send(sub, "release");
        sub
    }
}

fn launch_agent_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home).join("Library/LaunchAgents/io.github.piewheel.plist")
}

fn fill_menu(a: &App, menu: Id) {
    let vi = a.vi();
    let t = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    let tg = a.target_obj;
    unsafe {
        let _: () = send(menu, "removeAllItems");
    }
    add_item(menu, tg, &format!("PieWheel {VERSION}"), 0, false);
    if let Some(v) = NEW_VERSION.lock().ok().and_then(|g| g.clone()) {
        add_item(
            menu,
            tg,
            &format!("⬆ {} {v}…", t("Tải bản mới", "Download")),
            TAG_UPDATE,
            false,
        );
    }
    add_item(
        menu,
        tg,
        &format!(
            "{} {}",
            t("Giữ", "Hold"),
            macplan::hotkey_label(&a.cfg.mac_hotkey)
        ),
        0,
        false,
    );
    separator(menu);
    let hk = submenu(menu, tg, &t("Phím kích hoạt", "Trigger key"));
    for (i, h) in macplan::HOTKEYS.iter().enumerate() {
        let on = a.cfg.mac_hotkey.eq_ignore_ascii_case(h);
        add_item(
            hk,
            tg,
            &macplan::hotkey_label(h),
            TAG_HOTKEY + i as isize,
            on,
        );
    }
    let tm = submenu(
        menu,
        tg,
        &t("Văn bản (cánh 10h)", "Text tools (10 o'clock)"),
    );
    for m in TextMode::ALL {
        add_item(
            tm,
            tg,
            m.label(vi),
            TAG_TEXTMODE + m.index() as isize,
            a.cfg.text_mode == m.index(),
        );
    }
    if !a.cfg.profiles.is_empty() {
        let pm = submenu(menu, tg, &t("Profile", "Profile"));
        for (i, p) in a.cfg.profiles.iter().enumerate().take(20) {
            add_item(
                pm,
                tg,
                &p.name,
                TAG_PROFILE + i as isize,
                a.cfg.active_profile == i,
            );
        }
    }
    let am = submenu(menu, tg, &t("Màu nhấn", "Accent color"));
    add_item(
        am,
        tg,
        &t("Mặc định", "Default"),
        TAG_ACCENT_AUTO,
        a.cfg.accent_color.is_empty(),
    );
    const NAMES: [(&str, &str); 8] = [
        ("Xanh dương", "Blue"),
        ("Tím", "Purple"),
        ("Hồng", "Pink"),
        ("Đỏ", "Red"),
        ("Cam", "Orange"),
        ("Vàng", "Yellow"),
        ("Xanh lá", "Green"),
        ("Xanh ngọc", "Teal"),
    ];
    for (i, rgb) in theme::ACCENT_PALETTE.iter().enumerate() {
        let on = theme::parse_hex(&a.cfg.accent_color) == Some(*rgb);
        let (v, e) = NAMES[i % NAMES.len()];
        add_item(
            am,
            tg,
            &format!("● {}", t(v, e)),
            TAG_ACCENT + i as isize,
            on,
        );
    }
    let lm = submenu(menu, tg, &t("Ngôn ngữ", "Language"));
    add_item(lm, tg, "Tiếng Việt", TAG_LANG_VI, vi);
    add_item(lm, tg, "English", TAG_LANG_EN, !vi);
    separator(menu);
    add_item(
        menu,
        tg,
        &t("Lịch sử SnapLens…", "SnapLens history…"),
        TAG_HISTORY,
        false,
    );
    add_item(
        menu,
        tg,
        &t("Hướng dẫn sử dụng", "Quick tour"),
        TAG_TUTORIAL,
        false,
    );
    separator(menu);
    let ax = sys::ax_trusted(false);
    add_item(
        menu,
        tg,
        &if ax {
            t("Đã có quyền Trợ năng", "Accessibility granted")
        } else {
            t("Cấp quyền Trợ năng…", "Grant Accessibility…")
        },
        TAG_AX,
        ax,
    );
    add_item(
        menu,
        tg,
        &t(
            "Cấp quyền ghi màn hình (SnapLens)…",
            "Screen Recording (SnapLens)…",
        ),
        TAG_SCREEN,
        false,
    );
    add_item(
        menu,
        tg,
        &t("Khởi động cùng máy", "Launch at login"),
        TAG_AUTOSTART,
        launch_agent_path().exists(),
    );
    add_item(menu, tg, &t("Cài đặt…", "Settings…"), TAG_SETTINGS, false);
    add_item(
        menu,
        tg,
        &t("Sửa config.json…", "Edit config.json…"),
        TAG_CONFIG,
        false,
    );
    add_item(
        menu,
        tg,
        &t("Mở thư mục dữ liệu", "Open data folder"),
        TAG_FOLDER,
        false,
    );
    separator(menu);
    add_item(
        menu,
        tg,
        &t("Thoát PieWheel", "Quit PieWheel"),
        TAG_QUIT,
        false,
    );
}

fn save(a: &mut App) {
    if let Err(e) = config::save_config(&a.cfg) {
        log_line(&format!("macOS: lưu config lỗi: {e}"));
    }
}

fn apply_accent(cfg: &config::AppConfig) {
    theme::set_user_accent(theme::parse_hex(&cfg.accent_color));
    super::hud::set_enabled(cfg.island_hud);
}

fn on_menu(tag: isize) {
    if tag >= TAG_LOG_ITEM {
        let log = crate::submit_pro::read_log(&crate::submit_pro::log_path());
        if let Some(e) = log.get((tag - TAG_LOG_ITEM) as usize) {
            let p = std::path::Path::new(&e.to);
            if p.exists() {
                sys::open(&["-R", &e.to]);
            } else if let Some(d) = p.parent() {
                sys::open(&[&d.to_string_lossy()]);
            }
        }
        return;
    }
    if tag >= TAG_HIST_ITEM {
        let i = (tag - TAG_HIST_ITEM) as usize;
        let item = HISTORY.lock().ok().and_then(|h| h.get(i).cloned());
        if let Some(s) = item {
            sys::set_clipboard_text(&s);
            let vi = with_app(|a| a.vi()).unwrap_or(true);
            sys::notify(if vi { "Đã copy" } else { "Copied" }, &preview(&s));
        }
        return;
    }
    let mut history = false;
    let mut settings = false;
    with_app(|a| {
        let vi = a.vi();
        match tag {
            TAG_TUTORIAL => {
                a.tutorial = Some(0);
                let hint = a.hint().unwrap_or_default();
                sys::notify(
                    if vi {
                        "Hướng dẫn PieWheel"
                    } else {
                        "PieWheel tour"
                    },
                    &hint,
                );
            }
            TAG_AX => {
                if !sys::ax_trusted(true) {
                    sys::open(&[
                        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                    ]);
                }
            }
            TAG_SCREEN => {
                sys::open(&[
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
                ]);
            }
            TAG_AUTOSTART => toggle_autostart(),
            TAG_CONFIG => {
                save_if_missing(a);
                let p = config::config_file_path().to_string_lossy().into_owned();
                sys::open(&["-t", &p]);
            }
            TAG_SETTINGS => settings = true,
            TAG_FOLDER => {
                let d = config::app_data_dir();
                let _ = std::fs::create_dir_all(&d);
                sys::open(&[&d.to_string_lossy()]);
            }
            TAG_HISTORY => history = true,
            TAG_UPDATE => {
                sys::open(&[&format!("{}/releases/latest", env!("CARGO_PKG_REPOSITORY"))]);
            }
            TAG_QUIT => quit(),
            TAG_LANG_VI | TAG_LANG_EN => {
                a.cfg.language = if tag == TAG_LANG_VI { "vi" } else { "en" }.into();
                save(a);
            }
            t if (TAG_HOTKEY..TAG_HOTKEY + macplan::HOTKEYS.len() as isize).contains(&t) => {
                a.cfg.mac_hotkey = macplan::HOTKEYS[(t - TAG_HOTKEY) as usize].to_string();
                save(a);
                register_hotkey(a);
            }
            t if (TAG_TEXTMODE..TAG_TEXTMODE + 4).contains(&t) => {
                a.cfg.text_mode = (t - TAG_TEXTMODE) as usize;
                save(a);
            }
            t if (TAG_PROFILE..TAG_PROFILE + 20).contains(&t) => {
                a.cfg.active_profile = (t - TAG_PROFILE) as usize;
                save(a);
            }
            TAG_ACCENT_AUTO => {
                a.cfg.accent_color.clear();
                apply_accent(&a.cfg);
                save(a);
                set_status_icon(a);
            }
            t if (TAG_ACCENT..TAG_ACCENT + 8).contains(&t) => {
                let rgb = theme::ACCENT_PALETTE[(t - TAG_ACCENT) as usize];
                a.cfg.accent_color = format!("#{rgb:06x}");
                apply_accent(&a.cfg);
                save(a);
                set_status_icon(a);
            }
            _ => {}
        }
    });
    if settings {
        if let Some(cfg) = with_app(|a| a.cfg.clone()) {
            super::settings::open(cfg);
        }
    }
    if history {
        let vi = with_app(|a| a.vi()).unwrap_or(true);
        show_history_menu(vi);
    }
}

fn save_if_missing(a: &mut App) {
    if !config::config_file_path().exists() {
        save(a);
    }
}

fn toggle_autostart() {
    let p = launch_agent_path();
    if p.exists() {
        let _ = std::fs::remove_file(&p);
        return;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    // Chạy từ PieWheel.app → mở bằng `open -a` để macOS nhận đúng bundle (quyền Trợ năng).
    let exe_s = exe.to_string_lossy().into_owned();
    let args = match exe_s.find(".app/Contents/MacOS/") {
        Some(i) => format!(
            "<string>/usr/bin/open</string><string>-a</string><string>{}</string>",
            xml_escape(&exe_s[..i + 4])
        ),
        None => format!("<string>{}</string>", xml_escape(&exe_s)),
    };
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\
         <key>Label</key><string>io.github.piewheel</string>\
         <key>ProgramArguments</key><array>{args}</array>\
         <key>RunAtLoad</key><true/></dict></plist>\n"
    );
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, plist);
}

pub(super) fn autostart_enabled() -> bool {
    launch_agent_path().exists()
}

/// Cửa sổ Cài đặt vừa lưu → áp dụng ngay (phím, màu, ngôn ngữ, khởi động cùng máy).
pub(super) fn apply_settings(cfg: config::AppConfig, autostart: bool) {
    with_app(|a| {
        a.cfg = cfg;
        apply_accent(&a.cfg);
        register_hotkey(a);
        sync_status_item(a);
        set_status_icon(a);
    });
    if autostart != autostart_enabled() {
        toggle_autostart();
    }
}

/// Cấu hình đang dùng (cho E2E).
pub(super) fn current_config() -> Option<config::AppConfig> {
    with_app(|a| a.cfg.clone())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Menu nổi tại con trỏ: 10 kết quả SnapLens gần nhất, chọn = copy lại.
fn show_history_menu(vi: bool) {
    let items: Vec<(String, isize)> = HISTORY
        .lock()
        .map(|h| {
            h.iter()
                .enumerate()
                .map(|(i, s)| (preview(s), TAG_HIST_ITEM + i as isize))
                .collect()
        })
        .unwrap_or_default();
    let empty = if vi {
        "Chưa có kết quả SnapLens nào"
    } else {
        "No SnapLens results yet"
    };
    popup_menu(&items, empty);
}

/// Menu nổi tại con trỏ: 10 lần nộp bài gần nhất, chọn = hiện file trong Finder.
fn show_submit_log(vi: bool) {
    let items: Vec<(String, isize)> = crate::submit_pro::read_log(&crate::submit_pro::log_path())
        .iter()
        .take(10)
        .enumerate()
        .map(|(i, e)| {
            let name = std::path::Path::new(&e.to)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (
                format!("{} · {name}", crate::submit_pro::pretty_time(&e.time)),
                TAG_LOG_ITEM + i as isize,
            )
        })
        .collect();
    let empty = if vi {
        "Chưa nộp bài nào"
    } else {
        "No submissions yet"
    };
    popup_menu(&items, empty);
}

fn popup_menu(items: &[(String, isize)], empty: &str) {
    let Some(target) = with_app(|a| a.target_obj) else {
        return;
    };
    autorelease(|| unsafe {
        let menu: Id = send1(
            send(cls("NSMenu"), "alloc"),
            "initWithTitle:",
            ns_string("PieWheel"),
        );
        if items.is_empty() {
            add_item(menu, target, empty, 0, false);
        }
        for (title, tag) in items {
            let mut p = title.clone();
            if p.chars().count() > 60 {
                p = format!("{}…", p.chars().take(60).collect::<String>());
            }
            add_item(menu, target, &p, *tag, false);
        }
        let (x, y) = sys::cursor();
        let pt = CGPoint {
            x,
            y: sys::main_height() - y,
        };
        let prev = sys::frontmost();
        let app: Id = send(cls("NSApplication"), "sharedApplication");
        let _: () = send1(app, "activateIgnoringOtherApps:", YES);
        let _: Bool = send3(
            menu,
            "popUpMenuPositioningItem:atLocation:inView:",
            NIL,
            pt,
            NIL,
        );
        let _: () = send(menu, "release");
        // Trả focus về app đang dùng trước đó.
        if let Some(p) = prev {
            let ra: Id = send1(
                cls("NSRunningApplication"),
                "runningApplicationWithProcessIdentifier:",
                p.pid,
            );
            if !ra.is_null() {
                let _: Bool = send1(ra, "activateWithOptions:", 0usize);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Icon thanh menu
// ---------------------------------------------------------------------------

mod art {
    include!("../icon_art.rs");
}

/// CGImage icon PieWheel `px`² (cần `CGImageRelease`).
fn icon_cgimage(px: u32) -> CGImageRef {
    let data = art::pixels(px, theme::accent_rgb());
    let mut rgba: Vec<u8> = Vec::with_capacity(data.len() * 4);
    for p in data {
        let a = (p >> 24) & 0xff;
        let pm = |c: u32| ((c * a + 127) / 255) as u8;
        rgba.extend_from_slice(&[
            pm((p >> 16) & 0xff),
            pm((p >> 8) & 0xff),
            pm(p & 0xff),
            a as u8,
        ]);
    }
    unsafe {
        let cs = CGColorSpaceCreateDeviceRGB();
        let n = px as usize;
        let ctx = CGBitmapContextCreate(rgba.as_mut_ptr() as *mut _, n, n, 8, n * 4, cs, 1);
        let img = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
        img
    }
}

/// NSImage từ icon PieWheel.
fn icon_image(px: u32, pt: f64) -> Id {
    unsafe {
        let img = icon_cgimage(px);
        let ns: Id = send2(
            send(cls("NSImage"), "alloc"),
            "initWithCGImage:size:",
            img,
            CGSize {
                width: pt,
                height: pt,
            },
        );
        CGImageRelease(img);
        ns
    }
}

fn set_status_icon(a: &App) {
    unsafe {
        let button: Id = send(a.status_item, "button");
        if button.is_null() {
            return;
        }
        let img = icon_image(36, 18.0);
        let _: () = send1(button, "setImage:", img);
        let _: () = send(img, "release");
        let _: () = send1(button, "setToolTip:", ns_string("PieWheel"));
    }
}

// ---------------------------------------------------------------------------
// Phím nóng
// ---------------------------------------------------------------------------

fn install_hotkey_handler() {
    let specs = [
        EventTypeSpec {
            class: EVENT_CLASS_KEYBOARD,
            kind: EVENT_HOTKEY_PRESSED,
        },
        EventTypeSpec {
            class: EVENT_CLASS_KEYBOARD,
            kind: EVENT_HOTKEY_RELEASED,
        },
    ];
    unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            on_hotkey,
            2,
            specs.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
}

fn register_hotkey(a: &mut App) -> bool {
    unsafe {
        if !a.hotkey.is_null() {
            UnregisterEventHotKey(a.hotkey);
            a.hotkey = std::ptr::null_mut();
        }
        let combo = macplan::mac_combo(&a.cfg.mac_hotkey).or_else(|| macplan::mac_combo("Alt+Q"));
        let Some((code, flags)) = combo else {
            return false;
        };
        let id = EventHotKeyID {
            signature: u32::from_be_bytes(*b"PWhk"),
            id: 1,
        };
        let err = RegisterEventHotKey(
            code as u32,
            macplan::carbon_mods(flags),
            id,
            GetApplicationEventTarget(),
            0,
            &mut a.hotkey,
        );
        if err != 0 {
            log_line(&format!("macOS: RegisterEventHotKey lỗi {err}"));
        }
        err == 0
    }
}

// ---------------------------------------------------------------------------
// Khởi động
// ---------------------------------------------------------------------------

fn pid_path() -> std::path::PathBuf {
    config::app_data_dir().join("piewheel.pid")
}

/// Đã có PieWheel khác đang chạy?
fn already_running() -> bool {
    let Ok(s) = std::fs::read_to_string(pid_path()) else {
        return false;
    };
    let Ok(pid) = s.trim().parse::<u32>() else {
        return false;
    };
    if pid == std::process::id() {
        return false;
    }
    std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .contains("piewheel")
        })
        .unwrap_or(false)
}

/// Self-test: vẽ thử ra PNG + kiểm tra pixel, hiện vòng tròn thật ~1,5 giây rồi thoát.
fn self_test(a: &mut App, shot: Option<std::path::PathBuf>) -> i32 {
    let mut ok = true;
    let mut check = |cond: bool, what: &str| {
        if !cond {
            ok = false;
            log_line(&format!("macOS self-test FAIL: {what}"));
            eprintln!("FAIL: {what}");
        }
    };
    ensure_panel(a);
    check(!a.panel.is_null() && !a.view.is_null(), "tạo NSPanel");
    check(
        a.status_item.is_null() == a.cfg.mac_hide_icon,
        "icon thanh menu theo cài đặt",
    );
    check(!a.hotkey.is_null(), "đăng ký phím nóng");
    // Trạng thái mẫu: trỏ cánh 9h, vòng phụ đã bung, chip 2 đang chọn, đang hướng dẫn bước 2.
    a.open = true;
    a.target = Some(sys::Target {
        pid: 1,
        bundle: "com.google.Chrome".into(),
        name: "Chrome".into(),
    });
    a.kind = AppKind::Browser;
    a.tutorial = Some(2);
    a.tracker.current = Some(Slot::SnapLeft);
    a.chips = a.chips_for(Slot::SnapLeft);
    check(a.chips.len() >= 4, "chip cánh 9h");
    a.tracker.open_sub(Slot::SnapLeft);
    a.tracker.sub_current = Some(1);
    a.sub_hover = (0..a.chips.len())
        .map(|i| Spring::new(if i == 1 { 1.0 } else { 0.0 }, 1.0, 1.0))
        .collect();
    a.hover = std::array::from_fn(|i| {
        Spring::new(
            if Slot::ALL[i] == Slot::SnapLeft {
                1.0
            } else {
                0.0
            },
            1.0,
            1.0,
        )
    });
    a.center_hover = Spring::new(0.0, 1.0, 1.0);
    a.scale = Spring::new(1.0, 1.0, 1.0);
    a.opacity = Spring::new(1.0, 1.0, 1.0);
    a.sub_open = Spring::new(1.0, 1.0, 1.0);
    let (img, px) = a.with_view(|v| draw::render_offscreen(v, 2.0));
    check(!img.is_null(), "vẽ offscreen");
    let n = (WINDOW_DIP * 2.0) as usize;
    let alpha = |x: f32, y: f32| px[((y * 2.0) as usize * n + (x * 2.0) as usize) * 4 + 3];
    let c = WINDOW_DIP / 2.0;
    check(alpha(c, c) > 200, "nút tâm có màu");
    check(alpha(c, c - 90.0) > 200, "cánh 12h có màu");
    let ang = geometry::chip_angles(Slot::SnapLeft.angle(), a.chips.len())[0];
    let (chx, chy) = geometry::polar(c, c, geometry::SUB_R, ang);
    check(alpha(chx, chy) > 150, "chip vòng phụ có màu");
    check(alpha(4.0, WINDOW_DIP - 4.0) == 0, "góc dưới trong suốt");
    if let Some(p) = &shot {
        check(draw::save_png(img, p), "ghi PNG");
        // Thêm 1 ảnh tiếng Anh, không vòng phụ.
        a.cfg.language = "en".into();
        a.tutorial = None;
        a.tracker = Tracker::default();
        a.tracker.current = Some(Slot::SnapLens);
        a.hover = std::array::from_fn(|i| Spring::new(if i == 1 { 1.0 } else { 0.0 }, 1.0, 1.0));
        let (img2, _) = a.with_view(|v| draw::render_offscreen(v, 2.0));
        let p2 = p.with_file_name(format!(
            "{}_en.png",
            p.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        ));
        check(draw::save_png(img2, &p2), "ghi PNG tiếng Anh");
        unsafe { CGImageRelease(img2) };
        a.cfg.language = "vi".into();
    }
    unsafe { CGImageRelease(img) };
    // Logic thao tác cửa sổ thuần trên màn hình thật.
    let screens = sys::work_areas();
    check(!screens.is_empty(), "đọc vùng làm việc màn hình");
    if let Some(w) = screens.first() {
        let r = layout::next_snap(
            layout::Side::Left,
            &crate::layout::Rect::new(10, 10, 300, 300),
            w,
            &screens,
        );
        check(r.width() > 0 && r.left == w.left, "tính snap trái");
    }
    let (x, y) = sys::cursor();
    check(x.is_finite() && y.is_finite(), "đọc vị trí chuột");
    // Hiện vòng tròn thật giữa màn hình chính.
    let b = unsafe { CGDisplayBounds(CGMainDisplayID()) };
    a.tracker = Tracker::default();
    a.target = None;
    show_at(a, (b.size.width / 2.0, b.size.height / 2.0));
    a.tutorial = Some(1);
    let code = if ok { 0 } else { 1 };
    log_line(&format!(
        "macOS self-test: {}",
        if ok { "OK" } else { "LỖI" }
    ));
    code
}

/// JSON của release mới nhất (thử lại 3 lần). Có `GH_TOKEN` (CI) thì gửi kèm để tránh giới hạn
/// lượt gọi API ẩn danh; máy người dùng bình thường không có biến này.
fn latest_release_json() -> Result<String, String> {
    let repo = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/");
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut last = String::new();
    for i in 0..3 {
        if i > 0 {
            std::thread::sleep(Duration::from_secs(3));
        }
        let mut cmd = std::process::Command::new("/usr/bin/curl");
        cmd.args([
            "-sSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-m",
            "20",
            "-H",
            "User-Agent: PieWheel",
        ]);
        if let Ok(t) = std::env::var("GH_TOKEN") {
            if !t.is_empty() {
                cmd.args(["-H", &format!("Authorization: Bearer {t}")]);
            }
        }
        match cmd.arg(&url).output() {
            Ok(o) => {
                let json = String::from_utf8_lossy(&o.stdout).into_owned();
                if macplan::latest_tag(&json).is_some() {
                    return Ok(json);
                }
                last = json.chars().take(160).collect();
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("không đọc được release mới nhất: {last}"))
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_ui_busy() -> bool {
    WHEEL_OPEN.load(Ordering::Acquire) || super::settings::is_open_atomic()
}

/// Đọc bản mới nhất trên GitHub Releases (tối đa 1 lần/24h, chỉ đọc số phiên bản).
fn check_update(vi: bool) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        let now = now_unix_secs();
        let cfg = config::load_config();
        if !macplan::update_due(cfg.check_updates, cfg.update_checked_at, now) {
            return;
        }
        let Ok(json) = latest_release_json() else {
            return;
        };
        // Đọc lại config mới nhất sau khi chờ mạng để không ghi đè thay đổi user vừa lưu.
        let mut fresh_cfg = config::load_config();
        if !fresh_cfg.load_failed {
            fresh_cfg.update_checked_at = now_unix_secs();
            let _ = config::save_config(&fresh_cfg);
        }
        let Some(tag) = macplan::latest_tag(&json) else {
            return;
        };
        if !macplan::is_newer(&tag, VERSION) {
            return;
        }
        if let Ok(mut g) = NEW_VERSION.lock() {
            *g = Some(tag.clone());
        }
        // Chờ tới khi vòng tròn và cửa sổ Cài đặt đóng hẳn mới thay app và thoát.
        while is_ui_busy() {
            std::thread::sleep(Duration::from_secs(5));
        }
        match self_update(&json) {
            Ok(()) => {
                sys::notify(
                    "PieWheel",
                    &if vi {
                        format!("Đã cập nhật lên {tag}. Nếu snap/Text Tools không chạy, hãy bật lại PieWheel trong Accessibility.")
                    } else {
                        format!("Updated to {tag}. If snapping stops working, re-enable PieWheel under Accessibility.")
                    },
                );
                while is_ui_busy() {
                    std::thread::sleep(Duration::from_secs(2));
                }
                std::process::exit(0);
            }
            Err(e) => {
                log_line(&format!("macOS: tự cập nhật không được ({e}) → chỉ báo"));
                sys::notify(
                    "PieWheel",
                    &if vi {
                        format!("Có bản mới {tag} — mở icon trên thanh menu để tải.")
                    } else {
                        format!("{tag} is available — open the menu bar icon to download.")
                    },
                );
            }
        }
    });
}

/// Tải `.zip` bản mới, so kích thước + SHA-256 với GitHub, giải nén, thay `PieWheel.app`
/// rồi mở bản mới. Bước nào sai thì giữ nguyên bản cũ.
fn self_update(json: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().into_owned();
    let bundle = macplan::bundle_of(&exe)
        .ok_or("không chạy từ PieWheel.app")?
        .to_string();
    let (url, size, sha) = macplan::mac_asset(json).ok_or("release không có file macOS")?;
    let dir = sys::temp_dir().join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("PieWheel.zip");
    let ok = std::process::Command::new("/usr/bin/curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-m",
            "300",
            "-o",
        ])
        .arg(&zip)
        .arg(&url)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("tải lỗi".into());
    }
    let got = std::fs::metadata(&zip).map(|m| m.len()).unwrap_or(0);
    if got != size {
        return Err(format!("sai kích thước {got} ≠ {size}"));
    }
    let out = std::process::Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(&zip)
        .output()
        .map_err(|e| e.to_string())?;
    let hash = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if hash != sha {
        return Err("sai SHA-256".into());
    }
    let unz = dir.join("new");
    let ok = std::process::Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(&zip)
        .arg(&unz)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let new_app = unz.join("PieWheel.app");
    if !ok || !new_app.join("Contents/MacOS/piewheel").exists() {
        return Err("giải nén lỗi".into());
    }
    // Đảm bảo vòng chọn / cửa sổ Cài đặt đã đóng hẳn trước khi thay bundle và mở bản mới.
    while is_ui_busy() {
        std::thread::sleep(Duration::from_secs(2));
    }
    // Đổi chỗ: bản cũ → .old, bản mới vào đúng chỗ; lỗi thì trả bản cũ về.
    let old = format!("{bundle}.old");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&bundle, &old).map_err(|e| format!("không ghi được {bundle}: {e}"))?;
    if let Err(e) = std::process::Command::new("/usr/bin/ditto")
        .arg(&new_app)
        .arg(&bundle)
        .status()
    {
        let _ = std::fs::rename(&old, &bundle);
        return Err(e.to_string());
    }
    if !std::path::Path::new(&bundle)
        .join("Contents/MacOS/piewheel")
        .exists()
    {
        let _ = std::fs::remove_dir_all(&bundle);
        let _ = std::fs::rename(&old, &bundle);
        return Err("chép bản mới lỗi".into());
    }
    let _ = std::fs::remove_file(pid_path());
    let script = format!(
        "sleep 1; /usr/bin/open -n {}; rm -rf {}",
        sys::sh_quote(&bundle),
        sys::sh_quote(&old)
    );
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Menu Edit ẩn để ⌘C / ⌘V / ⌘A / ⌘Z / ⌘W dùng được trong cửa sổ Cài đặt.
fn install_edit_menu(nsapp: Id) {
    unsafe {
        let bar: Id = send1(
            send(cls("NSMenu"), "alloc"),
            "initWithTitle:",
            ns_string(""),
        );
        let app_item: Id = send(send(cls("NSMenuItem"), "alloc"), "init");
        let _: () = send1(bar, "addItem:", app_item);
        let edit_item: Id = send(send(cls("NSMenuItem"), "alloc"), "init");
        let _: () = send1(bar, "addItem:", edit_item);
        let edit: Id = send1(
            send(cls("NSMenu"), "alloc"),
            "initWithTitle:",
            ns_string("Edit"),
        );
        for (title, action, key) in [
            ("Undo", "undo:", "z"),
            ("Cut", "cut:", "x"),
            ("Copy", "copy:", "c"),
            ("Paste", "paste:", "v"),
            ("Select All", "selectAll:", "a"),
            ("Close", "performClose:", "w"),
        ] {
            let it: Id = send3(
                send(cls("NSMenuItem"), "alloc"),
                "initWithTitle:action:keyEquivalent:",
                ns_string(title),
                sel(action),
                ns_string(key),
            );
            let _: () = send1(edit, "addItem:", it);
        }
        let _: () = send1(edit_item, "setSubmenu:", edit);
        let _: () = send1(nsapp, "setMainMenu:", bar);
    }
}

/// Ghi bộ PNG cho `iconutil` (đóng gói `.app`).
fn write_iconset(dir: &std::path::Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let mut ok = true;
    for base in [16u32, 32, 128, 256, 512] {
        for (k, suffix) in [(1u32, ""), (2, "@2x")] {
            let img = icon_cgimage(base * k);
            ok &= draw::save_png(img, &dir.join(format!("icon_{base}x{base}{suffix}.png")));
            unsafe { CGImageRelease(img) };
        }
    }
    ok
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if let Some(d) = args.iter().find_map(|a| a.strip_prefix("--write-iconset=")) {
        let ok = write_iconset(std::path::Path::new(d));
        std::process::exit(if ok { 0 } else { 1 });
    }
    // Đo "sàn" RAM của macOS (CI): app AppKit rỗng + 1 icon thanh menu, không có PieWheel.
    // CI: giữ phím nóng 1,5 s rồi thả (kiểm tra helper ở chế độ ẩn icon).
    if let Some(c) = args
        .iter()
        .find_map(|a| a.strip_prefix("--post-hotkey-test="))
    {
        let Some((code, flags)) = macplan::mac_combo(c) else {
            std::process::exit(2);
        };
        sys::post_key(code, flags, true);
        std::thread::sleep(Duration::from_millis(1500));
        sys::post_key(code, flags, false);
        std::process::exit(0);
    }
    let noicon = has("--bare-idle=noicon");
    if has("--bare-idle") || noicon {
        unsafe {
            let nsapp: Id = send(cls("NSApplication"), "sharedApplication");
            let _: Bool = send1(nsapp, "setActivationPolicy:", 1isize);
            if noicon {
                let _: () = send(nsapp, "run");
                return;
            }
            let bar: Id = send(cls("NSStatusBar"), "systemStatusBar");
            let item: Id = send1(bar, "statusItemWithLength:", -1.0f64);
            let _: Id = send(item, "retain");
            let _: () = send1(send(item, "button"), "setTitle:", ns_string("PW"));
            let _: () = send(nsapp, "run");
        }
        return;
    }
    let self_test_mode = has("--self-test");
    let shot = args
        .iter()
        .find_map(|a| a.strip_prefix("--shot="))
        .map(std::path::PathBuf::from);
    // Trước kiểm tra "đang chạy": file pid nằm trong thư mục dữ liệu.
    if let Some(d) = args.iter().find_map(|a| a.strip_prefix("--data=")) {
        std::env::set_var("PIEWHEEL_DATA", d);
    }
    if !self_test_mode && already_running() {
        // Bản đang chạy (có thể đang ẩn icon) → bảo nó mở Cài đặt.
        unsafe {
            let dnc: Id = send(cls("NSDistributedNotificationCenter"), "defaultCenter");
            let _: () = send4(
                dnc,
                "postNotificationName:object:userInfo:deliverImmediately:",
                ns_string(SHOW_SETTINGS_NOTE),
                NIL,
                NIL,
                YES,
            );
        }
        eprintln!("PieWheel đang chạy rồi → mở Cài đặt.");
        return;
    }
    // Cập nhật ngay (E2E tự cập nhật trên CI): tải release mới nhất, kiểm tra, thay bundle.
    if has("--update-now") {
        match latest_release_json().and_then(|json| self_update(&json)) {
            Ok(()) => {
                println!("update ok");
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("update failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let e2e_dir = args
        .iter()
        .find_map(|a| a.strip_prefix("--e2e="))
        .map(std::path::PathBuf::from);
    let self_test_mode = self_test_mode || e2e_dir.is_some();
    let mut open_settings_later = false;
    let first_run = !self_test_mode && !config::config_file_path().exists();
    let cfg = config::load_config();
    apply_accent(&cfg);
    let _ = std::fs::create_dir_all(config::app_data_dir());
    if !self_test_mode {
        let _ = std::fs::write(pid_path(), std::process::id().to_string());
    }
    // Chế độ ẩn icon: helper đang nghe phím mà app được mở lại (Finder / Spotlight / Dock)
    // → dừng helper, hiện Cài đặt. Mở từ helper (bấm phím nóng) → mở vòng tròn.
    let from_helper = has("--from-helper");
    if !self_test_mode && stop_helper() && !from_helper {
        log_line("macOS: mở Cài đặt (mở lại app khi helper đang chạy)");
        open_settings_later = true;
    }
    log_line(&format!("macOS: khởi động PieWheel {VERSION}"));

    let nsapp = autorelease(|| unsafe {
        let nsapp: Id = send(cls("NSApplication"), "sharedApplication");
        let _: Bool = send1(nsapp, "setActivationPolicy:", 1isize); // Accessory: không icon Dock
        let target_cls = make_class(
            "PWTarget",
            "NSObject",
            &[
                ("menuAction:", menu_action as *const c_void, "v@:@"),
                (
                    "menuNeedsUpdate:",
                    menu_needs_update as *const c_void,
                    "v@:@",
                ),
                (
                    "applicationShouldHandleReopen:hasVisibleWindows:",
                    app_reopen as *const c_void,
                    "c@:@c",
                ),
                (
                    "showSettingsNote:",
                    show_settings_note as *const c_void,
                    "v@:@",
                ),
            ],
        );
        let target_obj: Id = send(send(target_cls, "alloc"), "init");
        let _: () = send1(nsapp, "setDelegate:", target_obj);
        let dnc: Id = send(cls("NSDistributedNotificationCenter"), "defaultCenter");
        let _: () = send4(
            dnc,
            "addObserver:selector:name:object:",
            target_obj,
            sel("showSettingsNote:"),
            ns_string(SHOW_SETTINGS_NOTE),
            NIL,
        );
        let (panel, view) = (NIL, NIL);

        let mut app = App {
            cfg,
            panel,
            view,
            status_item: NIL,
            target_obj,
            hotkey: std::ptr::null_mut(),
            timer: std::ptr::null_mut(),
            open: false,
            closing: false,
            sticky: false,
            center: (0.0, 0.0),
            target: None,
            kind: AppKind::Other,
            profile: 0,
            tracker: Tracker::default(),
            chips: Vec::new(),
            hover: [Spring::new(0.0, 520.0, 30.0); 6],
            center_hover: Spring::new(0.0, 520.0, 30.0),
            scale: Spring::new(0.0, 420.0, 24.0),
            opacity: Spring::new(0.0, 600.0, 46.0),
            sub_open: Spring::new(0.0, 520.0, 34.0),
            sub_hover: Vec::new(),
            last_frame: Instant::now(),
            opened_at: Instant::now(),
            tutorial: None,
            self_test: None,
            held_key: None,
            no_handoff: self_test_mode,
        };
        sync_status_item(&mut app);
        // Menu được điền khi mở (menuNeedsUpdate:) → không tốn RAM lúc nghỉ.
        install_hotkey_handler();
        register_hotkey(&mut app);

        if has("--self-test") {
            let code = self_test(&mut app, shot);
            app.self_test = Some((Instant::now() + Duration::from_millis(1500), code));
            start_timer(&mut app);
        } else if first_run {
            save(&mut app);
            open_settings_later = true;
            app.tutorial = Some(0);
            let hk = macplan::hotkey_label(&app.cfg.mac_hotkey);
            sys::notify(
                "PieWheel",
                &if app.cfg.mac_hide_icon {
                    format!(
                        "Giữ {hk} để mở vòng tròn. Mở lại PieWheel (Spotlight) để vào Cài đặt. · Hold {hk} for the wheel; reopen PieWheel for Settings."
                    )
                } else {
                    format!("Giữ {hk} để mở vòng tròn · Hold {hk} to open the wheel")
                },
            );
            if !sys::ax_trusted(false) {
                sys::ax_trusted(true);
            }
        }
        if !self_test_mode && app.cfg.check_updates {
            check_update(app.vi());
        }
        let cfg_now = app.cfg.clone();
        APP.with(|a| *a.borrow_mut() = Some(app));
        install_edit_menu(nsapp);
        if open_settings_later {
            super::settings::open(cfg_now);
        }
        if let Some(dir) = e2e_dir {
            super::e2e::schedule(dir);
        }
        schedule_trim(3.0);
        schedule_trim(10.0);
        // Chế độ ẩn icon: kiểm tra giao việc cho helper sau khi nghỉ đủ lâu.
        schedule_trim(IDLE_TRIM_SECS as f64 + 1.0);
        if from_helper {
            let t = CFRunLoopTimerCreate(
                std::ptr::null(),
                CFAbsoluteTimeGetCurrent(),
                0.0,
                0,
                0,
                on_helper_open,
                std::ptr::null_mut(),
            );
            CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
            CFRelease(t);
        }
        nsapp
    });
    // Pool khởi tạo đã xả → vào run loop (AppKit tự tạo pool cho mỗi sự kiện).
    unsafe {
        let _: () = send(nsapp, "run");
    }
}
