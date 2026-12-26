//! PieWheel Studio — cửa sổ cài đặt (GDI, theme GitHub Dark Dimmed).
//! Được tách gọn thành 4 module con:
//! - `mod.rs`: vòng đời cửa sổ, state, bàn phím, wndproc, lưu cấu hình.
//! - `layout.rs`: tính toán hình học DIP/DPI & hit-testing.
//! - `paint.rs`: vẽ giao diện GDI cho các tab và widget.
//! - `folders.rs`: trình chỉnh sửa `folder_templates` theo thư mục môn học.
//!
//! Chỉ tồn tại khi đang mở → không tốn RAM lúc rảnh.

mod folders;
mod layout;
mod paint;

use self::folders::{FolderRule, FOLDER_ROWS, MAX_FOLDER_RULES};
use self::layout::{
    blank_action, kind_hint, layout, next_profile_slot, padded, scroll_into_view, slot_position,
    studio_scale, tr, Item, Layout, Page, Stop, Tog, H, HIST_ROWS, ID_EDIT, ID_FDIR, ID_FTMPL,
    ID_PAPPS, ID_PNAME, ID_RLABEL, ID_RVALUE, ID_SEARCH, LIB_ROWS, LIST_ROWS, MAX_PROFILES, ROWS,
    TABS, W,
};
use crate::capture::Dib;
use crate::config::{self, AppConfig};
use crate::geometry::Slot;
use crate::presets::{self, CATS, PRESETS};
use crate::profiles::{self, Profile};
use crate::submit::SubmitMode;
use crate::theme;
use crate::{actions, autostart, gdi, hook};
use std::cell::RefCell;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, ScreenToClient, SetBkColor, SetTextColor, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetDlgCtrlID,
    GetWindowTextLengthW, GetWindowTextW, IsChild, IsDialogMessageW, LoadCursorW, RegisterClassExW,
    SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, HMENU, HTCAPTION, HTCLIENT,
    ICON_BIG, ICON_SMALL, IDC_ARROW, MSG, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT,
    WM_SETFONT, WM_SETICON, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_POPUP,
    WS_TABSTOP, WS_VISIBLE,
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
    font_icon: HFONT,
    edit_brush: HBRUSH,
    edits: [HWND; 3],
    /// ID của ô nhập đang có focus (để vẽ viền accent).
    focused: Option<usize>,
    /// Mục tự vẽ đang được chọn bằng bàn phím (vẽ viền focus).
    kf: Option<Item>,
    hover: Option<Item>,
    tracking: bool,
    pressed: Option<Item>,
    wheel_selected: Option<usize>,
    status: String,
    /// `true` = thông báo thành công (màu accent), `false` = lỗi (màu đỏ).
    status_ok: bool,
    /// Gợi ý (chữ mờ) ở chân trang khi không có lỗi.
    hint: &'static str,
    back: Option<Dib>,
    closing: bool,
    page: Page,
    // Mẫu tên theo thư mục (`folder_templates`).
    folders: Vec<FolderRule>,
    folder_top: usize,
    fdir: [HWND; FOLDER_ROWS],
    ftmpl: [HWND; FOLDER_ROWS],
    /// Bản sao profile đang sửa (đủ `ROWS` hàng) và bản lúc mở — để biết có đổi gì không.
    prof: Vec<Profile>,
    prof_orig: Vec<Profile>,
    sel: usize,
    active: usize,
    active_orig: usize,
    list_top: usize,
    pname: HWND,
    papps: HWND,
    rlabel: [HWND; ROWS],
    rvalue: [HWND; ROWS],
    // Thư viện.
    search: HWND,
    lib_row: usize,
    lib_cat: usize,
    lib_items: Vec<usize>,
    lib_top: usize,
    lib_hi: usize,
    // Lịch sử nộp bài (mới nhất trước), đọc lúc mở Studio.
    hist: Vec<crate::submit_pro::LogEntry>,
    hist_top: usize,
    hist_hi: usize,
}

impl Drop for Studio {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.font,
                self.font_small,
                self.font_bold,
                self.font_title,
                self.font_icon,
            ] {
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

/// Kết quả xử lý phím.
enum KeyAct {
    Pass,
    Done,
    Click(Item),
    Close,
}

/// Bàn phím cho Studio (gọi trong vòng lặp message chính, trước `IsDialogMessage`).
pub fn pre_translate(msg: &MSG) -> bool {
    let Some(h) = studio_hwnd() else {
        return false;
    };
    let ours = msg.hwnd == h || unsafe { IsChild(h, msg.hwnd) }.as_bool();
    if !ours {
        return false;
    }
    if msg.message == WM_KEYDOWN {
        let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (shift, ctrl) = (down(VK_SHIFT), down(VK_CONTROL));
        match with_studio(|s| s.key(msg.hwnd, vk, shift, ctrl)).unwrap_or(KeyAct::Pass) {
            KeyAct::Pass => {}
            KeyAct::Done => return true,
            KeyAct::Click(it) => {
                click(it);
                return true;
            }
            KeyAct::Close => {
                close();
                return true;
            }
        }
    }
    unsafe { IsDialogMessageW(h, msg).as_bool() }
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

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    /// Chọn màu nhấn: xem trước ngay (Studio + icon khay), Lưu mới ghi vào config.
    fn pick_accent(&mut self, i: usize) {
        let vi = self.vi();
        self.cfg.accent_color = match i {
            0 => String::new(),
            _ => format!("#{:06x}", theme::ACCENT_PALETTE[i - 1]),
        };
        if theme::set_user_accent(theme::parse_hex(&self.cfg.accent_color)) {
            crate::accent_refresh();
            set_window_icons(self.hwnd);
        }
        self.status = if i == 0 {
            tr(
                vi,
                "Màu nhấn: tự động theo Dynamic Island",
                "Accent: follow Dynamic Island",
            )
            .into()
        } else {
            format!(
                "{} {} — {}",
                tr(vi, "Màu nhấn", "Accent"),
                self.cfg.accent_color,
                tr(vi, "bấm Lưu để giữ", "press Save to keep")
            )
        };
        self.status_ok = true;
    }

    fn toggle_value(&self, t: Tog) -> bool {
        match t {
            Tog::Caps => self.cfg.trigger_caps_lock,
            Tog::AltRight => self.cfg.trigger_alt_right_click,
            Tog::AltQ => self.cfg.trigger_alt_q,
            Tog::Fullscreen => self.cfg.fullscreen_guard,
            Tog::Autostart => self.autostart,
            Tog::Island => self.cfg.island_hud,
            Tog::Updates => self.cfg.check_updates,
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
            Tog::Updates => self.cfg.check_updates = v,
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

    /// Gợi ý chân trang cho ô nhập `id`.
    fn edit_hint(&self, id: usize) -> &'static str {
        let vi = self.vi();
        if (ID_RVALUE..ID_RVALUE + ROWS).contains(&id) {
            kind_hint(self.kind_at(id - ID_RVALUE), vi)
        } else if (ID_RLABEL..ID_RLABEL + ROWS).contains(&id) {
            tr(vi, "Tên chip, tối đa 14 ký tự", "Chip label, max 14 chars")
        } else if (ID_FDIR..ID_FDIR + FOLDER_ROWS).contains(&id) {
            tr(
                vi,
                "Đường dẫn thư mục môn học (hoặc bấm … để chọn)",
                "Course folder path (or click … to browse)",
            )
        } else if (ID_FTMPL..ID_FTMPL + FOLDER_ROWS).contains(&id) {
            tr(
                vi,
                "Vd: {MSSV}_Lab{N} hoặc {MSSV}_{ThuMuc}_{HoTen}",
                "e.g. {MSSV}_Lab{N} or {MSSV}_{ThuMuc}_{HoTen}",
            )
        } else if id == ID_SEARCH {
            tr(
                vi,
                "Gõ không dấu: khoa may, wifi…",
                "e.g. lock, wifi, ctrl+t…",
            )
        } else {
            ""
        }
    }

    /// Đổ danh sách `folder_templates` vào các ô EDIT đang thấy và ẩn ô thừa.
    fn load_folders(&self) {
        let on = self.page == Page::Folders;
        for i in 0..FOLDER_ROWS {
            let idx = self.folder_top + i;
            let show = on && idx < self.folders.len();
            let cmd = if show { SW_SHOW } else { SW_HIDE };
            unsafe {
                if let Some(r) = self.folders.get(idx) {
                    let _ = SetWindowTextW(self.fdir[i], &HSTRING::from(&r.dir));
                    let _ = SetWindowTextW(self.ftmpl[i], &HSTRING::from(&r.template));
                } else {
                    let _ = SetWindowTextW(self.fdir[i], &HSTRING::from(""));
                    let _ = SetWindowTextW(self.ftmpl[i], &HSTRING::from(""));
                }
                let _ = ShowWindow(self.fdir[i], cmd);
                let _ = ShowWindow(self.ftmpl[i], cmd);
            }
        }
    }

    /// Đọc các ô EDIT đang thấy ở trang `Page::Folders` vào `self.folders`.
    fn read_folders(&mut self) {
        for i in 0..FOLDER_ROWS {
            let idx = self.folder_top + i;
            if let Some(r) = self.folders.get_mut(idx) {
                r.dir = edit_text(self.fdir[i]);
                r.template = edit_text(self.ftmpl[i]);
            }
        }
    }

    fn add_folder_rule(&mut self) {
        if self.folders.len() >= MAX_FOLDER_RULES {
            return;
        }
        self.read_folders();
        self.folders.push(FolderRule {
            dir: String::new(),
            template: "{MSSV}_{ThuMuc}_Lab{N}".into(),
        });
        let last = self.folders.len() - 1;
        self.folder_top = scroll_into_view(self.folder_top, last, FOLDER_ROWS);
        self.load_folders();
        let vis = last - self.folder_top;
        if vis < FOLDER_ROWS {
            self.focus_edit(self.fdir[vis]);
        }
    }

    fn delete_folder_rule(&mut self, visible_row: usize) {
        self.read_folders();
        let idx = self.folder_top + visible_row;
        if idx >= self.folders.len() {
            return;
        }
        if self.folders.len() == 1 {
            self.folders[0] = FolderRule::default();
        } else {
            self.folders.remove(idx);
        }
        let max_top = self.folders.len().saturating_sub(FOLDER_ROWS);
        self.folder_top = self.folder_top.min(max_top);
        self.load_folders();
    }

    /// Đổ profile đang chọn vào các ô.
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

    fn reveal_sel(&mut self) {
        self.list_top = scroll_into_view(self.list_top, self.sel, LIST_ROWS);
        let max_top = self.prof.len().saturating_sub(LIST_ROWS);
        self.list_top = self.list_top.min(max_top);
    }

    fn select_profile(&mut self, i: usize) {
        if i < self.prof.len() && i != self.sel {
            self.read_profile();
            self.hint = "";
            self.sel = i;
            self.reveal_sel();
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
        self.reveal_sel();
        self.load_profile();
        self.focus_edit(self.pname);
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
        self.reveal_sel();
        self.load_profile();
    }

    /// Đổi chỗ profile đang chọn với profile kế bên (`up` = lên trên).
    fn move_profile(&mut self, up: bool) {
        let i = self.sel;
        let j = if up {
            match i.checked_sub(1) {
                Some(j) => j,
                None => return,
            }
        } else if i + 1 < self.prof.len() {
            i + 1
        } else {
            return;
        };
        self.read_profile();
        self.prof.swap(i, j);
        if self.active == i {
            self.active = j;
        } else if self.active == j {
            self.active = i;
        }
        self.sel = j;
        self.reveal_sel();
    }

    fn dragging_sector(&self) -> Option<usize> {
        match self.pressed {
            Some(Item::Sector(i)) => Some(i),
            _ => None,
        }
    }

    fn cancel_sector(&mut self) {
        self.wheel_selected = None;
        if matches!(self.pressed.take(), Some(Item::Sector(_))) {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    fn show_page(&mut self, page: Page) {
        self.cancel_sector();
        if self.page == page {
            return;
        }
        self.status.clear();
        self.hover = None;
        if self.page == Page::Profiles {
            self.read_profile();
        } else if self.page == Page::Folders {
            self.read_folders();
        }
        self.page = page;
        if page == Page::History {
            self.hist = crate::submit_pro::read_log(&crate::submit_pro::log_path());
            self.hist_hi = self.hist_hi.min(self.hist.len().saturating_sub(1));
            self.hist_top = self.hist_top.min(self.hist.len().saturating_sub(HIST_ROWS));
        }
        self.focused = None;
        self.kf = None;
        self.hint = "";
        let cmd = |on: bool| if on { SW_SHOW } else { SW_HIDE };
        unsafe {
            for e in self.edits {
                let _ = ShowWindow(e, cmd(page == Page::General));
            }
            for e in self.prof_edits() {
                let _ = ShowWindow(e, cmd(page == Page::Profiles));
            }
            let _ = ShowWindow(self.search, cmd(page == Page::Library));
            let _ = SetFocus(self.hwnd);
        }
        self.load_folders();
    }

    // ── Thư viện ──

    fn open_library(&mut self, row: usize) {
        self.read_profile();
        self.lib_row = row;
        self.show_page(Page::Library);
        unsafe {
            let _ = SetWindowTextW(self.search, &HSTRING::from(""));
        }
        self.lib_cat = 0;
        self.refilter();
        self.focus_edit(self.search);
        let vi = self.vi();
        self.hint = if vi {
            "Chọn hành động cho hàng đang sửa"
        } else {
            "Pick an action for the row"
        };
    }

    fn refilter(&mut self) {
        let q = edit_text(self.search);
        let cat = self.lib_cat.checked_sub(1);
        self.lib_items = presets::filter(cat, &q);
        self.lib_top = 0;
        self.lib_hi = 0;
    }

    fn lib_move(&mut self, delta: isize) {
        if self.lib_items.is_empty() {
            return;
        }
        let n = self.lib_items.len() as isize;
        self.lib_hi = (self.lib_hi as isize + delta).clamp(0, n - 1) as usize;
        self.lib_top = scroll_into_view(self.lib_top, self.lib_hi, LIB_ROWS);
    }

    /// Gắn mục thư viện thứ `i` (trong `lib_items`) vào hàng đang chọn, quay lại Profiles.
    fn apply_preset(&mut self, i: usize) {
        let Some(&pi) = self.lib_items.get(i) else {
            return;
        };
        let vi = self.vi();
        let row = self.lib_row;
        if let Some(a) = self
            .prof
            .get_mut(self.sel)
            .and_then(|p| p.actions.get_mut(row))
        {
            let main = a.main;
            *a = PRESETS[pi].action(vi, &a.slot.clone());
            a.main = main;
        }
        self.show_page(Page::Profiles);
        self.load_profile();
        self.status = format!(
            "{} {}: {}",
            tr(vi, "Đã gắn hàng", "Assigned row"),
            row + 1,
            PRESETS[pi].label(vi)
        );
        self.status_ok = true;
        self.focus_edit(self.rlabel[row]);
    }

    // ── Bàn phím ──

    fn focus_edit(&mut self, h: HWND) {
        unsafe {
            let _ = SetFocus(h);
            SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            let id = GetDlgCtrlID(h) as usize;
            self.focused = Some(id);
            self.hint = self.edit_hint(id);
        }
        self.kf = None;
    }

    fn focus_item(&mut self, it: Item) {
        unsafe {
            let _ = SetFocus(self.hwnd);
        }
        self.focused = None;
        self.hint = "";
        self.kf = Some(it);
        if let Item::ProfSel(i) = it {
            self.list_top = scroll_into_view(self.list_top, i, LIST_ROWS);
        }
        if let Item::LibEntry(i) = it {
            self.lib_top = scroll_into_view(self.lib_top, i, LIB_ROWS);
        }
    }

    /// Thứ tự Tab của trang hiện tại.
    fn stops(&self) -> Vec<Stop> {
        use Item::*;
        let mut v = TABS.map(|page| Stop::It(Tab(page))).to_vec();
        match self.page {
            Page::Wheel => {
                v.extend((0..8).map(|i| Stop::It(Sector(i))));
                v.push(Stop::It(Flick));
                v.push(Stop::It(SubFlick));
                v.push(Stop::It(WheelReset));
            }
            Page::History => {
                if !self.hist.is_empty() {
                    v.push(Stop::It(HistRow(self.hist_hi)));
                }
                v.push(Stop::It(HistLog));
            }
            Page::General => {
                v.extend(self.edits.iter().map(|e| Stop::Edit(*e)));
                v.push(Stop::It(FolderRules));
                v.push(Stop::It(Mode(SubmitMode::Rename)));
                v.push(Stop::It(Mode(SubmitMode::Copy)));
                v.extend((0..self.lay.accents.len()).map(|i| Stop::It(Accent(i))));
                for t in [Tog::Caps, Tog::AltRight, Tog::AltQ, Tog::Fullscreen] {
                    v.push(Stop::It(Toggle(t)));
                }
                v.push(Stop::It(Lang(true)));
                v.push(Stop::It(Lang(false)));
                for t in [Tog::Autostart, Tog::Island, Tog::Updates] {
                    v.push(Stop::It(Toggle(t)));
                }
                v.push(Stop::It(OpenJson));
            }
            Page::Folders => {
                let vis = self
                    .folders
                    .len()
                    .saturating_sub(self.folder_top)
                    .min(FOLDER_ROWS);
                for i in 0..vis {
                    v.push(Stop::Edit(self.fdir[i]));
                    v.push(Stop::Edit(self.ftmpl[i]));
                    v.push(Stop::It(FolderBrowse(i)));
                    v.push(Stop::It(FolderDel(i)));
                }
                v.push(Stop::It(FolderAdd));
                v.push(Stop::It(FolderBack));
            }
            Page::Profiles => {
                v.push(Stop::It(ProfSel(self.sel)));
                for it in [ProfAdd, ProfDel, ProfUp, ProfDown, ProfDefault] {
                    v.push(Stop::It(it));
                }
                v.push(Stop::Edit(self.pname));
                v.push(Stop::Edit(self.papps));
                for i in 0..ROWS {
                    v.push(Stop::Edit(self.rlabel[i]));
                    v.push(Stop::It(RowSlot(i)));
                    v.push(Stop::It(RowKind(i)));
                    v.push(Stop::Edit(self.rvalue[i]));
                    v.push(Stop::It(RowMain(i)));
                    v.push(Stop::It(RowPick(i)));
                }
                v.push(Stop::It(Import));
                v.push(Stop::It(Export));
            }
            Page::Library => {
                v.push(Stop::Edit(self.search));
                v.push(Stop::It(LibCat(self.lib_cat)));
                if !self.lib_items.is_empty() {
                    v.push(Stop::It(LibEntry(self.lib_hi)));
                }
                v.push(Stop::It(LibBack));
            }
        }
        v.push(Stop::It(Cancel));
        v.push(Stop::It(Save));
        v
    }

    fn current_stop(&self, from: HWND, stops: &[Stop]) -> Option<usize> {
        stops.iter().position(|s| match s {
            Stop::Edit(h) => *h == from,
            Stop::It(it) => {
                from == self.hwnd
                    && self.kf.is_some_and(|k| {
                        k == *it
                            || matches!(
                                (k, it),
                                (Item::ProfSel(_), Item::ProfSel(_))
                                    | (Item::HistRow(_), Item::HistRow(_))
                                    | (Item::LibCat(_), Item::LibCat(_))
                                    | (Item::LibEntry(_), Item::LibEntry(_))
                            )
                    })
            }
        })
    }

    fn key(&mut self, from: HWND, vk: VIRTUAL_KEY, shift: bool, ctrl: bool) -> KeyAct {
        if vk == VK_ESCAPE && (self.dragging_sector().is_some() || self.wheel_selected.is_some()) {
            self.cancel_sector();
            self.invalidate();
            return KeyAct::Done;
        }
        if self.dragging_sector().is_some() {
            return KeyAct::Done;
        }
        // Ctrl+Tab: đổi tab Chung → Profiles → Lịch sử → Bố cục.
        if vk == VK_TAB && ctrl {
            let cur = match self.page {
                Page::Folders => 0,
                Page::Library => 1,
                p => TABS.iter().position(|t| *t == p).unwrap_or(0),
            };
            let next = TABS[(cur + if shift { 3 } else { 1 }) % TABS.len()];
            self.show_page(next);
            self.invalidate();
            return KeyAct::Done;
        }
        if vk == VK_TAB {
            let stops = self.stops();
            let n = stops.len();
            let next = match self.current_stop(from, &stops) {
                Some(i) if shift => (i + n - 1) % n,
                Some(i) => (i + 1) % n,
                None if shift => n - 1,
                None => 0,
            };
            match stops[next] {
                Stop::Edit(h) => self.focus_edit(h),
                Stop::It(it) => self.focus_item(it),
            }
            self.invalidate();
            return KeyAct::Done;
        }
        if vk == VK_ESCAPE {
            if self.page == Page::Library {
                self.show_page(Page::Profiles);
                self.invalidate();
                return KeyAct::Done;
            }
            if self.page == Page::Folders {
                self.show_page(Page::General);
                self.invalidate();
                return KeyAct::Done;
            }
            return KeyAct::Close;
        }
        if self.page == Page::Library && from == self.search {
            let d = match vk {
                VK_DOWN => 1,
                VK_UP => -1,
                VK_NEXT => LIB_ROWS as isize,
                VK_PRIOR => -(LIB_ROWS as isize),
                VK_RETURN => {
                    self.apply_preset(self.lib_hi);
                    self.invalidate();
                    return KeyAct::Done;
                }
                _ => return KeyAct::Pass,
            };
            self.lib_move(d);
            self.invalidate();
            return KeyAct::Done;
        }
        if from != self.hwnd {
            return KeyAct::Pass;
        }
        let Some(it) = self.kf else {
            return KeyAct::Pass;
        };
        if let Item::Sector(i) = it {
            let n = Slot::ALL.len();
            let next = match vk {
                VK_RIGHT | VK_DOWN => (i + 1) % n,
                VK_LEFT | VK_UP => (i + n - 1) % n,
                VK_SPACE | VK_RETURN => return KeyAct::Click(it),
                _ => return KeyAct::Pass,
            };
            self.focus_item(Item::Sector(next));
            self.invalidate();
            return KeyAct::Done;
        }
        let step: isize = match vk {
            VK_DOWN => 1,
            VK_UP => -1,
            VK_NEXT => LIB_ROWS as isize,
            VK_PRIOR => -(LIB_ROWS as isize),
            VK_SPACE | VK_RETURN => return KeyAct::Click(it),
            _ => return KeyAct::Pass,
        };
        match it {
            Item::ProfSel(_) => {
                let i = (self.sel as isize + step).clamp(0, self.prof.len() as isize - 1);
                self.select_profile(i as usize);
                self.kf = Some(Item::ProfSel(self.sel));
            }
            Item::LibCat(_) => {
                let j = (self.lib_cat as isize + step.signum()).clamp(0, CATS.len() as isize);
                self.lib_cat = j as usize;
                self.refilter();
                self.kf = Some(Item::LibCat(self.lib_cat));
            }
            Item::LibEntry(_) => {
                self.lib_move(step);
                self.kf = Some(Item::LibEntry(self.lib_hi));
            }
            Item::HistRow(_) if !self.hist.is_empty() => {
                let n = self.hist.len() as isize;
                self.hist_hi = (self.hist_hi as isize + step).clamp(0, n - 1) as usize;
                self.hist_top = scroll_into_view(self.hist_top, self.hist_hi, HIST_ROWS);
                self.kf = Some(Item::HistRow(self.hist_hi));
            }
            _ => return KeyAct::Pass,
        }
        self.invalidate();
        KeyAct::Done
    }

    fn wheel(&mut self, x: i32, y: i32, delta: i16) {
        let step: isize = if delta > 0 { -1 } else { 1 };
        let inside = |rs: &[RECT]| rs.iter().any(|r| gdi::contains(r, x, y));
        match self.page {
            Page::Folders if self.folders.len() > FOLDER_ROWS => {
                self.read_folders();
                let max = self.folders.len().saturating_sub(FOLDER_ROWS) as isize;
                self.folder_top = (self.folder_top as isize + step).clamp(0, max) as usize;
                self.load_folders();
            }
            Page::Profiles if inside(&self.lay.prof_rows) => {
                let max = self.prof.len().saturating_sub(LIST_ROWS) as isize;
                self.list_top = (self.list_top as isize + step * 2).clamp(0, max) as usize;
            }
            Page::Library if inside(&self.lay.lib_items) => {
                let max = self.lib_items.len().saturating_sub(LIB_ROWS) as isize;
                self.lib_top = (self.lib_top as isize + step * 3).clamp(0, max) as usize;
            }
            Page::History if inside(&self.lay.hist_rows) => {
                let max = self.hist.len().saturating_sub(HIST_ROWS) as isize;
                self.hist_top = (self.hist_top as isize + step * 2).clamp(0, max) as usize;
            }
            Page::Library if inside(&self.lay.lib_cats) => {
                self.lib_cat =
                    (self.lib_cat as isize + step).clamp(0, CATS.len() as isize) as usize;
                self.refilter();
            }
            _ => return,
        }
        self.invalidate();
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

    /// Mở Explorer, chọn sẵn file đã nộp (file đã bị đổi/xóa → mở thư mục chứa nó).
    fn reveal_hist(&mut self, i: usize) {
        let vi = self.vi();
        let Some(e) = self.hist.get(i) else {
            return;
        };
        self.hist_hi = i;
        let path = std::path::Path::new(&e.to);
        if path.exists() {
            let args = format!("/select,\"{}\"", path.display());
            unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(
                    None,
                    w!("open"),
                    w!("explorer.exe"),
                    &HSTRING::from(args),
                    None,
                    SW_SHOWNORMAL,
                );
            }
        } else if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
            crate::tray::open_folder(dir);
            self.status = tr(
                vi,
                "File đã đổi tên / xóa — mở thư mục chứa nó",
                "File was moved — opened its folder",
            )
            .into();
        } else {
            self.status = tr(vi, "Không còn thư mục này", "Folder no longer exists").into();
        }
    }

    /// Ghi cấu hình + registry. Lỗi → hiện ở chân trang, không đóng cửa sổ.
    fn save(&mut self) -> bool {
        self.read_edits();
        if self.page == Page::Folders {
            self.read_folders();
        }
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
        cur.check_updates = self.cfg.check_updates;
        cur.accent_color = self.cfg.accent_color.clone();
        cur.wheel_order = self.cfg.wheel_order;
        cur.right_flick = self.cfg.right_flick;
        cur.sub_flick = self.cfg.sub_flick;
        if !cur.trigger_caps_lock && !cur.trigger_alt_right_click && !cur.trigger_alt_q {
            self.show_page(Page::General);
            self.focus_item(Item::Toggle(Tog::Caps));
            self.status = tr(
                self.vi(),
                "Cần bật ít nhất 1 cách kích hoạt",
                "Enable at least one trigger",
            )
            .into();
            return false;
        }
        // Kiểm tra quy tắc `folder_templates`.
        match folders::validate_rules(&self.folders, self.vi()) {
            Ok(map) => cur.folder_templates = map,
            Err((idx, missing_dir, msg)) => {
                self.show_page(Page::Folders);
                self.folder_top = scroll_into_view(self.folder_top, idx, FOLDER_ROWS);
                self.load_folders();
                let vis = idx - self.folder_top;
                if vis < FOLDER_ROWS {
                    self.focus_edit(if missing_dir {
                        self.fdir[vis]
                    } else {
                        self.ftmpl[vis]
                    });
                }
                self.status = msg;
                return false;
            }
        }
        // Profiles: chỉ ghi khi có thay đổi (không đè lựa chọn profile vừa cuộn ở vòng tròn).
        if self.page == Page::Profiles {
            self.read_profile();
        }
        if let Err((i, field, e)) = profiles::validate_fields(&self.prof, self.vi()) {
            use profiles::InvalidField;
            self.show_page(Page::Profiles);
            self.select_profile(i);
            self.reveal_sel();
            match field {
                InvalidField::Name => self.focus_edit(self.pname),
                InvalidField::Label(r) if r < ROWS => self.focus_edit(self.rlabel[r]),
                InvalidField::Value(r) if r < ROWS => self.focus_edit(self.rvalue[r]),
                InvalidField::Slot(r) if r < ROWS => self.focus_item(Item::RowSlot(r)),
                InvalidField::Kind(r) if r < ROWS => self.focus_item(Item::RowKind(r)),
                _ => self.focus_item(Item::ProfSel(i)),
            }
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

    /// Thay danh sách đang sửa bằng profile nhập từ file (chưa ghi — bấm Lưu mới áp dụng).
    fn imported(&mut self, list: Vec<Profile>) {
        let n = list.len();
        self.prof = padded(&list[..n.min(MAX_PROFILES)]);
        self.sel = 0;
        self.active = 0;
        self.list_top = 0;
        self.load_profile();
        let vi = self.vi();
        self.status = format!(
            "{} {n} profile — {}",
            tr(vi, "Đã nhập", "Imported"),
            tr(vi, "bấm Lưu để áp dụng", "press Save to apply")
        );
        self.status_ok = true;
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

/// Việc cần làm sau khi trả `STUDIO` (hộp thoại file chạy vòng lặp message riêng).
enum After {
    None,
    Close,
    OpenJson,
    OpenLog,
    Import,
    Export(Vec<Profile>),
    FolderBrowse(usize),
}

fn click(item: Item) {
    let mut after = After::None;
    with_studio(|s| {
        s.status.clear();
        s.status_ok = false;
        match item {
            Item::Sector(i) => {
                if let Some(start) = s.wheel_selected.take() {
                    s.cfg.wheel_order.swap(start, i);
                    if start != i {
                        s.status = format!(
                            "{} {} ↔ {}",
                            tr(s.vi(), "Đã đổi cánh", "Swapped sectors"),
                            start + 1,
                            i + 1
                        );
                        s.status_ok = true;
                    }
                } else {
                    s.wheel_selected = Some(i);
                }
            }
            Item::WheelReset => {
                s.cancel_sector();
                s.cfg.wheel_order = std::array::from_fn(|i| i);
                s.status = tr(s.vi(), "Đã đặt lại thứ tự cánh", "Sector order reset").into();
                s.status_ok = true;
            }
            Item::Flick => s.cfg.right_flick = !s.cfg.right_flick,
            Item::SubFlick => s.cfg.sub_flick = !s.cfg.sub_flick,
            Item::FolderRules => s.show_page(Page::Folders),
            Item::FolderBack => s.show_page(Page::General),
            Item::FolderAdd => s.add_folder_rule(),
            Item::FolderDel(row) => s.delete_folder_rule(row),
            Item::FolderBrowse(row) => {
                s.read_folders();
                let abs = s.folder_top + row;
                if abs < s.folders.len() {
                    after = After::FolderBrowse(abs);
                }
            }
            Item::Toggle(t) => s.flip(t),
            Item::Mode(m) => s.cfg.submit_mode = m,
            Item::Lang(vi) => s.cfg.language = if vi { "vi" } else { "en" }.into(),
            Item::Accent(i) => s.pick_accent(i),
            Item::Save => {
                if s.save() {
                    after = After::Close;
                }
            }
            Item::Cancel | Item::Close => after = After::Close,
            Item::OpenJson => after = After::OpenJson,
            Item::Tab(p) => s.show_page(p),
            Item::ProfSel(i) => s.select_profile(i),
            Item::ProfAdd => s.add_profile(),
            Item::ProfDel => s.delete_profile(),
            Item::ProfUp => s.move_profile(true),
            Item::ProfDown => s.move_profile(false),
            Item::ProfDefault => s.active = s.sel,
            Item::RowSlot(i) => {
                let vi = s.vi();
                if let Some(p) = s.prof.get_mut(s.sel) {
                    if let Some(a) = p.actions.get_mut(i) {
                        a.slot = next_profile_slot(&s.cfg.wheel_order, &a.slot).into();
                        if let Some(pos) = slot_position(&s.cfg.wheel_order, &a.slot) {
                            let name = theme::slot_label(Slot::ALL[s.cfg.wheel_order[pos]], vi);
                            s.status = format!("{} {} · {name}", tr(vi, "Cánh", "Sector"), pos + 1);
                            s.status_ok = true;
                        }
                    }
                    profiles::fix_main_after_slot_change(&mut p.actions, i);
                }
            }
            Item::RowMain(i) => {
                let vi = s.vi();
                if let Some(p) = s.prof.get_mut(s.sel) {
                    profiles::toggle_main(&mut p.actions, i);
                    if let Some(a) = p.actions.get(i) {
                        let number = slot_position(&s.cfg.wheel_order, &a.slot)
                            .map_or_else(|| "?".into(), |pos| (pos + 1).to_string());
                        s.status = if a.main {
                            format!(
                                "{} {} → {}",
                                tr(vi, "Cánh", "Petal"),
                                number,
                                tr(vi, "hành động hàng này", "this row's action")
                            )
                        } else {
                            format!(
                                "{} {}: {}",
                                tr(vi, "Cánh", "Petal"),
                                number,
                                tr(vi, "dùng lại chức năng gốc", "back to built-in")
                            )
                        };
                        s.status_ok = true;
                    }
                }
            }
            Item::RowKind(i) => {
                if let Some(a) = s.prof.get_mut(s.sel).and_then(|p| p.actions.get_mut(i)) {
                    a.kind = profiles::next_of(&profiles::KINDS, &a.kind);
                }
                s.hint = kind_hint(s.kind_at(i), s.vi());
            }
            Item::RowPick(i) => s.open_library(i),
            Item::Import => after = After::Import,
            Item::Export => {
                s.read_profile();
                after = After::Export(profiles::clean(&s.prof));
            }
            Item::LibCat(j) => {
                s.lib_cat = j;
                s.refilter();
            }
            Item::LibEntry(i) => s.apply_preset(i),
            Item::LibBack => s.show_page(Page::Profiles),
            Item::HistRow(i) => s.reveal_hist(i),
            Item::HistLog => after = After::OpenLog,
        }
        s.invalidate();
    });
    let Some((owner, vi)) = with_studio(|s| (s.hwnd, s.vi())) else {
        return;
    };
    match after {
        After::None => {}
        After::Close => close(),
        After::OpenJson => crate::tray::open_config(),
        After::OpenLog => crate::tray::open_in_notepad(&crate::submit_pro::log_path()),
        After::FolderBrowse(abs) => {
            let title = tr(vi, "Chọn thư mục môn học", "Select course folder");
            if let Some(dir) = folders::pick_folder(owner, title) {
                with_studio(|s| {
                    if let Some(r) = s.folders.get_mut(abs) {
                        r.dir = dir;
                        if r.template.trim().is_empty() {
                            r.template = "{MSSV}_{ThuMuc}_Lab{N}".into();
                        }
                    }
                    s.load_folders();
                    s.invalidate();
                });
            }
        }
        After::Import => {
            let title = tr(vi, "Nhập profiles", "Import profiles");
            if let Some(path) = crate::tray::file_dialog(owner, false, title) {
                let r = profiles::import(&path)
                    .and_then(|list| crate::tray::prepare_import(list, false, vi));
                if let Ok(list) = &r {
                    if !crate::tray::confirm_import(list, vi) {
                        return;
                    }
                }
                with_studio(|s| {
                    match r {
                        Ok(list) => s.imported(list),
                        Err(e) => s.status = e,
                    }
                    s.invalidate();
                });
            }
        }
        After::Export(list) => {
            let title = tr(vi, "Xuất profiles", "Export profiles");
            if let Some(path) = crate::tray::file_dialog(owner, true, title) {
                let r = profiles::export(&path, &list);
                with_studio(|s| {
                    match r {
                        Ok(()) => {
                            s.status = format!(
                                "{} {}",
                                tr(vi, "Đã xuất", "Exported"),
                                path.file_name()
                                    .map(|n| n.to_string_lossy())
                                    .unwrap_or_default()
                            );
                            s.status_ok = true;
                        }
                        Err(e) => s.status = e,
                    }
                    s.invalidate();
                });
            }
        }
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
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let mut wr = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr);
                let (x, y) = (p.x - wr.left, p.y - wr.top);
                let drag =
                    with_studio(|s| y < s.lay.tabs[0].top && !gdi::contains(&s.lay.close, x, y))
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
                let h = s.lay.hit(s.page, x, y, s.list_top, s.lib_top, s.hist_top);
                if h != s.hover {
                    s.hover = h;
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_studio(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let (sx, sy) = lparam_xy(lparam);
            let mut p = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut p);
            let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
            with_studio(|s| s.wheel(p.x, p.y, delta));
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_studio(|s| {
                if matches!(s.pressed.take(), Some(Item::Sector(_))) {
                    s.wheel_selected = None;
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            if with_studio(|s| {
                s.pressed = s.lay.hit(s.page, x, y, s.list_top, s.lib_top, s.hist_top);
                if s.dragging_sector().is_some() {
                    s.kf = None;
                    s.status.clear();
                    s.invalidate();
                    true
                } else {
                    false
                }
            }) == Some(true)
            {
                SetCapture(hwnd);
                return LRESULT(0);
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            let Some((Some(pressed), item)) = with_studio(|s| {
                let item = s.lay.hit(s.page, x, y, s.list_top, s.lib_top, s.hist_top);
                (s.pressed.take(), item)
            }) else {
                return LRESULT(0);
            };
            if let Item::Sector(start) = pressed {
                let _ = ReleaseCapture();
                let Some(Item::Sector(end)) = item else {
                    with_studio(|s| {
                        s.wheel_selected = None;
                        s.invalidate();
                    });
                    return LRESULT(0);
                };
                if start != end {
                    with_studio(|s| s.wheel_selected = Some(start));
                }
            } else if item != Some(pressed) {
                return LRESULT(0);
            }
            if let Some(item) = item {
                with_studio(|s| s.kf = None);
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
                    let folder_edit = (ID_FDIR..ID_FDIR + FOLDER_ROWS).contains(&id)
                        || (ID_FTMPL..ID_FTMPL + FOLDER_ROWS).contains(&id);
                    if general || profile || folder_edit || id == ID_SEARCH {
                        with_studio(|s| {
                            if code == EN_CHANGE {
                                s.status.clear();
                            }
                            match code {
                                EN_SETFOCUS => {
                                    s.focused = Some(id);
                                    s.kf = None;
                                    s.hint = s.edit_hint(id);
                                }
                                EN_KILLFOCUS => {
                                    if s.focused == Some(id) {
                                        s.focused = None;
                                    }
                                }
                                EN_CHANGE if general => s.read_edits(),
                                EN_CHANGE if folder_edit => s.read_folders(),
                                EN_CHANGE if id == ID_SEARCH => s.refilter(),
                                EN_CHANGE if id == ID_PNAME => {
                                    let name = edit_text(s.pname);
                                    if let Some(p) = s.prof.get_mut(s.sel) {
                                        p.name = name;
                                    }
                                }
                                EN_CHANGE => (),
                                _ => return,
                            }
                            s.invalidate();
                        });
                    }
                }
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            let s = STUDIO.with(|c| c.try_borrow_mut().ok().and_then(|mut o| o.take()));
            drop(s);
            if theme::set_user_accent(theme::parse_hex(&config::load_config().accent_color)) {
                crate::accent_refresh();
            }
            crate::schedule_idle_trim();
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn studio_icon(big: bool) -> windows::Win32::UI::WindowsAndMessaging::HICON {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXICON, SM_CXSMICON};
    static ICONS: std::sync::Mutex<Option<(u32, [isize; 2])>> = std::sync::Mutex::new(None);
    let accent = theme::accent_rgb();
    let mut cur = ICONS.lock().unwrap_or_else(|e| e.into_inner());
    if cur.map(|(a, _)| a) != Some(accent) {
        let icons = [SM_CXSMICON, SM_CXICON].map(|m| {
            let size = unsafe { GetSystemMetrics(m) }.clamp(16, 256) as u32;
            crate::appicon::create(size, accent)
                .map(|i| i.0 as isize)
                .unwrap_or(0)
        });
        *cur = Some((accent, icons));
    }
    let h = cur.map_or(0, |(_, i)| i[big as usize]);
    windows::Win32::UI::WindowsAndMessaging::HICON(h as *mut _)
}

fn set_window_icons(hwnd: HWND) {
    for (kind, big) in [(ICON_BIG, true), (ICON_SMALL, false)] {
        let icon = studio_icon(big);
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(kind as usize),
                LPARAM(icon.0 as isize),
            );
        }
    }
}

/// Mở Studio giữa màn hình đang có con trỏ (đã mở thì đưa lên trước). Gọi trên thread chính.
pub fn open() {
    open_page(false);
}

/// Đóng Studio (không lưu) — dùng cho kiểm thử rò rỉ tài nguyên.
pub fn close_now() {
    close();
}

/// `profiles_page` = mở thẳng tab Profiles (lần đầu mở; đã mở thì chỉ đưa lên trước).
pub fn open_page(profiles_page: bool) {
    open_at(if profiles_page {
        Page::Profiles
    } else {
        Page::General
    });
}

/// Mở Studio ở tab Lịch sử nộp bài (đã mở thì chuyển sang tab đó).
pub fn open_history() {
    if studio_hwnd().is_some() {
        with_studio(|s| {
            s.show_page(Page::History);
            s.invalidate();
        });
    }
    open_at(Page::History);
}

fn open_at(page: Page) {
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
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        mi.rcWork
    } else {
        gdi::rect(0, 0, 1920, 1080)
    };
    let k = studio_scale(dx, work);
    let px = |v: f32| (v * k).round() as i32;
    let (width, height) = (px(W), px(H));
    let x = work.left + ((work.right - work.left - width) / 2).max(0);
    let y = work.top + ((work.bottom - work.top - height) / 2).max(0);

    let font = gdi::font(px(14.0), false);
    let font_small = gdi::font(px(13.0), false);
    let font_bold = gdi::font(px(14.0), true);
    let font_title = gdi::font(px(20.0), true);
    let font_icon = gdi::icon_font(px(16.0));
    let fonts = [font, font_small, font_bold, font_title, font_icon];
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
            hIcon: studio_icon(true),
            hIconSm: studio_icon(false),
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
        set_window_icons(hwnd);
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
        let general = page == Page::General;
        let profiles_page = page == Page::Profiles;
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
        let mut fdir = [HWND::default(); FOLDER_ROWS];
        let mut ftmpl = [HWND::default(); FOLDER_ROWS];
        for i in 0..FOLDER_ROWS {
            fdir[i] = make(lay.folder_dir[i], ID_FDIR + i, "", 260, false);
            ftmpl[i] = make(lay.folder_tmpl[i], ID_FTMPL + i, "", 120, false);
        }
        let pname = make(lay.pname, ID_PNAME, "", 32, profiles_page);
        let papps = make(lay.papps, ID_PAPPS, "", 400, profiles_page);
        let mut rlabel = [HWND::default(); ROWS];
        let mut rvalue = [HWND::default(); ROWS];
        for i in 0..ROWS {
            rlabel[i] = make(lay.row_label[i], ID_RLABEL + i, "", 14, profiles_page);
            rvalue[i] = make(lay.row_value[i], ID_RVALUE + i, "", 260, profiles_page);
        }
        let search = make(lay.search, ID_SEARCH, "", 40, false);
        let folder_rules = folders::from_map(&cfg.folder_templates);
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
                font_icon,
                edit_brush: CreateSolidBrush(gdi::colorref(theme::CARD)),
                edits,
                focused: None,
                kf: None,
                hover: None,
                tracking: false,
                pressed: None,
                wheel_selected: None,
                status: String::new(),
                status_ok: false,
                hint: "",
                back: None,
                closing: false,
                page,
                folders: folder_rules,
                folder_top: 0,
                fdir,
                ftmpl,
                prof_orig: prof.clone(),
                prof,
                sel: active,
                active,
                active_orig: active,
                list_top: 0,
                pname,
                papps,
                rlabel,
                rvalue,
                search,
                lib_row: 0,
                lib_cat: 0,
                lib_items: Vec::new(),
                lib_top: 0,
                lib_hi: 0,
                hist: if page == Page::History {
                    crate::submit_pro::read_log(&crate::submit_pro::log_path())
                } else {
                    Vec::new()
                },
                hist_top: 0,
                hist_hi: 0,
            })
        });
        with_studio(|s| {
            s.reveal_sel();
            s.load_profile();
            s.load_folders();
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
        if needs_id && general && !edits[0].0.is_null() {
            let _ = SetFocus(edits[0]);
        }
    }
}
