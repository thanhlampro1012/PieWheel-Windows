//! PieWheel Studio — cửa sổ cài đặt (GDI, theme GitHub Dark Dimmed).
//! MSSV / Họ tên / mẫu tên nộp bài, chế độ nộp, phím kích hoạt, ngôn ngữ,
//! khởi động cùng Windows, gửi thông báo sang Dynamic Island.
//! Chỉ tồn tại khi đang mở → không tốn RAM lúc rảnh.

use crate::capture::Dib;
use crate::config::{self, AppConfig};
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
    SendMessageW, SetForegroundWindow, ShowWindow, HMENU, HTCAPTION, HTCLIENT, IDC_ARROW, MSG,
    SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_SETFONT, WNDCLASSEXW,
    WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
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
const ID_EDIT: [usize; 3] = [101, 102, 103];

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
enum Item {
    Toggle(Tog),
    Mode(SubmitMode),
    Lang(bool),
    Save,
    Cancel,
    OpenJson,
    Close,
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
    }
}

impl Layout {
    fn hit(&self, x: i32, y: i32) -> Option<Item> {
        let c = |r: &RECT| gdi::contains(r, x, y);
        if c(&self.close) {
            return Some(Item::Close);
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
    focused: Option<usize>,
    hover: Option<Item>,
    tracking: bool,
    status: String,
    back: Option<Dib>,
    closing: bool,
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
            let border = if self.focused == Some(i) {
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
        if !self.status.is_empty() {
            gdi::text(
                dc,
                &self.status,
                l.status,
                self.font_small,
                theme::DANGER,
                flags,
            );
        }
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
                let drag = with_studio(|s| y < s.px(56.0) && !gdi::contains(&s.lay.close, x, y))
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
                let h = s.lay.hit(x, y);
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
            if let Some(item) = with_studio(|s| s.lay.hit(x, y)).flatten() {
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
                    if let Some(i) = ID_EDIT.iter().position(|e| *e == id) {
                        with_studio(|s| {
                            match code {
                                EN_SETFOCUS => s.focused = Some(i),
                                EN_KILLFOCUS => s.focused = None,
                                EN_CHANGE => s.read_edits(),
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
        let texts = [
            cfg.mssv.clone(),
            cfg.ho_ten.clone(),
            cfg.submit_template.clone(),
        ];
        let limits = [32usize, 80, 120];
        let line_h = px(20.0);
        let mut edits = [HWND::default(); 3];
        for i in 0..3 {
            let r = lay.fields[i];
            let ex = r.left + px(10.0);
            let ey = r.top + (r.bottom - r.top - line_h) / 2;
            if let Ok(e) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &HSTRING::from(texts[i].as_str()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL),
                ex,
                ey,
                r.right - px(10.0) - ex,
                line_h,
                hwnd,
                HMENU(ID_EDIT[i] as *mut _),
                hinst,
                None,
            ) {
                SendMessageW(e, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                SendMessageW(e, EM_SETLIMITTEXT, WPARAM(limits[i]), LPARAM(0));
                edits[i] = e;
            }
        }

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
                back: None,
                closing: false,
            })
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
        if needs_id && !edits[0].0.is_null() {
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
            assert_eq!(l.hit(x, y), Some(Item::Save));
            let (x, y) = c(l.toggles[0].1);
            assert_eq!(l.hit(x, y), Some(Item::Toggle(Tog::Caps)));
            let (x, y) = c(l.langs[1]);
            assert_eq!(l.hit(x, y), Some(Item::Lang(false)));
            let (x, y) = c(l.modes[1]);
            assert_eq!(l.hit(x, y), Some(Item::Mode(SubmitMode::Copy)));
        }
    }

    #[test]
    fn needs_one_trigger() {
        assert!(tog_label(Tog::Island, true).contains("Island"));
        assert_eq!(tr(false, "a", "b"), "b");
    }
}
