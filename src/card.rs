//! Thẻ kết quả nổi cạnh con trỏ (sau OCR / QR / lấy màu): xem nhanh nội dung đã copy,
//! nút *Dịch* (mở Google Dịch trên trình duyệt), *Mở link* (QR là URL), *Đóng*.
//! Tự đóng sau 20 giây không đụng tới, khi bấm Esc hoặc khi click ra ngoài.

use crate::capture::Image;
use crate::theme::{self, Rgba};
use crate::{clipboard, gdi, hook, pin, table, textops};
use std::cell::RefCell;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, DeleteObject, EndPaint, GetDC, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, ReleaseDC, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, KillTimer, LoadCursorW, RegisterClassExW,
    SetForegroundWindow, SetTimer, ShowWindow, IDC_ARROW, SW_SHOW, SW_SHOWNORMAL, WA_INACTIVE,
    WM_ACTIVATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub struct CardData {
    pub title: String,
    pub text: String,
    /// Vị trí con trỏ (pixel màn hình) để đặt thẻ cạnh đó.
    pub at: (i32, i32),
    /// Ô màu (kết quả kính lúp).
    pub swatch: Option<(u8, u8, u8)>,
    /// Nội dung là URL → có nút "Mở link".
    pub url: bool,
    /// Có nút "Dịch".
    pub translate: bool,
    /// Ảnh vùng chọn + góc trên-trái trên màn hình → nút "Ghim ảnh".
    pub pin: Option<(Image, (i32, i32))>,
    /// Bảng bóc từ OCR → nút "Bảng" (Markdown ↔ CSV).
    pub table: Option<Vec<Vec<String>>>,
    /// Lưu vào lịch sử SnapLens (chỉ trong RAM, mất khi thoát app).
    pub remember: bool,
}

/// Số kết quả SnapLens giữ lại để xem lại.
const HISTORY_MAX: usize = 10;

/// 1 kết quả SnapLens đã copy (không giữ ảnh để tiết kiệm RAM).
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    title: String,
    text: String,
    url: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Btn {
    /// Lịch sử: kết quả cũ hơn.
    Older,
    /// Lịch sử: kết quả mới hơn.
    Newer,
    Copy,
    Open,
    Translate,
    Search,
    Pin,
    Table,
    Close,
}

struct Card {
    hwnd: HWND,
    data: CardData,
    vi: bool,
    k: f32,
    font: HFONT,
    font_bold: HFONT,
    font_icon: HFONT,
    body: RECT,
    buttons: Vec<(Btn, RECT)>,
    hover: Option<Btn>,
    tracking: bool,
    closing: bool,
    /// Đang hiện bảng dạng: 0 = chữ gốc, 1 = Markdown, 2 = CSV.
    table_fmt: u8,
    /// Đang xem lịch sử: vị trí trong `HISTORY` (0 = mới nhất).
    nav: Option<usize>,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font);
            let _ = DeleteObject(self.font_bold);
            let _ = DeleteObject(self.font_icon);
        }
    }
}

thread_local! {
    static CARD: RefCell<Option<Card>> = const { RefCell::new(None) };
    static HISTORY: RefCell<std::collections::VecDeque<Entry>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
}

/// Bỏ đuôi ", đã chép" khỏi tiêu đề (trong lịch sử chưa copy lại).
fn plain_title(t: &str) -> String {
    let t = t.replace(", đã chép", "").replace(", copied", "");
    t.replace("Đã chép chữ", "Chữ")
        .replace("Text copied", "Text")
}

/// Thêm vào đầu lịch sử (bỏ bản trùng chữ, giữ tối đa `HISTORY_MAX`).
fn push_history(list: &mut std::collections::VecDeque<Entry>, e: Entry) {
    list.retain(|x| x.text != e.text);
    list.push_front(e);
    list.truncate(HISTORY_MAX);
}

pub fn history_len() -> usize {
    HISTORY.with(|h| h.borrow().len())
}

/// Thẻ xem lại kết quả SnapLens gần nhất (hai nút mũi tên để lật, Chép để chép lại).
pub fn show_history(at: (i32, i32), vi: bool) {
    if history_len() == 0 {
        let data = CardData {
            title: if vi { "Chữ đã đọc" } else { "Text read" }.into(),
            text: if vi {
                "Chưa có gì ở đây. Chọn miếng Soi chữ, khoanh một vùng, 10 lần gần nhất sẽ nằm trong thẻ này. Tắt PieWheel là mất."
            } else {
                "Nothing yet. Pick the Read slice and drag a box; the last 10 results stay here until you quit PieWheel."
            }
            .into(),
            at,
            swatch: None,
            url: false,
            translate: false,
            pin: None,
            table: None,
            remember: false,
        };
        return show_inner(data, vi, None);
    }
    show_entry(0, at, vi);
}

fn show_entry(i: usize, at: (i32, i32), vi: bool) {
    let Some((e, n)) = HISTORY.with(|h| {
        let h = h.borrow();
        h.get(i).cloned().map(|e| (e, h.len()))
    }) else {
        return;
    };
    let data = CardData {
        title: format!(
            "{} {}/{n}: {}",
            if vi { "Đã đọc" } else { "Read" },
            i + 1,
            e.title
        ),
        translate: !e.url,
        url: e.url,
        text: e.text,
        at,
        swatch: None,
        pin: None,
        table: None,
        remember: false,
    };
    show_inner(data, vi, Some(i));
}

/// `WM_MOUSELEAVE` (nằm trong feature Win32_UI_Controls — khai báo tay cho gọn).
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_AUTO_CLOSE: usize = 1;
const AUTO_CLOSE_MS: u32 = 20_000;
/// Giới hạn chữ hiển thị (toàn bộ vẫn nằm trong clipboard).
const PREVIEW_CHARS: usize = 1200;

pub fn is_open() -> bool {
    CARD.with(|c| c.try_borrow().map(|o| o.is_some()).unwrap_or(true))
}

fn with_card<R>(f: impl FnOnce(&mut Card) -> R) -> Option<R> {
    CARD.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

fn btn_label(b: Btn, vi: bool, table_fmt: u8) -> &'static str {
    match (b, vi) {
        (Btn::Older, _) => "\u{E76B}",
        (Btn::Newer, _) => "\u{E76C}",
        (Btn::Search, true) => "Tìm tài liệu",
        (Btn::Search, false) => "Find docs",
        (Btn::Copy, true) => "Chép",
        (Btn::Copy, false) => "Copy",
        (Btn::Pin, true) => "Ghim ảnh",
        (Btn::Pin, false) => "Pin image",
        (Btn::Table, true) if table_fmt == 1 => "Bảng CSV",
        (Btn::Table, false) if table_fmt == 1 => "As CSV",
        (Btn::Table, true) => "Lấy bảng",
        (Btn::Table, false) => "Get table",
        (Btn::Open, true) => "Mở link",
        (Btn::Open, false) => "Open link",
        (Btn::Translate, true) => "Dịch",
        (Btn::Translate, false) => "Translate",
        (Btn::Close, true) => "Đóng",
        (Btn::Close, false) => "Close",
    }
}

fn preview(text: &str) -> String {
    if text.chars().count() <= PREVIEW_CHARS {
        return text.to_string();
    }
    let mut s: String = text.chars().take(PREVIEW_CHARS).collect();
    s.push('…');
    s
}

impl Card {
    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    fn paint(&self, dc: HDC, client: RECT) {
        gdi::fill(dc, client, theme::paper());
        let pad = self.px(14.0);
        gdi::text(
            dc,
            &self.data.title,
            gdi::rect(pad, pad - 2, client.right - pad, pad + self.px(18.0)),
            self.font_bold,
            theme::muted(),
            DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        let mut body = self.body;
        if let Some((r, g, b)) = self.data.swatch {
            let s = self.px(36.0);
            let sw = gdi::rect(body.left, body.top + 2, body.left + s, body.top + 2 + s);
            let c = Rgba::hex(((r as u32) << 16) | ((g as u32) << 8) | b as u32, 1.0);
            gdi::round_rect(dc, sw, self.px(16.0), Some(c), theme::line(), 1);
            body.left += s + self.px(12.0);
        }
        gdi::text(
            dc,
            &preview(&self.data.text),
            body,
            self.font,
            theme::ink(),
            DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        let n = history_len();
        for (b, r) in &self.buttons {
            let enabled = match (b, self.nav) {
                (Btn::Older, Some(i)) => i + 1 < n,
                (Btn::Newer, Some(i)) => i > 0,
                _ => true,
            };
            let hot = enabled && self.hover == Some(*b);
            let fill = if hot { theme::hover() } else { theme::card() };
            gdi::round_rect(dc, *r, self.px(16.0), Some(fill), theme::line(), 1);
            let fg = if !enabled {
                theme::line()
            } else if hot || *b == Btn::Close {
                theme::ink()
            } else {
                theme::enamel_ink()
            };
            gdi::text(
                dc,
                btn_label(*b, self.vi, self.table_fmt),
                *r,
                if matches!(b, Btn::Older | Btn::Newer) {
                    self.font_icon
                } else {
                    self.font
                },
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Btn> {
        self.buttons
            .iter()
            .find(|(_, r)| gdi::contains(r, x, y))
            .map(|(b, _)| *b)
    }
}

fn open_url(url: &str) {
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn close() {
    // `closing` chặn gọi lồng (DestroyWindow gửi WM_ACTIVATE → lại vào đây).
    let h = with_card(|c| (!std::mem::replace(&mut c.closing, true)).then_some(c.hwnd));
    if let Some(Some(h)) = h {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

/// Bảng → (tiêu đề, nội dung) theo định dạng 1 = Markdown, 2 = CSV.
fn table_text(t: &[Vec<String>], fmt: u8, vi: bool) -> (String, String) {
    let copied = if vi { "đã chép" } else { "copied" };
    if fmt == 2 {
        (format!("CSV, {copied}"), table::to_csv(t))
    } else {
        (format!("Markdown, {copied}"), table::to_markdown(t))
    }
}

fn click(b: Btn) {
    if matches!(b, Btn::Older | Btn::Newer) {
        let Some((Some(i), at, vi)) = with_card(|c| (c.nav, c.data.at, c.vi)) else {
            return;
        };
        let j = if b == Btn::Older {
            i + 1
        } else {
            match i.checked_sub(1) {
                Some(j) => j,
                None => return,
            }
        };
        if j < history_len() {
            show_entry(j, at, vi);
        }
        return;
    }
    if b == Btn::Copy {
        with_card(|c| {
            clipboard::write_text(&c.data.text);
            let copied = if c.vi { ", đã chép" } else { ", copied" };
            if !c.data.title.ends_with(copied) {
                c.data.title.push_str(copied);
            }
            unsafe {
                let _ = InvalidateRect(c.hwnd, None, false);
            }
        });
        return;
    }
    if b == Btn::Table {
        // Đổi định dạng bảng, copy, giữ thẻ mở.
        with_card(|c| {
            let Some(t) = c.data.table.as_ref() else {
                return;
            };
            c.table_fmt = if c.table_fmt == 1 { 2 } else { 1 };
            let (title, text) = table_text(t, c.table_fmt, c.vi);
            clipboard::write_text(&text);
            c.data.title = title;
            c.data.text = text;
            unsafe {
                let _ = InvalidateRect(c.hwnd, None, false);
            }
        });
        return;
    }
    let Some((text, vi, pin_img)) = with_card(|c| {
        let p = if b == Btn::Pin {
            c.data.pin.take()
        } else {
            None
        };
        (c.data.text.clone(), c.vi, p)
    }) else {
        return;
    };
    match b {
        Btn::Search => {
            let h = crate::actions::main_hwnd();
            if !crate::island::command(
                HWND(h as *mut _),
                crate::island::Command::DocumentSearch(&text),
            ) {
                crate::actions::notify(
                    h,
                    "Island",
                    if vi {
                        "Island chưa sẵn sàng"
                    } else {
                        "Island unavailable"
                    }
                    .into(),
                    true,
                );
            }
        }
        Btn::Open => open_url(text.trim()),
        Btn::Translate => open_url(&textops::translate_url(&text, if vi { "vi" } else { "en" })),
        _ => {}
    }
    close();
    if let Some((img, at)) = pin_img {
        if pin::show(&img, at) {
            crate::island::event(
                if vi {
                    "Đã ghim ảnh tham chiếu"
                } else {
                    "Reference image pinned"
                },
                "",
            );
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
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
            // Vẽ vào bộ đệm để không nháy và để góc bo được mịn.
            with_card(|c| {
                let Some(b) = crate::capture::Dib::new(client.right, client.bottom) else {
                    return c.paint(dc, client);
                };
                c.paint(b.dc(), client);
                let _ = BitBlt(dc, 0, 0, b.w, b.h, b.dc(), 0, 0, SRCCOPY);
            });
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => return LRESULT(0),
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            with_card(|c| {
                // Đang đọc → hoãn tự đóng.
                SetTimer(hwnd, TIMER_AUTO_CLOSE, AUTO_CLOSE_MS, None);
                if !c.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    c.tracking = TrackMouseEvent(&mut t).is_ok();
                }
                let h = c.hit(x, y);
                if h != c.hover {
                    c.hover = h;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_card(|c| {
                c.tracking = false;
                if c.hover.take().is_some() {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            if let Some(b) = with_card(|c| c.hit(x, y)).flatten() {
                click(b);
            }
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            close();
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == TIMER_AUTO_CLOSE => {
            close();
            return LRESULT(0);
        }
        WM_ACTIVATE if (wparam.0 & 0xffff) as u32 == WA_INACTIVE => {
            close();
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_AUTO_CLOSE);
            let card = CARD.with(|c| c.try_borrow_mut().ok().and_then(|mut o| o.take()));
            drop(card);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Hiện thẻ (đóng thẻ cũ nếu còn). Gọi trên thread chính.
pub fn show(data: CardData, vi: bool) {
    if data.remember {
        HISTORY.with(|h| {
            push_history(
                &mut h.borrow_mut(),
                Entry {
                    title: plain_title(&data.title),
                    text: data.text.clone(),
                    url: data.url,
                },
            )
        });
    }
    show_inner(data, vi, None);
}

fn show_inner(data: CardData, vi: bool, nav: Option<usize>) {
    theme::sync_dark();
    close();
    let at = POINT {
        x: data.at.0,
        y: data.at.1,
    };
    let mon = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
    let (mut dx, mut dy) = (96u32, 96u32);
    unsafe {
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
    }
    let k = dx.max(96) as f32 / 96.0;
    let px = |v: f32| (v * k).round() as i32;
    let font = gdi::font(px(14.0), false);
    let font_bold = gdi::font(px(13.0), true);
    let font_icon = gdi::icon_font(px(11.0));

    // Bố cục: tiêu đề · nội dung (tự xuống dòng, tối đa ~300 DIP) · hàng nút.
    let width = if data.swatch.is_some() {
        px(280.0)
    } else if data.translate {
        px(610.0)
    } else {
        px(400.0)
    };
    let pad = px(14.0);
    let body_left = pad;
    let body_w = width - 2 * pad - if data.swatch.is_some() { px(48.0) } else { 0 };
    // Đo cả chữ gốc lẫn bảng Markdown/CSV để đổi định dạng không bị cắt chữ.
    let mut candidates = vec![preview(&data.text)];
    if let Some(t) = &data.table {
        candidates.push(preview(&table::to_markdown(t)));
        candidates.push(preview(&table::to_csv(t)));
    }
    let measured = unsafe {
        let dc = GetDC(None);
        let mut best = gdi::rect(0, 0, 0, 0);
        for text in &candidates {
            let r = gdi::measure(
                dc,
                text,
                gdi::rect(0, 0, body_w, 0),
                font,
                DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
            );
            if r.bottom - r.top > best.bottom - best.top {
                best = r;
            }
        }
        ReleaseDC(None, dc);
        best
    };
    let min_body = if data.swatch.is_some() {
        px(40.0)
    } else {
        px(20.0)
    };
    let body_h = (measured.bottom - measured.top).clamp(min_body, px(300.0));
    let body_top = pad + px(26.0);
    let body = gdi::rect(body_left, body_top, width - pad, body_top + body_h);

    let mut kinds = Vec::new();
    if nav.is_some() {
        kinds.extend([Btn::Older, Btn::Newer, Btn::Copy]);
    }
    if data.url {
        kinds.push(Btn::Open);
    }
    if data.translate {
        kinds.push(Btn::Translate);
        kinds.push(Btn::Search);
    }
    if data.table.is_some() {
        kinds.push(Btn::Table);
    }
    if data.pin.is_some() {
        kinds.push(Btn::Pin);
    }
    kinds.push(Btn::Close);
    let btn_h = px(30.0);
    let btn_top = body.bottom + px(14.0);
    let height = btn_top + btn_h + pad;
    let mut buttons = Vec::new();
    let mut right = width - pad;
    for b in kinds.iter().rev() {
        let bw = px(match b {
            Btn::Older | Btn::Newer => 40.0,
            Btn::Close | Btn::Copy => 72.0,
            _ => 92.0,
        });
        buttons.push((*b, gdi::rect(right - bw, btn_top, right, btn_top + btn_h)));
        right -= bw + px(8.0);
    }
    buttons.reverse();

    // Đặt cạnh con trỏ, kẹp trong vùng làm việc của màn hình.
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        mi.rcWork
    } else {
        gdi::rect(0, 0, 1920, 1080)
    };
    let mut x = at.x + px(16.0);
    let mut y = at.y + px(16.0);
    if x + width > work.right {
        x = at.x - px(16.0) - width;
    }
    if y + height > work.bottom {
        y = at.y - px(16.0) - height;
    }
    x = x.clamp(work.left, (work.right - width).max(work.left));
    y = y.clamp(work.top, (work.bottom - height).max(work.top));

    let hwnd = unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return;
        };
        let class = w!("PieWheelCard");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("PieWheel"),
            WS_POPUP,
            x,
            y,
            width,
            height,
            None,
            None,
            hinst,
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = DeleteObject(font);
                let _ = DeleteObject(font_bold);
                let _ = DeleteObject(font_icon);
                return;
            }
        }
    };
    unsafe {
        // Bo góc + viền theo theme (Windows 11; Windows 10 bỏ qua).
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let border = gdi::colorref(theme::enamel());
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );
    }
    CARD.with(|c| {
        *c.borrow_mut() = Some(Card {
            hwnd,
            data,
            vi,
            k,
            font,
            font_bold,
            font_icon,
            body,
            buttons,
            hover: None,
            tracking: false,
            closing: false,
            table_fmt: 0,
            nav,
        })
    });
    // Test chỉ cần bố cục, không hiện cửa sổ lên máy đang dùng.
    if cfg!(test) {
        return;
    }
    unsafe {
        SetTimer(hwnd, TIMER_AUTO_CLOSE, AUTO_CLOSE_MS, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_newest_ten_without_duplicates() {
        let mut h = std::collections::VecDeque::new();
        let e = |t: &str| Entry {
            title: "Văn bản".into(),
            text: t.into(),
            url: false,
        };
        for i in 0..12 {
            push_history(&mut h, e(&i.to_string()));
        }
        assert_eq!(h.len(), HISTORY_MAX);
        assert_eq!(h[0].text, "11");
        assert_eq!(h[9].text, "2");
        // Kết quả trùng chữ → dời lên đầu, không nhân bản.
        push_history(&mut h, e("5"));
        assert_eq!(h.len(), HISTORY_MAX);
        assert_eq!(h[0].text, "5");
        assert_eq!(h.iter().filter(|x| x.text == "5").count(), 1);
        assert_eq!(plain_title("Mã QR, đã chép"), "Mã QR");
        assert_eq!(plain_title("Text copied, 3 lines"), "Text, 3 lines");
    }

    /// Vẽ thẻ ra ảnh để xem: `OV_SHOTS=<thư mục> cargo test card_shots -- --ignored`.
    #[test]
    #[ignore]
    fn card_shots() {
        let dir = std::path::PathBuf::from(std::env::var("OV_SHOTS").unwrap());
        crate::pie::register_gdi_fonts();
        let data = |title: &str, text: &str| CardData {
            title: title.into(),
            text: text.into(),
            at: (100, 100),
            swatch: None,
            url: false,
            translate: false,
            pin: None,
            table: None,
            remember: false,
        };
        let shoot = |d: CardData, name: &str, nav| {
            show_inner(d, true, nav);
            with_card(|c| {
                let mut r = RECT::default();
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(c.hwnd, &mut r);
                }
                let b = crate::capture::Dib::new(r.right, r.bottom).unwrap();
                c.hover = c.buttons.first().map(|b| b.0);
                c.paint(b.dc(), r);
                crate::pie::shots::save(&b, &dir.join(name));
            });
            close();
        };
        let mut d = data(
            "Đã chép chữ, 3 dòng",
            "Định luật II Newton: gia tốc của một vật tỉ lệ thuận với lực tác dụng\nvà tỉ lệ nghịch với khối lượng của vật.\nF = m.a",
        );
        d.translate = true;
        d.table = Some(vec![vec!["a".into(), "b".into()]]);
        shoot(d, "card-text.bmp", None);
        let mut d = data("Đã chép mã màu", "#D1495B\nrgb(209, 73, 91)");
        d.swatch = Some((209, 73, 91));
        shoot(d, "card-color.bmp", None);
        let mut d = data(
            "Lịch sử 1/3: Mã QR",
            "https://example.org/tai-lieu/chuong-3",
        );
        d.url = true;
        shoot(d, "card-history.bmp", Some(0));
    }

    #[test]
    fn preview_truncates_long_text() {
        assert_eq!(preview("abc"), "abc");
        let long = "x".repeat(PREVIEW_CHARS + 5);
        let p = preview(&long);
        assert_eq!(p.chars().count(), PREVIEW_CHARS + 1);
        assert!(p.ends_with('…'));
    }
}
