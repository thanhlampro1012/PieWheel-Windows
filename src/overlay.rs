//! Overlay toàn màn hình "đóng băng" (ảnh chụp tĩnh của mọi màn hình):
//! - `Mode::Lens` (cánh 2h SnapLens): kéo khoanh vùng → OCR / đọc QR.
//! - `Mode::Pick` (cánh 6h ngoài Explorer): kính lúp 8x lấy màu HEX/RGB, kéo để đo khoảng cách px.
//!
//! Chỉ tồn tại khi người dùng gọi; đóng là giải phóng ngay ảnh chụp.

use crate::capture::{Image, Screenshot};
use crate::card::{self, CardData};
use crate::theme::{self, Rgba};
use crate::{actions, clipboard, gdi, hook};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePen, DeleteObject, EndPaint, ExcludeClipRect, GetMonitorInfoW,
    InvalidateRect, LineTo, MonitorFromPoint, MoveToEx, RestoreDC, SaveDC, SelectObject,
    SetStretchBltMode, SetViewportOrgEx, StretchBlt, COLORONCOLOR, DT_CENTER, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT, PS_SOLID, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, LoadCursorW, RegisterClassExW,
    SetCursor, SetCursorPos, SetForegroundWindow, ShowWindow, IDC_CROSS, SW_SHOW, WA_INACTIVE,
    WM_ACTIVATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Lens,
    Pick,
}

/// Kéo ít hơn ngần này (px) thì coi như click.
const DRAG_MIN: i32 = 4;

struct Overlay {
    hwnd: HWND,
    mode: Mode,
    vi: bool,
    shot: Screenshot,
    dim: Option<crate::capture::Dib>,
    k: f32,
    font: HFONT,
    font_bold: HFONT,
    /// Vùng hiện chú thích (giữa mép trên màn hình chứa con trỏ), toạ độ client.
    hint: RECT,
    /// Màn hình chứa con trỏ lúc mở (client) — để kẹp kính lúp.
    monitor: RECT,
    cur: (i32, i32),
    press: Option<(i32, i32)>,
    sel: Option<RECT>,
    ruler: Option<((i32, i32), (i32, i32))>,
    ruler_copied: bool,
    closing: bool,
    /// Đã từng lên foreground chưa. Mở từ app khác (nút Chụp vùng của Island) có thể không
    /// được Windows cho foreground → không coi `WA_INACTIVE` đầu tiên là Alt+Tab bỏ đi.
    activated: bool,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font);
            let _ = DeleteObject(self.font_bold);
        }
    }
}

/// Việc cần làm sau khi đã nhả borrow (đóng cửa sổ có thể gửi message lồng nhau).
enum Finish {
    Cancel,
    /// Ảnh vùng chọn, vị trí con trỏ, góc trên-trái vùng chọn (toạ độ màn hình).
    Lens(Image, (i32, i32), (i32, i32)),
    Color(CardData),
}

thread_local! {
    static OV: RefCell<Option<Overlay>> = const { RefCell::new(None) };
    /// Lần khoanh vùng này chỉ để ghim ảnh (chip "Ghim vùng"), không OCR.
    static PIN_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Khoanh vùng rồi ghim ảnh nổi luôn.
pub fn start_pin(vi: bool) -> Result<(), String> {
    PIN_ONLY.with(|c| c.set(true));
    let r = start(Mode::Lens, vi);
    if r.is_err() {
        PIN_ONLY.with(|c| c.set(false));
    }
    r
}

fn with_ov<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OV.with(|c| c.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open() -> bool {
    OV.with(|c| c.try_borrow().map(|o| o.is_some()).unwrap_or(true))
}

fn norm_rect(a: (i32, i32), b: (i32, i32)) -> RECT {
    gdi::rect(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// Chữ đo thước: `120 × 45 px (128 px)`.
pub fn ruler_label(a: (i32, i32), b: (i32, i32)) -> String {
    let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    let d = ((dx * dx + dy * dy) as f32).sqrt().round() as i32;
    format!("{dx} × {dy} px ({d} px)")
}

pub fn hex_of(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

impl Overlay {
    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    /// Mỗi pixel màn hình phóng thành ô `cell` px (8x theo DIP).
    fn cell(&self) -> i32 {
        self.px(8.0).max(6)
    }

    /// Số pixel mỗi chiều trong kính lúp: lẻ (có pixel tâm), đủ rộng ~200 DIP cho bảng thông tin.
    fn loupe_n(&self) -> i32 {
        let n = (self.px(200.0) + self.cell() - 1) / self.cell();
        n | 1
    }

    /// Khung kính lúp + bảng thông tin, đặt lệch khỏi con trỏ và lật lại khi chạm mép.
    fn loupe_rect(&self) -> RECT {
        let size = self.loupe_n() * self.cell();
        let (w, h) = (size, size + self.px(52.0));
        let off = self.px(22.0);
        let m = self.monitor;
        let mut x = self.cur.0 + off;
        let mut y = self.cur.1 + off;
        if x + w > m.right {
            x = self.cur.0 - off - w;
        }
        if y + h > m.bottom {
            y = self.cur.1 - off - h;
        }
        gdi::rect(x, y, x + w, y + h)
    }

    fn ruler_rect(&self) -> Option<RECT> {
        let (a, b) = self.ruler?;
        let pad = self.px(130.0);
        Some(gdi::inflate(norm_rect(a, b), pad))
    }

    /// Vùng cần vẽ lại cho trạng thái hiện tại.
    fn dirty(&self) -> RECT {
        match self.mode {
            Mode::Lens => match self.sel {
                Some(s) => gdi::inflate(s, self.px(40.0)),
                None => gdi::rect(0, 0, 0, 0),
            },
            Mode::Pick => {
                let l = gdi::inflate(self.loupe_rect(), 2);
                match self.ruler_rect() {
                    Some(r) => gdi::union(l, r),
                    None => l,
                }
            }
        }
    }

    fn invalidate(&self, r: RECT) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, Some(&r), false);
        }
    }

    /// Nhãn men màu viền trắng: đọc được trên mọi thứ đang có trên màn hình.
    fn tag(&self, dc: HDC, r: RECT, s: &str) {
        let white = theme::ON_ENAMEL;
        let d = self.px(18.0);
        gdi::round_rect(dc, r, d, Some(theme::enamel()), white, self.px(1.5).max(1));
        gdi::text(
            dc,
            s,
            r,
            self.font_bold,
            white,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn paint(&self, dc: HDC, rp: RECT) {
        let (w, h) = (rp.right - rp.left, rp.bottom - rp.top);
        let shot = self.shot.dib.dc();
        unsafe {
            match self.mode {
                Mode::Lens => {
                    let bg = self.dim.as_ref().map(|d| d.dc()).unwrap_or(shot);
                    match self.sel {
                        Some(s) => {
                            let saved = SaveDC(dc);
                            ExcludeClipRect(dc, s.left, s.top, s.right, s.bottom);
                            let _ = BitBlt(dc, rp.left, rp.top, w, h, bg, rp.left, rp.top, SRCCOPY);
                            let _ = RestoreDC(dc, saved);
                            let _ = BitBlt(
                                dc,
                                s.left,
                                s.top,
                                s.right - s.left,
                                s.bottom - s.top,
                                shot,
                                s.left,
                                s.top,
                                SRCCOPY,
                            );
                            let bw = self.px(1.5).max(1);
                            gdi::round_rect(dc, gdi::inflate(s, bw), 0, None, theme::ON_ENAMEL, bw);
                            let out = gdi::inflate(s, bw * 2);
                            gdi::round_rect(dc, out, 0, None, theme::enamel(), bw);
                            let label = format!("{} × {}", s.right - s.left, s.bottom - s.top);
                            let (lw, lh) = (self.px(92.0), self.px(24.0));
                            let mut ly = s.bottom + self.px(8.0);
                            if ly + lh > self.monitor.bottom {
                                ly = s.top - self.px(8.0) - lh;
                            }
                            self.tag(dc, gdi::rect(s.left, ly, s.left + lw, ly + lh), &label);
                        }
                        None => {
                            let _ = BitBlt(dc, rp.left, rp.top, w, h, bg, rp.left, rp.top, SRCCOPY);
                        }
                    }
                }
                Mode::Pick => {
                    let _ = BitBlt(dc, rp.left, rp.top, w, h, shot, rp.left, rp.top, SRCCOPY);
                    self.paint_ruler(dc);
                    self.paint_loupe(dc);
                }
            }
        }
        let hint = match (self.mode, self.vi) {
            (Mode::Lens, true) => "Kéo để khoanh chữ, bảng hoặc mã QR. Esc để thôi.",
            (Mode::Lens, false) => "Drag around text, a table or a QR code. Esc to stop.",
            (Mode::Pick, true) => "Bấm để chép màu, kéo để đo, phím mũi tên để nhích. Esc để thôi.",
            (Mode::Pick, false) => {
                "Click to copy a colour, drag to measure, arrows to nudge. Esc to stop."
            }
        };
        self.tag(dc, self.hint, hint);
    }

    fn paint_ruler(&self, dc: HDC) {
        let Some((a, b)) = self.ruler else { return };
        unsafe {
            // Viền trắng ở dưới để thước không chìm vào nền cùng màu.
            for (w, c) in [
                (self.px(4.0).max(3), theme::ON_ENAMEL),
                (self.px(2.0).max(1), theme::enamel()),
            ] {
                let pen = CreatePen(PS_SOLID, w, gdi::colorref(c));
                let old = SelectObject(dc, pen);
                let _ = MoveToEx(dc, a.0, a.1, None);
                let _ = LineTo(dc, b.0, b.1);
                SelectObject(dc, old);
                let _ = DeleteObject(pen);
            }
        }
        let dot = self.px(5.0).max(3);
        for p in [a, b] {
            gdi::round_rect(
                dc,
                gdi::rect(p.0 - dot, p.1 - dot, p.0 + dot + 1, p.1 + dot + 1),
                dot * 2,
                Some(theme::enamel()),
                theme::ON_ENAMEL,
                1,
            );
        }
        let mut label = ruler_label(a, b);
        if self.ruler_copied {
            label.push_str(if self.vi { ", đã chép" } else { ", copied" });
        }
        let (lw, lh) = (
            self.px(if self.ruler_copied { 230.0 } else { 160.0 }),
            self.px(24.0),
        );
        let mx = (a.0 + b.0) / 2 - lw / 2;
        let my = (a.1 + b.1) / 2 + self.px(10.0);
        self.tag(dc, gdi::rect(mx, my, mx + lw, my + lh), &label);
    }

    fn paint_loupe(&self, dc: HDC) {
        let r = self.loupe_rect();
        let cell = self.cell();
        let n = self.loupe_n();
        let size = n * cell;
        let half = n / 2;
        let ix = r.left;
        unsafe {
            SetStretchBltMode(dc, COLORONCOLOR);
            let _ = StretchBlt(
                dc,
                ix,
                r.top,
                size,
                size,
                self.shot.dib.dc(),
                self.cur.0 - half,
                self.cur.1 - half,
                n,
                n,
                SRCCOPY,
            );
        }
        // Ô pixel tâm: viền đen + trắng để nổi trên mọi màu.
        let c = gdi::rect(
            ix + half * cell,
            r.top + half * cell,
            ix + (half + 1) * cell,
            r.top + (half + 1) * cell,
        );
        gdi::round_rect(dc, gdi::inflate(c, 1), 0, None, Rgba::hex(0x000000, 1.0), 1);
        gdi::round_rect(dc, c, 0, None, Rgba::hex(0xffffff, 1.0), 1);
        gdi::round_rect(
            dc,
            gdi::rect(r.left, r.top, r.right, r.top + size),
            0,
            None,
            theme::line(),
            1,
        );

        // Bảng thông tin: ô màu + HEX + RGB + toạ độ.
        let panel = gdi::rect(r.left, r.top + size, r.right, r.bottom);
        gdi::fill(dc, panel, theme::paper());
        gdi::round_rect(dc, panel, 0, None, theme::line(), 1);
        let Some((cr, cg, cb)) = self.shot.dib.pixel(self.cur.0, self.cur.1) else {
            return;
        };
        let pad = self.px(8.0);
        let sw = self.px(30.0);
        let swatch = gdi::rect(
            panel.left + pad,
            panel.top + pad,
            panel.left + pad + sw,
            panel.top + pad + sw,
        );
        gdi::round_rect(
            dc,
            swatch,
            self.px(6.0),
            Some(Rgba::hex(
                ((cr as u32) << 16) | ((cg as u32) << 8) | cb as u32,
                1.0,
            )),
            theme::line(),
            1,
        );
        let tx = swatch.right + pad;
        let line = self.px(17.0);
        gdi::text(
            dc,
            &hex_of(cr, cg, cb),
            gdi::rect(
                tx,
                panel.top + pad - 2,
                panel.right - pad,
                panel.top + pad + line,
            ),
            self.font_bold,
            theme::ink(),
            DT_SINGLELINE | DT_NOPREFIX,
        );
        let (sx, sy) = (self.cur.0 + self.shot.x, self.cur.1 + self.shot.y);
        gdi::text(
            dc,
            &format!("{sx}, {sy}"),
            gdi::rect(
                tx,
                panel.top + pad - 1,
                panel.right - pad,
                panel.top + pad + line,
            ),
            self.font,
            theme::muted(),
            DT_SINGLELINE | DT_NOPREFIX | DT_RIGHT,
        );
        gdi::text(
            dc,
            &format!("rgb({cr}, {cg}, {cb})"),
            gdi::rect(
                tx,
                panel.top + pad + line - 2,
                panel.right - pad,
                panel.bottom - 2,
            ),
            self.font,
            theme::muted(),
            DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn mouse_move(&mut self, x: i32, y: i32) {
        let before = self.dirty();
        self.cur = (x, y);
        if let Some(p) = self.press {
            let moved = (x - p.0).abs() >= DRAG_MIN || (y - p.1).abs() >= DRAG_MIN;
            match self.mode {
                Mode::Lens => self.sel = Some(norm_rect(p, (x, y))),
                Mode::Pick if moved || self.ruler.is_some() => {
                    self.ruler = Some((p, (x, y)));
                    self.ruler_copied = false;
                }
                Mode::Pick => {}
            }
        }
        let after = self.dirty();
        self.invalidate(before);
        self.invalidate(after);
    }

    fn mouse_down(&mut self, x: i32, y: i32) {
        let before = self.dirty();
        self.press = Some((x, y));
        self.cur = (x, y);
        if self.mode == Mode::Pick {
            self.ruler = None;
        } else {
            self.sel = None;
        }
        self.invalidate(before);
        unsafe {
            SetCapture(self.hwnd);
        }
    }

    fn mouse_up(&mut self, x: i32, y: i32) -> Option<Finish> {
        let p = self.press.take()?;
        unsafe {
            let _ = ReleaseCapture();
        }
        let dragged = (x - p.0).abs() >= DRAG_MIN || (y - p.1).abs() >= DRAG_MIN;
        let screen = (x + self.shot.x, y + self.shot.y);
        match self.mode {
            Mode::Lens => {
                if !dragged {
                    let before = self.dirty();
                    self.sel = None;
                    self.invalidate(before);
                    return None;
                }
                let r = norm_rect(p, (x, y));
                let img = self.shot.dib.crop(r)?;
                let origin = (r.left.max(0) + self.shot.x, r.top.max(0) + self.shot.y);
                Some(Finish::Lens(img, screen, origin))
            }
            Mode::Pick if dragged => {
                self.ruler = Some((p, (x, y)));
                let (dx, dy) = ((x - p.0).abs(), (y - p.1).abs());
                self.ruler_copied = clipboard::write_text(&format!("{dx} × {dy} px"));
                self.invalidate(self.dirty());
                None
            }
            Mode::Pick => self.pick_color(x, y),
        }
    }

    fn pick_color(&self, x: i32, y: i32) -> Option<Finish> {
        let (r, g, b) = self.shot.dib.pixel(x, y)?;
        let hex = hex_of(r, g, b);
        clipboard::write_text(&hex);
        Some(Finish::Color(CardData {
            title: if self.vi {
                "Đã chép mã màu".into()
            } else {
                "Colour copied".into()
            },
            text: format!("{hex}\nrgb({r}, {g}, {b})"),
            at: (x + self.shot.x, y + self.shot.y),
            swatch: Some((r, g, b)),
            pin: None,
            table: None,
            url: false,
            translate: false,
            remember: false,
        }))
    }

    fn key(&mut self, vk: u16) -> Option<Finish> {
        if vk == VK_ESCAPE.0 {
            return Some(Finish::Cancel);
        }
        if self.mode != Mode::Pick {
            return None;
        }
        if vk == VK_RETURN.0 {
            return self.pick_color(self.cur.0, self.cur.1);
        }
        let step = if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 {
            10
        } else {
            1
        };
        let (dx, dy) = match vk {
            v if v == VK_LEFT.0 => (-step, 0),
            v if v == VK_RIGHT.0 => (step, 0),
            v if v == VK_UP.0 => (0, -step),
            v if v == VK_DOWN.0 => (0, step),
            _ => return None,
        };
        unsafe {
            let _ = SetCursorPos(self.cur.0 + dx + self.shot.x, self.cur.1 + dy + self.shot.y);
        }
        None
    }
}

fn lparam_xy(l: LPARAM) -> (i32, i32) {
    (
        (l.0 & 0xffff) as u16 as i16 as i32,
        ((l.0 >> 16) & 0xffff) as u16 as i16 as i32,
    )
}

fn finish(f: Finish) {
    // `closing` chặn gọi lồng (DestroyWindow gửi WM_ACTIVATE → lại vào đây).
    let info = with_ov(|o| {
        if o.closing {
            None
        } else {
            o.closing = true;
            Some((o.hwnd, o.vi))
        }
    });
    let Some(Some((hwnd, vi))) = info else {
        return;
    };
    let main = actions::main_hwnd();
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    match f {
        Finish::Cancel => {}
        Finish::Lens(img, _, origin) if PIN_ONLY.with(|c| c.get()) => {
            crate::pin::show(&img, origin);
        }
        Finish::Lens(img, at, origin) => actions::spawn_lens(main, img, at, origin, vi),
        Finish::Color(data) => card::show(data, vi),
    }
    PIN_ONLY.with(|c| c.set(false));
    crate::schedule_idle_trim();
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            // Vẽ vào bộ đệm rồi dán một lần: không nháy, mép cong mịn.
            let r = ps.rcPaint;
            with_ov(|o| {
                let Some(b) = crate::capture::Dib::new(r.right - r.left, r.bottom - r.top) else {
                    return;
                };
                let _ = SetViewportOrgEx(b.dc(), -r.left, -r.top, None);
                o.paint(b.dc(), r);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let _ = BitBlt(dc, r.left, r.top, w, h, b.dc(), r.left, r.top, SRCCOPY);
            });
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => return LRESULT(0),
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(None, IDC_CROSS).unwrap_or_default());
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            with_ov(|o| o.mouse_move(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            with_ov(|o| o.mouse_down(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            if let Some(f) = with_ov(|o| o.mouse_up(x, y)).flatten() {
                finish(f);
            }
            return LRESULT(0);
        }
        // Đóng ở nút nhả (không phải lúc nhấn) để cửa sổ bên dưới không nhận chuột phải lẻ.
        WM_RBUTTONUP => {
            finish(Finish::Cancel);
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if let Some(f) = with_ov(|o| o.key(wparam.0 as u16)).flatten() {
                finish(f);
            }
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                // Người dùng Alt+Tab sang app khác → hủy.
                if with_ov(|o| o.activated && o.press.is_none()).unwrap_or(false) {
                    finish(Finish::Cancel);
                }
            } else {
                with_ov(|o| o.activated = true);
            }
        }
        WM_DESTROY => {
            let ov = OV.with(|c| c.try_borrow_mut().ok().and_then(|mut o| o.take()));
            drop(ov);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Mở overlay. Phải gọi trên thread chính (thread có vòng lặp message).
pub fn start(mode: Mode, vi: bool) -> Result<(), String> {
    if is_open() {
        return Ok(());
    }
    theme::sync_dark();
    let shot = Screenshot::capture().ok_or("Không chụp được màn hình")?;
    let dim = match mode {
        Mode::Lens => shot.dib.dimmed(0.45, (0x22, 0x27, 0x2e)),
        Mode::Pick => None,
    };
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    let mon = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) };
    let (mut dx, mut dy) = (96u32, 96u32);
    unsafe {
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
    }
    let k = dx.max(96) as f32 / 96.0;
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mr = if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        mi.rcMonitor
    } else {
        gdi::rect(shot.x, shot.y, shot.x + shot.dib.w, shot.y + shot.dib.h)
    };
    let monitor = gdi::rect(
        mr.left - shot.x,
        mr.top - shot.y,
        mr.right - shot.x,
        mr.bottom - shot.y,
    );
    let hint_w = (470.0 * k) as i32;
    let hint_h = (32.0 * k) as i32;
    let hx = (monitor.left + monitor.right) / 2 - hint_w / 2;
    let hy = monitor.top + (24.0 * k) as i32;
    let hint = gdi::rect(hx, hy, hx + hint_w, hy + hint_h);

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = w!("PieWheelSnapLens");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc); // lần 2 trở đi trả 0 (đã đăng ký) — bỏ qua
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("PieWheel SnapLens"),
            WS_POPUP,
            shot.x,
            shot.y,
            shot.dib.w,
            shot.dib.h,
            None,
            None,
            hinst,
            None,
        )
        .map_err(|e| format!("CreateWindowExW: {e}"))?
    };
    let font = gdi::font((13.0 * k) as i32, false);
    let font_bold = gdi::font((14.0 * k) as i32, true);
    let cur = (p.x - shot.x, p.y - shot.y);
    OV.with(|c| {
        *c.borrow_mut() = Some(Overlay {
            hwnd,
            mode,
            vi,
            shot,
            dim,
            k,
            font,
            font_bold,
            hint,
            monitor,
            cur,
            press: None,
            sel: None,
            ruler: None,
            ruler_copied: false,
            closing: false,
            activated: false,
        })
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        // Input giả của chính app → Windows cho phép đưa overlay lên foreground (nhận phím Esc).
        hook::send_mask_key();
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(hex_of(83, 155, 245), "#539BF5");
        assert_eq!(ruler_label((10, 10), (40, 50)), "30 × 40 px (50 px)");
        assert_eq!(ruler_label((40, 50), (10, 10)), "30 × 40 px (50 px)");
    }

    /// Vẽ hai lớp phủ và thẻ ra ảnh để xem: `OV_SHOTS=<thư mục> cargo test ov_shots -- --ignored`.
    #[test]
    #[ignore]
    fn ov_shots() {
        let dir = std::path::PathBuf::from(std::env::var("OV_SHOTS").unwrap());
        crate::pie::register_gdi_fonts();
        theme::sync_dark();
        let (w, h) = (900, 560);
        let make = |mode| {
            let dib = crate::capture::Dib::new(w, h).unwrap();
            gdi::fill(dib.dc(), gdi::rect(0, 0, w, h), Rgba::hex(0xf4f1ea, 1.0));
            for i in 0..9 {
                let y = 90 + i * 48;
                let c = [0x3d5a80, 0xd1495b, 0x2a9d8f][i as usize % 3];
                gdi::fill(
                    dib.dc(),
                    gdi::rect(60, y, 60 + 90 * (i % 5 + 2), y + 20),
                    Rgba::hex(c, 1.0),
                );
            }
            let dim = dib.dimmed(0.45, (0x22, 0x27, 0x2e));
            Overlay {
                hwnd: HWND::default(),
                mode,
                vi: true,
                shot: Screenshot { x: 0, y: 0, dib },
                dim: if mode == Mode::Lens { dim } else { None },
                k: 1.25,
                font: gdi::font(16, false),
                font_bold: gdi::font(17, true),
                hint: gdi::rect(156, 30, 744, 70),
                monitor: gdi::rect(0, 0, w, h),
                cur: (560, 240),
                press: None,
                sel: Some(gdi::rect(200, 130, 520, 330)),
                ruler: Some(((120, 200), (380, 420))),
                ruler_copied: true,
                closing: false,
                activated: false,
            }
        };
        for (mode, name) in [(Mode::Lens, "lens.bmp"), (Mode::Pick, "pick.bmp")] {
            let o = make(mode);
            let out = crate::capture::Dib::new(w, h).unwrap();
            o.paint(out.dc(), gdi::rect(0, 0, w, h));
            crate::pie::shots::save(&out, &dir.join(name));
        }
    }

    #[test]
    fn rect_is_normalized() {
        assert_eq!(norm_rect((9, 2), (3, 7)), gdi::rect(3, 2, 9, 7));
    }
}
