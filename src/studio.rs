//! PieWheel Studio — cửa sổ cài đặt (GDI, theme GitHub Dark Dimmed).
//! Tab *Chung*: MSSV / Họ tên / mẫu tên nộp bài, chế độ nộp, phím kích hoạt, ngôn ngữ,
//! khởi động cùng Windows, gửi thông báo sang Dynamic Island.
//! Tab *Profiles*: thêm / xóa / đặt mặc định profile, app tự kích hoạt, hành động riêng.
//! Chỉ tồn tại khi đang mở → không tốn RAM lúc rảnh.

use crate::capture::Dib;
use crate::config::{self, AppConfig};
use crate::profiles::{self, CustomAction, Profile};
use crate::submit::SubmitMode;
use crate::theme::{self, Rgba};
use crate::{actions, autostart, gdi, hook};
use std::cell::RefCell;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, SetBkColor, SetTextColor, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos,
    GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, LoadCursorW, RegisterClassExW,
    SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, HMENU, HTCAPTION, HTCLIENT,
    IDC_ARROW, MSG, SW_HIDE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WM_SETFONT, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_POPUP, WS_TABSTOP,
    WS_VISIBLE,
};

// Hằng số của EDIT control (nằm trong feature Win32_UI_Controls — khai báo tay cho gọn).
const ES_AUTOHSCROLL: u32 = 0x0080;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;
const EN_CHANGE: u32 = 0x0300;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_MOUSELEAVE: u32 = 0x02A3;
const IDOK: usize = 1;
const IDCANCEL: usize = 2;
const EM_SETSEL: u32 = 0x00B1;
const ID_EDIT: [usize; 3] = [101, 102, 103];
const ID_PNAME: usize = 201;
const ID_PAPPS: usize = 202;
/// Ô tên nút / giá trị của hàng `i` = `ID_RLABEL + i` / `ID_RVALUE + i`.
const ID_RLABEL: usize = 210;
const ID_RVALUE: usize = 220;
/// Số hàng hành động sửa được mỗi profile (hàng thừa trong config vẫn giữ nguyên).
const ROWS: usize = 6;
/// Số profile hiện trong danh sách.
const MAX_PROFILES: usize = 8;

/// Kích thước khung (DIP).
const W: f32 = 640.0;
const H: f32 = 470.0;
const PAD: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tog {
    Caps,
    AltRight,
    AltQ,
    Fullscreen,
    Autostart,
    Island,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    General,
    Profiles,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Toggle(Tog),
    Mode(SubmitMode),
    Lang(bool),
    Save,
    Cancel,
    OpenJson,
    Close,
    Tab(Page),
    ProfSel(usize),
    ProfAdd,
    ProfDel,
    ProfDefault,
    RowSlot(usize),
    RowKind(usize),
}

fn kind_label(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(vi, "Phím", "Keys"),
        "url" => "URL",
        "open" => tr(vi, "Mở", "Open"),
        "run" => tr(vi, "Chạy", "Run"),
        _ => "?",
    }
}

/// Gợi ý cách nhập giá trị theo loại (hiện ở chân trang khi ô giá trị đang được gõ).
fn kind_hint(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(vi, "Vd: Ctrl+Shift+T, Alt+F4", "e.g. Ctrl+Shift+T, Alt+F4"),
        "url" => tr(vi, "Vd: github.com", "e.g. github.com"),
        "open" => tr(vi, "Đường dẫn file / thư mục", "File or folder path"),
        _ => tr(
            vi,
            "Lệnh + tham số, {text} {file}",
            "Command + args, {text} {file}",
        ),
    }
}

/// Hàng mới / hàng trống: mặc định cánh 6h, loại URL.
fn blank_action() -> CustomAction {
    CustomAction {
        slot: "6h".into(),
        kind: "url".into(),
        ..Default::default()
    }
}

/// Bản sao để sửa: đủ `ROWS` hàng (hàng trống bị bỏ khi lưu).
fn padded(list: &[Profile]) -> Vec<Profile> {
    let mut v = list.to_vec();
    if v.is_empty() {
        v.push(Profile {
            name: "Profile 1".into(),
            ..Default::default()
        });
    }
    for p in &mut v {
        while p.actions.len() < ROWS {
            p.actions.push(blank_action());
        }
    }
    v
}

fn tr(vi: bool, v: &'static str, e: &'static str) -> &'static str {
    if vi {
        v
    } else {
        e
    }
}

fn tog_label(t: Tog, vi: bool) -> &'static str {
    match t {
        Tog::Caps => tr(vi, "Giữ CapsLock", "Hold CapsLock"),
        Tog::AltRight => tr(vi, "Giữ Alt + chuột phải", "Hold Alt + right click"),
        Tog::AltQ => tr(vi, "Giữ Alt + Q", "Hold Alt + Q"),
        Tog::Fullscreen => tr(
            vi,
            "Không mở khi đang toàn màn hình",
            "Ignore in fullscreen apps",
        ),
        Tog::Autostart => tr(vi, "Khởi động cùng Windows", "Start with Windows"),
        Tog::Island => tr(
            vi,
            "Thông báo qua Dynamic Island",
            "Notify via Dynamic Island",
        ),
    }
}

/// Bố cục tính sẵn (pixel vật lý) — `paint` và `hit` dùng chung.
struct Layout {
    title: RECT,
    close: RECT,
    sections: [(RECT, &'static str, &'static str); 3],
    field_labels: [RECT; 3],
    fields: [RECT; 3],
    hint: RECT,
    preview: RECT,
    mode_label: RECT,
    modes: [RECT; 2],
    toggles: Vec<(Tog, RECT)>,
    lang_label: RECT,
    langs: [RECT; 2],
    separator: RECT,
    open_json: RECT,
    cancel: RECT,
    save: RECT,
    status: RECT,
    // Thanh tab (nằm trên hàng tiêu đề).
    tabs: [RECT; 2],
    // Tab Profiles.
    prof_rows: [RECT; MAX_PROFILES],
    prof_add: RECT,
    prof_del: RECT,
    prof_default: RECT,
    pname_label: RECT,
    pname: RECT,
    papps_label: RECT,
    papps: RECT,
    papps_hint: RECT,
    row_head: [RECT; 4],
    row_label: [RECT; ROWS],
    row_slot: [RECT; ROWS],
    row_kind: [RECT; ROWS],
    row_value: [RECT; ROWS],
}

fn layout(k: f32) -> Layout {
    let p = |v: f32| (v * k).round() as i32;
    let r = |l: f32, t: f32, w: f32, h: f32| gdi::rect(p(l), p(t), p(l + w), p(t + h));
    let col = (W - PAD * 3.0) / 2.0;
    let (lx, rx) = (PAD, PAD * 2.0 + col);
    let field = |i: usize| {
        let y = 88.0 + i as f32 * 62.0;
        (r(lx, y, col, 18.0), r(lx, y + 20.0, col, 34.0))
    };
    let (fl0, f0) = field(0);
    let (fl1, f1) = field(1);
    let (fl2, f2) = field(2);
    let trig = [Tog::Caps, Tog::AltRight, Tog::AltQ, Tog::Fullscreen];
    let mut toggles: Vec<(Tog, RECT)> = trig
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, r(rx, 88.0 + i as f32 * 36.0, col, 34.0)))
        .collect();
    for (i, t) in [Tog::Autostart, Tog::Island].iter().enumerate() {
        toggles.push((*t, r(rx, 316.0 + i as f32 * 36.0, col, 34.0)));
    }
    let seg_w = 168.0;
    let footer = H - PAD - 34.0;
    // Tab Profiles: danh sách bên trái (rộng 156), chi tiết bên phải (x 196 → W - PAD).
    let (lw, dx) = (156.0, 196.0);
    let (fx, fw) = (dx + 80.0, W - PAD - dx - 80.0);
    let row_y = |i: usize| 182.0 + i as f32 * 34.0;
    let cols = [
        (dx, 110.0),
        (dx + 116.0, 52.0),
        (dx + 174.0, 62.0),
        (dx + 242.0, W - PAD - dx - 242.0),
    ];
    let cell = |c: usize, y: f32, h: f32| r(cols[c].0, y, cols[c].1, h);
    Layout {
        title: r(PAD, 18.0, W - PAD * 2.0 - 40.0, 30.0),
        close: r(W - 16.0 - 34.0, 14.0, 34.0, 34.0),
        sections: [
            (r(lx, 62.0, col, 18.0), "NỘP BÀI", "SUBMIT"),
            (r(rx, 62.0, col, 18.0), "KÍCH HOẠT", "TRIGGER"),
            (r(rx, 240.0, col, 18.0), "CHUNG", "GENERAL"),
        ],
        field_labels: [fl0, fl1, fl2],
        fields: [f0, f1, f2],
        hint: r(lx, 88.0 + 2.0 * 62.0 + 58.0, col, 18.0),
        preview: r(lx, 88.0 + 2.0 * 62.0 + 78.0, col, 20.0),
        mode_label: r(lx, 318.0, col, 18.0),
        modes: [
            r(lx, 338.0, col / 2.0, 34.0),
            r(lx + col / 2.0, 338.0, col / 2.0, 34.0),
        ],
        toggles,
        lang_label: r(rx, 266.0, col - seg_w, 34.0),
        langs: [
            r(rx + col - seg_w, 266.0, seg_w / 2.0, 34.0),
            r(rx + col - seg_w / 2.0, 266.0, seg_w / 2.0, 34.0),
        ],
        separator: r(0.0, footer - 16.0, W, 1.0),
        open_json: r(PAD, footer, 150.0, 34.0),
        cancel: r(W - PAD - 96.0 * 2.0 - 10.0, footer, 96.0, 34.0),
        save: r(W - PAD - 96.0, footer, 96.0, 34.0),
        status: r(
            PAD + 160.0,
            footer,
            W - PAD * 2.0 - 160.0 - 96.0 * 2.0 - 20.0,
            34.0,
        ),
        tabs: [r(196.0, 16.0, 104.0, 32.0), r(300.0, 16.0, 104.0, 32.0)],
        prof_rows: std::array::from_fn(|i| r(PAD, 62.0 + i as f32 * 32.0, lw, 30.0)),
        prof_add: r(PAD, 322.0, lw / 2.0 - 2.0, 30.0),
        prof_del: r(PAD + lw / 2.0 + 2.0, 322.0, lw / 2.0 - 2.0, 30.0),
        prof_default: r(PAD, 358.0, lw, 30.0),
        pname_label: r(dx, 62.0, 76.0, 34.0),
        pname: r(fx, 62.0, fw, 34.0),
        papps_label: r(dx, 102.0, 76.0, 34.0),
        papps: r(fx, 102.0, fw, 34.0),
        papps_hint: r(fx, 138.0, fw, 18.0),
        row_head: std::array::from_fn(|c| cell(c, 160.0, 18.0)),
        row_label: std::array::from_fn(|i| cell(0, row_y(i), 30.0)),
        row_slot: std::array::from_fn(|i| cell(1, row_y(i), 30.0)),
        row_kind: std::array::from_fn(|i| cell(2, row_y(i), 30.0)),
        row_value: std::array::from_fn(|i| cell(3, row_y(i), 30.0)),
    }
}

impl Layout {
    fn hit(&self, page: Page, x: i32, y: i32) -> Option<Item> {
        let c = |r: &RECT| gdi::contains(r, x, y);
        if c(&self.close) {
            return Some(Item::Close);
        }
        if c(&self.tabs[0]) {
            return Some(Item::Tab(Page::General));
        }
        if c(&self.tabs[1]) {
            return Some(Item::Tab(Page::Profiles));
        }
        if c(&self.save) {
            return Some(Item::Save);
        }
        if c(&self.cancel) {
            return Some(Item::Cancel);
        }
        if c(&self.open_json) {
            return Some(Item::OpenJson);
        }
        if page == Page::Profiles {
            let at = |rs: &[RECT]| rs.iter().position(&c);
            return if let Some(i) = at(&self.prof_rows) {
                Some(Item::ProfSel(i))
            } else if c(&self.prof_add) {
                Some(Item::ProfAdd)
            } else if c(&self.prof_del) {
                Some(Item::ProfDel)
            } else if c(&self.prof_default) {
                Some(Item::ProfDefault)
            } else if let Some(i) = at(&self.row_slot) {
                Some(Item::RowSlot(i))
            } else {
                at(&self.row_kind).map(Item::RowKind)
            };
        }
        if c(&self.modes[0]) {
            return Some(Item::Mode(SubmitMode::Rename));
        }
        if c(&self.modes[1]) {
            return Some(Item::Mode(SubmitMode::Copy));
        }
        if c(&self.langs[0]) {
            return Some(Item::Lang(true));
        }
        if c(&self.langs[1]) {
            return Some(Item::Lang(false));
        }
        self.toggles
            .iter()
            .find(|(_, r)| c(r))
            .map(|(t, _)| Item::Toggle(*t))
    }
}

struct Studio {
    hwnd: HWND,
    k: f32,
    cfg: AppConfig,
    autostart: bool,
    lay: Layout,
    font: HFONT,
    font_small: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    edit_brush: HBRUSH,
    edits: [HWND; 3],
    /// ID của ô nhập đang có focus (để vẽ viền accent).
    focused: Option<usize>,
    hover: Option<Item>,
    tracking: bool,
    status: String,
    /// Gợi ý (chữ mờ) ở chân trang khi không có lỗi.
    hint: &'static str,
    back: Option<Dib>,
    closing: bool,
    page: Page,
    /// Bản sao profile đang sửa (đủ `ROWS` hàng) và bản lúc mở — để biết có đổi gì không.
    prof: Vec<Profile>,
    prof_orig: Vec<Profile>,
    sel: usize,
    active: usize,
    active_orig: usize,
    pname: HWND,
    papps: HWND,
    rlabel: [HWND; ROWS],
    rvalue: [HWND; ROWS],
}

impl Drop for Studio {
    fn drop(&mut self) {
        unsafe {
            for f in [self.font, self.font_small, self.font_bold, self.font_title] {
                let _ = DeleteObject(f);
            }
            let _ = DeleteObject(self.edit_brush);
        }
    }
}

thread_local! {
    static STUDIO: RefCell<Option<Studio>> = const { RefCell::new(None) };
}

fn with_studio<R>(f: impl FnOnce(&mut Studio) -> R) -> Option<R> {
    STUDIO.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open() -> bool {
    STUDIO.with(|c| c.try_borrow().map(|o| o.is_some()).unwrap_or(true))
}

fn studio_hwnd() -> Option<HWND> {
    with_studio(|s| s.hwnd)
}

/// Cho phím Tab / Enter / Esc hoạt động như hộp thoại. Gọi trong vòng lặp message chính.
pub fn pre_translate(msg: &MSG) -> bool {
    match studio_hwnd() {
        Some(h) => unsafe { IsDialogMessageW(h, msg).as_bool() },
        None => false,
    }
}

fn edit_text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(h, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..got])
    }
}

impl Studio {
    fn vi(&self) -> bool {
        self.cfg.is_vi()
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    fn toggle_value(&self, t: Tog) -> bool {
        match t {
            Tog::Caps => self.cfg.trigger_caps_lock,
            Tog::AltRight => self.cfg.trigger_alt_right_click,
            Tog::AltQ => self.cfg.trigger_alt_q,
            Tog::Fullscreen => self.cfg.fullscreen_guard,
            Tog::Autostart => self.autostart,
            Tog::Island => self.cfg.island_hud,
        }
    }

    fn flip(&mut self, t: Tog) {
        let v = !self.toggle_value(t);
        match t {
            Tog::Caps => self.cfg.trigger_caps_lock = v,
            Tog::AltRight => self.cfg.trigger_alt_right_click = v,
            Tog::AltQ => self.cfg.trigger_alt_q = v,
            Tog::Fullscreen => self.cfg.fullscreen_guard = v,
            Tog::Autostart => self.autostart = v,
            Tog::Island => self.cfg.island_hud = v,
        }
    }

    fn prof_edits(&self) -> impl Iterator<Item = HWND> + '_ {
        [self.pname, self.papps]
            .into_iter()
            .chain(self.rlabel)
            .chain(self.rvalue)
    }

    fn kind_at(&self, row: usize) -> &str {
        self.prof
            .get(self.sel)
            .and_then(|p| p.actions.get(row))
            .map_or("url", |a| a.kind.as_str())
    }

    /// Đổ profile đang chọn vào các ô. Gọi khi đang mượn `STUDIO` → `EN_CHANGE` sinh ra
    /// từ `SetWindowTextW` bị bỏ qua (with_studio không mượn được), đúng ý muốn.
    fn load_profile(&self) {
        let Some(p) = self.prof.get(self.sel) else {
            return;
        };
        let set = |h: HWND, t: &str| unsafe {
            let _ = SetWindowTextW(h, &HSTRING::from(t));
        };
        set(self.pname, &p.name);
        set(self.papps, &p.apps.join(", "));
        for i in 0..ROWS {
            let a = &p.actions[i];
            set(self.rlabel[i], &a.label);
            let v = if a.kind == "run" {
                profiles::join_cmd(&a.value, &a.args)
            } else {
                a.value.clone()
            };
            set(self.rvalue[i], &v);
        }
    }

    /// Đọc các ô vào profile đang chọn.
    fn read_profile(&mut self) {
        let Some(p) = self.prof.get_mut(self.sel) else {
            return;
        };
        p.name = edit_text(self.pname);
        p.apps = profiles::parse_apps(&edit_text(self.papps));
        for i in 0..ROWS {
            let a = &mut p.actions[i];
            a.label = edit_text(self.rlabel[i]);
            let v = edit_text(self.rvalue[i]);
            if a.kind == "run" {
                (a.value, a.args) = profiles::split_cmd(&v);
            } else {
                a.value = v.trim().to_string();
                a.args.clear();
            }
        }
    }

    fn select_profile(&mut self, i: usize) {
        if i < self.prof.len() && i != self.sel {
            self.read_profile();
            self.hint = "";
            self.sel = i;
            self.load_profile();
        }
    }

    fn add_profile(&mut self) {
        if self.prof.len() >= MAX_PROFILES {
            return;
        }
        self.read_profile();
        self.hint = "";
        let mut p = Profile {
            name: format!("Profile {}", self.prof.len() + 1),
            ..Default::default()
        };
        p.actions = vec![blank_action(); ROWS];
        self.prof.push(p);
        self.sel = self.prof.len() - 1;
        self.load_profile();
        unsafe {
            let _ = SetFocus(self.pname);
            SendMessageW(self.pname, EM_SETSEL, WPARAM(0), LPARAM(-1));
        }
        self.focused = Some(ID_PNAME);
    }

    fn delete_profile(&mut self) {
        if self.prof.len() <= 1 {
            return;
        }
        self.hint = "";
        let i = self.sel;
        self.prof.remove(i);
        if self.active > i {
            self.active -= 1;
        } else if self.active == i {
            self.active = 0;
        }
        self.active = self.active.min(self.prof.len() - 1);
        self.sel = i.min(self.prof.len() - 1);
        self.load_profile();
    }

    fn show_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.focused = None;
        self.hint = "";
        let general = page == Page::General;
        let cmd = |on: bool| if on { SW_SHOW } else { SW_HIDE };
        unsafe {
            for e in self.edits {
                let _ = ShowWindow(e, cmd(general));
            }
            for e in self.prof_edits() {
                let _ = ShowWindow(e, cmd(!general));
            }
            let _ = SetFocus(self.hwnd);
        }
    }

    fn read_edits(&mut self) {
        self.cfg.mssv = edit_text(self.edits[0]).trim().to_string();
        self.cfg.ho_ten = edit_text(self.edits[1]).trim().to_string();
        let t = edit_text(self.edits[2]).trim().to_string();
        self.cfg.submit_template = if t.is_empty() {
            AppConfig::default().submit_template
        } else {
            t
        };
    }

    fn preview_text(&self) -> String {
        let vi = self.vi();
        match actions::submit_preview(&self.cfg) {
            Some(n) => format!("→ {n}.pdf"),
            None => tr(
                vi,
                "→ Nhập MSSV để xem trước tên file",
                "→ Enter your ID to preview",
            )
            .to_string(),
        }
    }

    fn segment(
        &self,
        dc: HDC,
        rects: &[RECT; 2],
        labels: [&str; 2],
        selected: usize,
        hot: [bool; 2],
    ) {
        let outer = gdi::union(rects[0], rects[1]);
        gdi::round_rect(
            dc,
            outer,
            self.px(10.0),
            Some(theme::CARD),
            theme::BORDER,
            1,
        );
        for i in 0..2 {
            let r = gdi::inflate(rects[i], -self.px(3.0));
            if i == selected {
                gdi::round_rect(
                    dc,
                    r,
                    self.px(8.0),
                    Some(theme::accent().mix(theme::BG, 0.35)),
                    theme::accent(),
                    1,
                );
            } else if hot[i] {
                gdi::round_rect(dc, r, self.px(8.0), Some(theme::BORDER), theme::BORDER, 1);
            }
            let fg = if i == selected {
                Rgba::hex(0xffffff, 1.0)
            } else {
                theme::FG_MUTED
            };
            gdi::text(
                dc,
                labels[i],
                rects[i],
                self.font_small,
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        }
    }

    fn button(&self, dc: HDC, r: RECT, label: &str, primary: bool, hot: bool) {
        let (fill, border, fg) = if primary {
            let base = theme::accent().mix(theme::BG, 0.25);
            let fill = if hot { theme::accent() } else { base };
            (fill, theme::accent(), Rgba::hex(0xffffff, 1.0))
        } else {
            let fill = if hot { theme::BORDER } else { theme::CARD };
            (fill, theme::BORDER, theme::FG)
        };
        gdi::round_rect(dc, r, self.px(8.0), Some(fill), border, 1);
        gdi::text(
            dc,
            label,
            r,
            self.font,
            fg,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    /// Nút phụ có thể bị vô hiệu (chữ mờ, không đổi màu khi rê chuột).
    fn button_ex(&self, dc: HDC, r: RECT, label: &str, hot: bool, enabled: bool) {
        if enabled {
            return self.button(dc, r, label, false, hot);
        }
        gdi::round_rect(dc, r, self.px(8.0), Some(theme::BG), theme::BORDER, 1);
        gdi::text(
            dc,
            label,
            r,
            self.font_small,
            theme::FG_MUTED,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn paint(&self, dc: HDC, client: RECT) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        gdi::fill(dc, client, theme::BG);

        // Tiêu đề + phiên bản.
        gdi::text(
            dc,
            "PieWheel Studio",
            l.title,
            self.font_title,
            theme::FG,
            flags,
        );
        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        let mut vr = l.title;
        vr.right = l.close.left - self.px(8.0);
        gdi::text(
            dc,
            &ver,
            vr,
            self.font_small,
            theme::FG_MUTED,
            flags | DT_RIGHT,
        );
        let close_hot = self.hover == Some(Item::Close);
        if close_hot {
            gdi::round_rect(
                dc,
                l.close,
                self.px(8.0),
                Some(theme::DANGER),
                theme::DANGER,
                1,
            );
        }
        gdi::text(
            dc,
            "✕",
            l.close,
            self.font,
            if close_hot {
                Rgba::hex(0xffffff, 1.0)
            } else {
                theme::FG_MUTED
            },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // Thanh tab.
        self.segment(
            dc,
            &l.tabs,
            [tr(vi, "Chung", "General"), "Profiles"],
            (self.page == Page::Profiles) as usize,
            [
                self.hover == Some(Item::Tab(Page::General)),
                self.hover == Some(Item::Tab(Page::Profiles)),
            ],
        );
        match self.page {
            Page::General => self.paint_general(dc),
            Page::Profiles => self.paint_profiles(dc),
        }

        // Chân trang.
        gdi::fill(dc, l.separator, theme::BORDER);
        let json_fg = if self.hover == Some(Item::OpenJson) {
            theme::accent()
        } else {
            theme::FG_MUTED
        };
        gdi::text(
            dc,
            tr(vi, "Mở config.json…", "Open config.json…"),
            l.open_json,
            self.font_small,
            json_fg,
            flags | DT_LEFT,
        );
        let (msg, fg) = if self.status.is_empty() {
            (self.hint, theme::FG_MUTED)
        } else {
            (self.status.as_str(), theme::DANGER)
        };
        gdi::text(dc, msg, l.status, self.font_small, fg, flags);
        self.button(
            dc,
            l.cancel,
            tr(vi, "Hủy", "Cancel"),
            false,
            self.hover == Some(Item::Cancel),
        );
        self.button(
            dc,
            l.save,
            tr(vi, "Lưu", "Save"),
            true,
            self.hover == Some(Item::Save),
        );
    }

    fn paint_general(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        for (r, v, e) in &l.sections {
            gdi::text(dc, tr(vi, v, e), *r, self.font_bold, theme::FG_MUTED, flags);
        }

        // Ô nhập (EDIT con nằm bên trong, viền vẽ ở đây).
        let names = [
            tr(vi, "MSSV", "Student ID"),
            tr(vi, "Họ tên", "Full name"),
            tr(vi, "Mẫu tên file", "File name template"),
        ];
        for i in 0..3 {
            gdi::text(
                dc,
                names[i],
                l.field_labels[i],
                self.font_small,
                theme::FG,
                flags,
            );
            let border = if self.focused == Some(ID_EDIT[i]) {
                theme::accent()
            } else {
                theme::BORDER
            };
            gdi::round_rect(dc, l.fields[i], self.px(8.0), Some(theme::CARD), border, 1);
        }
        gdi::text(
            dc,
            "{MSSV} {HoTen} {HoTenCoDau} {ThuMuc} {N}",
            l.hint,
            self.font_small,
            theme::FG_MUTED,
            flags,
        );
        gdi::text(
            dc,
            &self.preview_text(),
            l.preview,
            self.font,
            theme::accent(),
            flags,
        );

        gdi::text(
            dc,
            tr(vi, "Khi nộp", "On submit"),
            l.mode_label,
            self.font_small,
            theme::FG,
            flags,
        );
        let mode = (self.cfg.submit_mode == SubmitMode::Copy) as usize;
        self.segment(
            dc,
            &l.modes,
            [
                tr(vi, "Đổi tên + _DaNop", "Rename + _DaNop"),
                tr(vi, "Bản sao → NopBai", "Copy → NopBai"),
            ],
            mode,
            [
                self.hover == Some(Item::Mode(SubmitMode::Rename)),
                self.hover == Some(Item::Mode(SubmitMode::Copy)),
            ],
        );

        // Công tắc.
        for (t, r) in &l.toggles {
            let hot = self.hover == Some(Item::Toggle(*t));
            if hot {
                gdi::round_rect(dc, *r, self.px(8.0), Some(theme::CARD), theme::CARD, 1);
            }
            let mut tr_ = *r;
            tr_.left += self.px(10.0);
            gdi::text(
                dc,
                tog_label(*t, vi),
                tr_,
                self.font_small,
                theme::FG,
                flags,
            );
            let on = self.toggle_value(*t);
            let (sw, sh) = (self.px(38.0), self.px(20.0));
            let sx = r.right - self.px(10.0) - sw;
            let sy = r.top + (r.bottom - r.top - sh) / 2;
            let pill = gdi::rect(sx, sy, sx + sw, sy + sh);
            let (fill, border) = if on {
                (theme::accent(), theme::accent())
            } else {
                (theme::BG, theme::FG_MUTED)
            };
            gdi::round_rect(dc, pill, sh, Some(fill), border, 1);
            let kn = sh - self.px(8.0);
            let kx = if on {
                sx + sw - self.px(4.0) - kn
            } else {
                sx + self.px(4.0)
            };
            let knob = gdi::rect(kx, sy + self.px(4.0), kx + kn, sy + self.px(4.0) + kn);
            let kc = if on {
                Rgba::hex(0xffffff, 1.0)
            } else {
                theme::FG_MUTED
            };
            gdi::round_rect(dc, knob, kn, Some(kc), kc, 1);
        }

        gdi::text(
            dc,
            tr(vi, "Ngôn ngữ", "Language"),
            {
                let mut r = l.lang_label;
                r.left += self.px(10.0);
                r
            },
            self.font_small,
            theme::FG,
            flags,
        );
        self.segment(
            dc,
            &l.langs,
            ["Tiếng Việt", "English"],
            (!vi) as usize,
            [
                self.hover == Some(Item::Lang(true)),
                self.hover == Some(Item::Lang(false)),
            ],
        );
    }

    /// Ô nhập: khung bo góc (EDIT con nằm bên trong), viền accent khi có focus.
    fn field(&self, dc: HDC, r: RECT, id: usize) {
        let border = if self.focused == Some(id) {
            theme::accent()
        } else {
            theme::BORDER
        };
        gdi::round_rect(dc, r, self.px(8.0), Some(theme::CARD), border, 1);
    }

    /// Chip bấm để đổi giá trị (cánh / loại).
    fn chip(&self, dc: HDC, r: RECT, label: &str, hot: bool) {
        let fill = if hot { theme::BORDER } else { theme::CARD };
        gdi::round_rect(dc, r, self.px(8.0), Some(fill), theme::BORDER, 1);
        gdi::text(
            dc,
            label,
            r,
            self.font_small,
            theme::FG,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn paint_profiles(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        let pad = |mut r: RECT, d: f32| {
            r.left += self.px(d);
            r.right -= self.px(d);
            r
        };

        // Danh sách profile (★ = mặc định khi app không khớp profile nào).
        for (i, p) in self.prof.iter().take(MAX_PROFILES).enumerate() {
            let r = l.prof_rows[i];
            if i == self.sel {
                gdi::round_rect(
                    dc,
                    r,
                    self.px(8.0),
                    Some(theme::accent().mix(theme::BG, 0.35)),
                    theme::accent(),
                    1,
                );
            } else if self.hover == Some(Item::ProfSel(i)) {
                gdi::round_rect(dc, r, self.px(8.0), Some(theme::CARD), theme::CARD, 1);
            }
            let name = if p.name.trim().is_empty() {
                tr(vi, "(chưa đặt tên)", "(no name)")
            } else {
                p.name.trim()
            };
            let mut tr_ = pad(r, 10.0);
            if i == self.active {
                gdi::text(
                    dc,
                    "★",
                    tr_,
                    self.font_small,
                    theme::accent(),
                    flags | DT_RIGHT,
                );
                tr_.right -= self.px(18.0);
            }
            gdi::text(dc, name, tr_, self.font_small, theme::FG, flags);
        }
        let n = self.prof.len();
        self.button_ex(
            dc,
            l.prof_add,
            tr(vi, "+ Thêm", "+ Add"),
            self.hover == Some(Item::ProfAdd),
            n < MAX_PROFILES,
        );
        self.button_ex(
            dc,
            l.prof_del,
            tr(vi, "Xóa", "Delete"),
            self.hover == Some(Item::ProfDel),
            n > 1,
        );
        let is_default = self.sel == self.active;
        self.button_ex(
            dc,
            l.prof_default,
            if is_default {
                tr(vi, "★ Đang mặc định", "★ Default")
            } else {
                tr(vi, "Đặt làm mặc định", "Set as default")
            },
            self.hover == Some(Item::ProfDefault),
            !is_default,
        );

        // Chi tiết profile đang chọn.
        gdi::text(
            dc,
            tr(vi, "Tên", "Name"),
            l.pname_label,
            self.font_small,
            theme::FG,
            flags,
        );
        self.field(dc, l.pname, ID_PNAME);
        gdi::text(
            dc,
            tr(vi, "Ứng dụng", "Apps"),
            l.papps_label,
            self.font_small,
            theme::FG,
            flags,
        );
        self.field(dc, l.papps, ID_PAPPS);
        gdi::text(
            dc,
            tr(
                vi,
                "Vd: code.exe, chrome.exe — tự chọn profile này",
                "e.g. code.exe, chrome.exe — auto-picks this profile",
            ),
            l.papps_hint,
            self.font_small,
            theme::FG_MUTED,
            flags,
        );
        let heads = [
            tr(vi, "Tên nút", "Label"),
            tr(vi, "Cánh", "Slot"),
            tr(vi, "Loại", "Kind"),
            tr(vi, "Giá trị", "Value"),
        ];
        for (c, h) in heads.iter().enumerate() {
            let f = if c == 1 || c == 2 { DT_CENTER } else { DT_LEFT };
            gdi::text(
                dc,
                h,
                l.row_head[c],
                self.font_bold,
                theme::FG_MUTED,
                flags | f,
            );
        }
        if let Some(p) = self.prof.get(self.sel) {
            if p.actions.len() > ROWS {
                let more = format!(
                    "+{} {}",
                    p.actions.len() - ROWS,
                    tr(vi, "hàng trong config.json", "more in config.json")
                );
                gdi::text(
                    dc,
                    &more,
                    l.row_head[3],
                    self.font_small,
                    theme::FG_MUTED,
                    flags | DT_RIGHT,
                );
            }
            for i in 0..ROWS {
                let a = &p.actions[i];
                self.field(dc, l.row_label[i], ID_RLABEL + i);
                self.chip(
                    dc,
                    l.row_slot[i],
                    &a.slot,
                    self.hover == Some(Item::RowSlot(i)),
                );
                self.chip(
                    dc,
                    l.row_kind[i],
                    kind_label(&a.kind, vi),
                    self.hover == Some(Item::RowKind(i)),
                );
                self.field(dc, l.row_value[i], ID_RVALUE + i);
            }
        }
    }

    /// Ghi cấu hình + registry. Lỗi → hiện ở chân trang, không đóng cửa sổ.
    fn save(&mut self) -> bool {
        self.read_edits();
        // Giữ các trường Studio không quản lý (vd chế độ Text Tools vừa đổi bằng cuộn chuột).
        let mut cur = config::load_config();
        cur.language = self.cfg.language.clone();
        cur.trigger_caps_lock = self.cfg.trigger_caps_lock;
        cur.trigger_alt_right_click = self.cfg.trigger_alt_right_click;
        cur.trigger_alt_q = self.cfg.trigger_alt_q;
        cur.fullscreen_guard = self.cfg.fullscreen_guard;
        cur.mssv = self.cfg.mssv.clone();
        cur.ho_ten = self.cfg.ho_ten.clone();
        cur.submit_template = self.cfg.submit_template.clone();
        cur.submit_mode = self.cfg.submit_mode;
        cur.island_hud = self.cfg.island_hud;
        if !cur.trigger_caps_lock && !cur.trigger_alt_right_click && !cur.trigger_alt_q {
            self.status = tr(
                self.vi(),
                "Cần bật ít nhất 1 cách kích hoạt",
                "Enable at least one trigger",
            )
            .into();
            return false;
        }
        // Profiles: chỉ ghi khi có thay đổi (không đè lựa chọn profile vừa cuộn ở vòng tròn).
        self.read_profile();
        if let Err((i, e)) = profiles::validate(&self.prof, self.vi()) {
            self.show_page(Page::Profiles);
            self.select_profile(i);
            self.status = e;
            return false;
        }
        let cleaned = profiles::clean(&self.prof);
        if cleaned != profiles::clean(&self.prof_orig) || self.active != self.active_orig {
            cur.active_profile = self.active.min(cleaned.len().saturating_sub(1));
            cur.profiles = cleaned;
        }
        if let Err(e) = config::save_config(&cur) {
            self.status = e;
            return false;
        }
        if self.autostart != autostart::is_enabled() {
            if let Err(e) = autostart::set(self.autostart) {
                self.status = e;
                return false;
            }
        }
        crate::reload_config();
        true
    }
}

fn close() {
    let h = with_studio(|s| (!std::mem::replace(&mut s.closing, true)).then_some(s.hwnd));
    if let Some(Some(h)) = h {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

fn click(item: Item) {
    let mut done = false;
    let mut open_json = false;
    with_studio(|s| {
        s.status.clear();
        match item {
            Item::Toggle(t) => s.flip(t),
            Item::Mode(m) => s.cfg.submit_mode = m,
            Item::Lang(vi) => s.cfg.language = if vi { "vi" } else { "en" }.into(),
            Item::Save => done = s.save(),
            Item::Cancel | Item::Close => done = true,
            Item::OpenJson => open_json = true,
            Item::Tab(p) => s.show_page(p),
            Item::ProfSel(i) => s.select_profile(i),
            Item::ProfAdd => s.add_profile(),
            Item::ProfDel => s.delete_profile(),
            Item::ProfDefault => s.active = s.sel,
            Item::RowSlot(i) => {
                if let Some(a) = s.prof.get_mut(s.sel).and_then(|p| p.actions.get_mut(i)) {
                    a.slot = profiles::next_of(&profiles::SLOTS, &a.slot);
                }
            }
            Item::RowKind(i) => {
                if let Some(a) = s.prof.get_mut(s.sel).and_then(|p| p.actions.get_mut(i)) {
                    a.kind = profiles::next_of(&profiles::KINDS, &a.kind);
                }
                s.hint = kind_hint(s.kind_at(i), s.vi());
            }
        }
        unsafe {
            let _ = InvalidateRect(s.hwnd, None, false);
        }
    });
    if open_json {
        crate::tray::open_config();
    }
    if done {
        close();
    }
}

fn lparam_xy(l: LPARAM) -> (i32, i32) {
    (
        (l.0 & 0xffff) as u16 as i16 as i32,
        ((l.0 >> 16) & 0xffff) as u16 as i16 as i32,
    )
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            with_studio(|s| {
                // Vẽ vào bộ đệm rồi BitBlt một lần → không nháy.
                let (w, h) = (client.right, client.bottom);
                if s.back.as_ref().map(|b| (b.w, b.h)) != Some((w, h)) {
                    s.back = Dib::new(w, h);
                }
                match s.back.as_ref() {
                    Some(b) => {
                        s.paint(b.dc(), client);
                        let _ = BitBlt(dc, 0, 0, w, h, b.dc(), 0, 0, SRCCOPY);
                    }
                    None => s.paint(dc, client),
                }
            });
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => return LRESULT(0),
        WM_CTLCOLOREDIT => {
            let dc = HDC(wparam.0 as *mut _);
            if let Some(br) = with_studio(|s| s.edit_brush) {
                SetTextColor(dc, gdi::colorref(theme::FG));
                SetBkColor(dc, gdi::colorref(theme::CARD));
                return LRESULT(br.0 as isize);
            }
        }
        WM_NCHITTEST => {
            let r = DefWindowProcW(hwnd, msg, wparam, lparam);
            if r.0 as u32 == HTCLIENT {
                // Kéo cửa sổ bằng vùng tiêu đề.
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let mut wr = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                let (x, y) = (p.x - wr.left, p.y - wr.top);
                let drag = with_studio(|s| {
                    y < s.px(56.0)
                        && !gdi::contains(&s.lay.close, x, y)
                        && !s.lay.tabs.iter().any(|r| gdi::contains(r, x, y))
                })
                .unwrap_or(false);
                if drag {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            return r;
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            with_studio(|s| {
                if !s.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    s.tracking = TrackMouseEvent(&mut t).is_ok();
                }
                let h = s.lay.hit(s.page, x, y);
                if h != s.hover {
                    s.hover = h;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_studio(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            if let Some(item) = with_studio(|s| s.lay.hit(s.page, x, y)).flatten() {
                click(item);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            close();
            return LRESULT(0);
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xffff;
            let code = ((wparam.0 >> 16) & 0xffff) as u32;
            match id {
                IDOK => click(Item::Save),
                IDCANCEL => close(),
                _ => {
                    let general = ID_EDIT.contains(&id);
                    let row_label = (ID_RLABEL..ID_RLABEL + ROWS).contains(&id);
                    let row_value = (ID_RVALUE..ID_RVALUE + ROWS).contains(&id);
                    let profile = id == ID_PNAME || id == ID_PAPPS || row_label || row_value;
                    if general || profile {
                        with_studio(|s| {
                            let vi = s.vi();
                            match code {
                                EN_SETFOCUS => {
                                    s.focused = Some(id);
                                    s.hint = if row_value {
                                        kind_hint(s.kind_at(id - ID_RVALUE), vi)
                                    } else if row_label {
                                        tr(
                                            vi,
                                            "Tên chip, tối đa 14 ký tự",
                                            "Chip label, max 14 chars",
                                        )
                                    } else {
                                        ""
                                    };
                                }
                                EN_KILLFOCUS => {
                                    if s.focused == Some(id) {
                                        s.focused = None;
                                    }
                                }
                                EN_CHANGE if general => s.read_edits(),
                                // Tên profile đổi → cập nhật danh sách bên trái ngay.
                                EN_CHANGE if id == ID_PNAME => {
                                    let name = edit_text(s.pname);
                                    if let Some(p) = s.prof.get_mut(s.sel) {
                                        p.name = name;
                                    }
                                }
                                _ => return,
                            }
                            let _ = InvalidateRect(hwnd, None, false);
                        });
                    }
                }
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            let s = STUDIO.with(|c| c.try_borrow_mut().ok().and_then(|mut o| o.take()));
            drop(s);
            crate::schedule_idle_trim();
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Mở Studio giữa màn hình đang có con trỏ (đã mở thì đưa lên trước). Gọi trên thread chính.
pub fn open() {
    open_page(false);
}

/// `profiles_page` = mở thẳng tab Profiles (lần đầu mở; đã mở thì chỉ đưa lên trước).
pub fn open_page(profiles_page: bool) {
    if let Some(h) = studio_hwnd() {
        unsafe {
            hook::send_mask_key();
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let cfg = config::load_config();
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    let mon = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
    let (mut dx, mut dy) = (96u32, 96u32);
    unsafe {
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
    }
    let k = dx.max(96) as f32 / 96.0;
    let px = |v: f32| (v * k).round() as i32;
    let (width, height) = (px(W), px(H));
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        mi.rcWork
    } else {
        gdi::rect(0, 0, 1920, 1080)
    };
    let x = work.left + ((work.right - work.left - width) / 2).max(0);
    let y = work.top + ((work.bottom - work.top - height) / 2).max(0);

    let font = gdi::font(px(14.0), false);
    let font_small = gdi::font(px(13.0), false);
    let font_bold = gdi::font(px(12.0), true);
    let font_title = gdi::font(px(19.0), true);
    let fonts = [font, font_small, font_bold, font_title];
    // Studio mở nhiều lần → chỉ tạo icon 1 lần (RegisterClassExW lần sau sẽ bỏ qua).
    fn studio_icon() -> windows::Win32::UI::WindowsAndMessaging::HICON {
        static ICON: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
        let h = *ICON.get_or_init(|| {
            crate::appicon::create(32, crate::theme::accent_rgb())
                .map(|i| i.0 as isize)
                .unwrap_or(0)
        });
        windows::Win32::UI::WindowsAndMessaging::HICON(h as *mut _)
    }
    let free_fonts = || unsafe {
        for f in fonts {
            let _ = DeleteObject(f);
        }
    };

    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            free_fonts();
            return;
        };
        let class = w!("PieWheelStudio");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: studio_icon(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            w!("PieWheel Studio"),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            None,
            None,
            hinst,
            None,
        ) else {
            free_fonts();
            return;
        };
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let border: COLORREF = gdi::colorref(theme::BORDER);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );

        let lay = layout(k);
        let line_h = px(20.0);
        // Tạo 1 ô EDIT con nằm gọn trong khung `r` (khung vẽ ở `paint`).
        let make = |r: RECT, id: usize, text: &str, limit: usize, visible: bool| -> HWND {
            let ex = r.left + px(10.0);
            let ey = r.top + (r.bottom - r.top - line_h) / 2;
            let vis = if visible { WS_VISIBLE } else { WINDOW_STYLE(0) };
            match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &HSTRING::from(text),
                WS_CHILD | vis | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL),
                ex,
                ey,
                r.right - px(10.0) - ex,
                line_h,
                hwnd,
                HMENU(id as *mut _),
                hinst,
                None,
            ) {
                Ok(e) => {
                    SendMessageW(e, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                    SendMessageW(e, EM_SETLIMITTEXT, WPARAM(limit), LPARAM(0));
                    e
                }
                Err(_) => HWND::default(),
            }
        };
        let general = !profiles_page;
        let edits = [
            make(lay.fields[0], ID_EDIT[0], &cfg.mssv, 32, general),
            make(lay.fields[1], ID_EDIT[1], &cfg.ho_ten, 80, general),
            make(
                lay.fields[2],
                ID_EDIT[2],
                &cfg.submit_template,
                120,
                general,
            ),
        ];
        // Thứ tự tạo = thứ tự phím Tab: tên → app → (nút, giá trị) từng hàng.
        let pname = make(lay.pname, ID_PNAME, "", 32, !general);
        let papps = make(lay.papps, ID_PAPPS, "", 400, !general);
        let mut rlabel = [HWND::default(); ROWS];
        let mut rvalue = [HWND::default(); ROWS];
        for i in 0..ROWS {
            rlabel[i] = make(lay.row_label[i], ID_RLABEL + i, "", 14, !general);
            rvalue[i] = make(lay.row_value[i], ID_RVALUE + i, "", 260, !general);
        }
        let prof = padded(&cfg.profiles);
        let active = cfg.active_profile.min(prof.len() - 1);

        let needs_id = cfg.mssv.trim().is_empty();
        STUDIO.with(|c| {
            *c.borrow_mut() = Some(Studio {
                hwnd,
                k,
                cfg,
                autostart: autostart::is_enabled(),
                lay,
                font,
                font_small,
                font_bold,
                font_title,
                edit_brush: CreateSolidBrush(gdi::colorref(theme::CARD)),
                edits,
                focused: None,
                hover: None,
                tracking: false,
                status: String::new(),
                hint: "",
                back: None,
                closing: false,
                page: if profiles_page {
                    Page::Profiles
                } else {
                    Page::General
                },
                prof_orig: prof.clone(),
                prof,
                sel: active,
                active,
                active_orig: active,
                pname,
                papps,
                rlabel,
                rvalue,
            })
        });
        with_studio(|s| s.load_profile());
        let _ = ShowWindow(hwnd, SW_SHOW);
        hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
        if needs_id && general && !edits[0].0.is_null() {
            let _ = SetFocus(edits[0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fits_and_hits() {
        for k in [1.0f32, 1.25, 1.5, 2.0] {
            let l = layout(k);
            let (w, h) = ((W * k).round() as i32, (H * k).round() as i32);
            for r in l.fields.iter().chain(l.toggles.iter().map(|(_, r)| r)) {
                assert!(r.left >= 0 && r.right <= w && r.top >= 0 && r.bottom <= h);
            }
            assert!(l.save.bottom <= h && l.save.right <= w);
            // Khối bên trái (chế độ nộp) không chồng lên chân trang.
            assert!(l.modes[0].bottom < l.separator.top);
            assert!(l.toggles.last().unwrap().1.bottom < l.separator.top);
            let c = |r: RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let (x, y) = c(l.save);
            assert_eq!(l.hit(Page::General, x, y), Some(Item::Save));
            let (x, y) = c(l.toggles[0].1);
            assert_eq!(l.hit(Page::General, x, y), Some(Item::Toggle(Tog::Caps)));
            let (x, y) = c(l.langs[1]);
            assert_eq!(l.hit(Page::General, x, y), Some(Item::Lang(false)));
            let (x, y) = c(l.modes[1]);
            assert_eq!(
                l.hit(Page::General, x, y),
                Some(Item::Mode(SubmitMode::Copy))
            );
        }
    }

    #[test]
    fn profiles_layout_fits_and_hits() {
        for k in [1.0f32, 1.25, 1.5, 2.0] {
            let l = layout(k);
            let w = (W * k).round() as i32;
            let all = l
                .prof_rows
                .iter()
                .chain([
                    &l.prof_add,
                    &l.prof_del,
                    &l.prof_default,
                    &l.pname,
                    &l.papps,
                ])
                .chain(l.row_label.iter())
                .chain(l.row_slot.iter())
                .chain(l.row_kind.iter())
                .chain(l.row_value.iter());
            for r in all {
                assert!(r.left >= 0 && r.right <= w && r.top >= 0, "{r:?}");
                assert!(r.bottom < l.separator.top, "{r:?}");
            }
            // Danh sách và cột chi tiết không chồng nhau; các cột trong 1 hàng không chồng nhau.
            assert!(l.prof_rows[0].right < l.pname_label.left);
            assert!(l.row_label[0].right < l.row_slot[0].left);
            assert!(l.row_slot[0].right < l.row_kind[0].left);
            assert!(l.row_kind[0].right < l.row_value[0].left);
            assert!(l.row_label[ROWS - 1].bottom < l.separator.top);
            // Tab nằm sau chữ tiêu đề, trước số phiên bản / nút đóng.
            assert!(l.tabs[1].right < l.close.left - (60.0 * k) as i32);
            let c = |r: RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            let p = Page::Profiles;
            let (x, y) = c(l.tabs[1]);
            assert_eq!(l.hit(Page::General, x, y), Some(Item::Tab(Page::Profiles)));
            let (x, y) = c(l.prof_rows[2]);
            assert_eq!(l.hit(p, x, y), Some(Item::ProfSel(2)));
            let (x, y) = c(l.row_kind[3]);
            assert_eq!(l.hit(p, x, y), Some(Item::RowKind(3)));
            let (x, y) = c(l.row_slot[5]);
            assert_eq!(l.hit(p, x, y), Some(Item::RowSlot(5)));
            let (x, y) = c(l.prof_default);
            assert_eq!(l.hit(p, x, y), Some(Item::ProfDefault));
            // Ô nhập không bắt click (EDIT con tự nhận) → không trả về mục nào.
            let (x, y) = c(l.row_value[0]);
            assert_eq!(l.hit(p, x, y), None);
            // Công tắc của tab Chung không còn bấm được khi đang ở tab Profiles.
            let (x, y) = c(l.toggles[0].1);
            assert_ne!(l.hit(p, x, y), Some(Item::Toggle(Tog::Caps)));
        }
    }

    #[test]
    fn padded_has_rows() {
        let p = padded(&[]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].actions.len(), ROWS);
        let d = padded(&profiles::defaults());
        assert!(d.iter().all(|p| p.actions.len() == ROWS));
        // Hàng đệm trống → bị bỏ khi lưu, nên bản sạch giống hệt mặc định.
        assert_eq!(profiles::clean(&d), profiles::clean(&profiles::defaults()));
        for k in profiles::KINDS {
            assert_ne!(kind_label(k, true), "?");
        }
    }

    #[test]
    fn needs_one_trigger() {
        assert!(tog_label(Tog::Island, true).contains("Island"));
        assert_eq!(tr(false, "a", "b"), "b");
    }
}
