//! Cửa sổ cài đặt của PieWheel (GDI, riêng cái bánh vẽ bằng Direct2D trong `pie`).
//! Trang *Chung*: thông tin nộp bài, cách mở bánh, ngôn ngữ, khởi động cùng Windows, màu men.
//! Trang *Thực đơn* (profile trong mã nguồn): thêm / xóa / sắp xếp, ứng dụng nào dùng thực đơn
//! nào, món riêng gõ tay hoặc lấy từ thư viện có sẵn, đánh dấu Thay = món chiếm cả miếng bánh,
//! nhập / xuất `.json`.
//! Trang *Đã nộp*: các lần nộp bài gần nhất, bấm để mở Explorer chọn sẵn file.
//! Trang *Xếp bánh*: kéo các miếng để đổi chỗ, xem miếng nào làm gì và đã dùng bao nhiêu lần.
//! Dùng được hoàn toàn bằng bàn phím: Tab / Shift+Tab, Space / Enter, mũi tên, Ctrl+Tab.
//! Chỉ tồn tại khi đang mở → không tốn RAM lúc rảnh.

use crate::capture::Dib;
use crate::config::{self, AppConfig};
use crate::geometry::Slot;
use crate::presets::{self, CATS, PRESETS};
use crate::profiles::{self, CustomAction, Profile};
use crate::spring::Spring;
use crate::submit::SubmitMode;
use crate::theme::{self, Rgba};
use crate::{actions, autostart, gdi, hook, pie, subs, usage};
use std::cell::RefCell;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, ScreenToClient, SetBkColor, SetTextColor, DRAW_TEXT_FORMAT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    HBRUSH, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetDlgCtrlID,
    GetWindowTextLengthW, GetWindowTextW, IsChild, IsDialogMessageW, KillTimer, LoadCursorW,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowTextW, ShowWindow,
    HMENU, HTCAPTION, HTCLIENT, ICON_BIG, ICON_SMALL, IDC_ARROW, MSG, SW_HIDE, SW_SHOW,
    SW_SHOWNORMAL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CAPTURECHANGED, WM_COMMAND, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_SETFONT, WM_SETICON, WM_TIMER, WNDCLASSEXW, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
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
const ID_RVALUE: usize = 230;
const ID_SEARCH: usize = 301;
/// Số hàng hành động sửa được mỗi profile (hàng thừa trong config vẫn giữ nguyên).
const ROWS: usize = 7;
/// Số dòng profile nhìn thấy (cuộn chuột / mũi tên để xem thêm).
const LIST_ROWS: usize = 8;
/// Tối đa số profile.
const MAX_PROFILES: usize = 30;
/// Số dòng thấy được trong thư viện.
const LIB_ROWS: usize = 10;
/// Số dòng lịch sử nộp bài hiện cùng lúc.
const HIST_ROWS: usize = 9;

// ID ô nhập không được trùng nhau (kiểm lúc biên dịch).
const _: () = assert!(ID_RLABEL + ROWS <= ID_RVALUE && ID_RVALUE + ROWS <= ID_SEARCH);

/// Kích thước khung (DIP).
const W: f32 = 720.0;
const CONTENT_TOP: f32 = 110.0;
const H: f32 = CONTENT_TOP + 444.0;
const PAD: f32 = 24.0;
const NAVY: Rgba = Rgba::hex(0x0d1730, 1.0);
/// Chữ một dòng, giữa theo chiều dọc, dài quá thì cắt bằng dấu "…".
const ONE_LINE: DRAW_TEXT_FORMAT =
    DRAW_TEXT_FORMAT(DT_SINGLELINE.0 | DT_NOPREFIX.0 | DT_VCENTER.0 | DT_END_ELLIPSIS.0);
/// Nhịp vẽ khi miếng bánh đang nhô ra / thụt vào. Dừng hẳn khi mọi thứ đã yên.
const TIMER_LIFT: usize = 1;
const LIFT_MS: u32 = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tog {
    Caps,
    AltRight,
    AltQ,
    Fullscreen,
    Autostart,
    Island,
    Updates,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Wheel,
    General,
    Profiles,
    /// Thư viện hành động cho hàng đang chọn.
    Library,
    /// Lịch sử nộp bài (đọc từ `submissions_log.json`).
    History,
}

const TABS: [Page; 4] = [Page::General, Page::Profiles, Page::History, Page::Wheel];

/// Mục bấm được (chuột hoặc bàn phím). Chỉ số danh sách là chỉ số tuyệt đối.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Sector(usize),
    WheelReset,
    /// Xóa số lần đã chọn từng miếng.
    UsageClear,
    Flick,
    Toggle(Tog),
    Mode(SubmitMode),
    Lang(bool),
    /// 0 = Tự động theo Island, 1..=8 = `theme::ACCENT_PALETTE[i - 1]`.
    Accent(usize),
    Save,
    Cancel,
    OpenJson,
    Close,
    Tab(Page),
    ProfSel(usize),
    ProfAdd,
    ProfDel,
    ProfUp,
    ProfDown,
    ProfDefault,
    RowSlot(usize),
    RowKind(usize),
    /// ★ = hàng này thay cánh chính (không chỉ là chip vòng phụ).
    RowMain(usize),
    RowPick(usize),
    Import,
    Export,
    /// 0 = tất cả, `j` = nhóm `CATS[j - 1]`.
    LibCat(usize),
    /// Chỉ số trong `lib_items`.
    LibEntry(usize),
    LibBack,
    /// Dòng lịch sử nộp bài (chỉ số tuyệt đối, 0 = mới nhất).
    HistRow(usize),
    /// Mở file `submissions_log.json`.
    HistLog,
}

/// Điểm dừng khi bấm Tab: ô nhập thật hoặc mục tự vẽ.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    Edit(HWND),
    It(Item),
}

fn slot_position(order: &[usize; 8], name: &str) -> Option<usize> {
    let index = profiles::slot_of(name)?.index();
    order.iter().position(|&i| i == index)
}

fn next_profile_slot(order: &[usize; 8], current: &str) -> &'static str {
    let next = slot_position(order, current).map_or(0, |i| (i + 1) % order.len());
    profiles::SLOTS[order[next]]
}

fn kind_label(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(vi, "Phím", "Keys"),
        "url" => "Web",
        "open" => tr(vi, "Mở", "Open"),
        "run" => tr(vi, "Chạy", "Run"),
        _ => "?",
    }
}

/// Gợi ý cách nhập giá trị theo loại (hiện ở chân trang khi ô giá trị đang được gõ).
fn kind_hint(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(
            vi,
            "Ví dụ Ctrl+Shift+T, Win+V",
            "Like Ctrl+Shift+T or Win+V",
        ),
        "url" => tr(vi, "Ví dụ github.com", "Like github.com"),
        "open" => tr(
            vi,
            "File, thư mục, hoặc shell:Downloads",
            "A file, a folder, or shell:Downloads",
        ),
        _ => tr(
            vi,
            "Lệnh cần chạy. {text} là chữ đang chọn, {file} là file",
            "Command. {text} is the selected text, {file} the file",
        ),
    }
}

/// Gợi ý khi rê chuột / di chuyển bàn phím vào mục.
fn item_hint(it: Item, vi: bool) -> Option<&'static str> {
    Some(match it {
        Item::RowPick(_) => tr(vi, "Lấy từ các món có sẵn", "Pick a ready-made one"),
        Item::RowSlot(_) => tr(
            vi,
            "Bấm để chuyển sang miếng kế tiếp",
            "Click for the next slice",
        ),
        Item::RowKind(_) => tr(vi, "Bấm để đổi kiểu", "Click to change the kind"),
        Item::RowMain(_) => tr(
            vi,
            "Đánh dấu để món này chiếm cả miếng bánh",
            "Tick to give this item the whole slice",
        ),
        Item::ProfUp | Item::ProfDown => tr(vi, "Đổi thứ tự thực đơn", "Reorder the menus"),
        Item::ProfDefault => tr(
            vi,
            "Dùng khi ứng dụng không có thực đơn riêng",
            "Used in apps without a menu of their own",
        ),
        Item::Import => tr(
            vi,
            "Lấy thực đơn từ file .json",
            "Load menus from a .json file",
        ),
        Item::Export => tr(
            vi,
            "Lưu thực đơn ra file .json",
            "Save the menus to a .json file",
        ),
        Item::ProfSel(_) => tr(vi, "Mũi tên lên xuống để chọn", "Arrow keys to choose"),
        Item::LibCat(_) => tr(vi, "Mũi tên lên xuống để đổi nhóm", "Arrow keys to change"),
        Item::LibEntry(_) => tr(vi, "Enter để thêm món này", "Press Enter to add it"),
        Item::HistRow(_) => tr(
            vi,
            "Bấm để mở thư mục chứa file này",
            "Click to show this file in its folder",
        ),
        Item::Mode(SubmitMode::Rename) => tr(
            vi,
            "Đổi tên ngay, bản nộp trước cất vào _DaNop",
            "Renames it, the earlier version goes to _DaNop",
        ),
        Item::Mode(SubmitMode::Copy) => tr(
            vi,
            "File gốc giữ nguyên, bản nộp nằm trong NopBai",
            "Keeps the original, the copy goes to NopBai",
        ),
        Item::Accent(0) => tr(vi, "Theo màu của Dynamic Island", "Follows Dynamic Island"),
        Item::Accent(i) => {
            let (v, e) = DISH_NAMES[i - 1];
            tr(vi, v, e)
        }
        Item::Toggle(Tog::Updates) => tr(
            vi,
            "Mỗi ngày hỏi GitHub một lần, chỉ lấy bản chính thức",
            "Asks GitHub once a day, official builds only",
        ),
        Item::Toggle(Tog::Fullscreen) => tr(
            vi,
            "Để không mở nhầm lúc chơi game, xem phim",
            "So it stays out of games and films",
        ),
        Item::Toggle(Tog::Caps) => tr(
            vi,
            "Bấm nhanh CapsLock vẫn bật tắt chữ hoa như thường",
            "A quick tap still toggles capitals",
        ),
        Item::Flick => tr(
            vi,
            "Bấm chuột phải bình thường vẫn ra menu như cũ",
            "A plain right click still opens its menu",
        ),
        Item::UsageClear => tr(
            vi,
            "Số lần chỉ lưu trên máy này",
            "Counts are kept on this PC only",
        ),
        _ => return None,
    })
}

/// Tên màu men, cùng thứ tự `theme::ACCENT_PALETTE`.
const DISH_NAMES: [(&str, &str); 8] = [
    ("Xanh cô ban", "Cobalt"),
    ("Xanh da trời", "Sky blue"),
    ("Tím", "Purple"),
    ("Hồng", "Pink"),
    ("Xanh lá", "Green"),
    ("Cam đất", "Burnt orange"),
    ("Vàng mật", "Honey"),
    ("Xám bạc", "Grey"),
];

/// Mỗi miếng bánh làm gì, nói ngắn gọn.
fn slice_about(slot: Slot, vi: bool) -> &'static str {
    match slot {
        Slot::Pin => tr(
            vi,
            "Giữ cửa sổ này luôn nằm trên các cửa sổ khác. Chọn lần nữa để bỏ ghim. Lăn chuột trên miếng này để chỉnh độ mờ.",
            "Keeps this window above the others. Choose again to let it go. Scroll on the slice to make the window see-through.",
        ),
        Slot::SnapLens => tr(
            vi,
            "Khoanh một vùng trên màn hình để lấy chữ trong ảnh, đọc mã QR hoặc lấy lại bảng.",
            "Draw a box on the screen to copy the text in it, read a QR code or lift a table.",
        ),
        Slot::SnapRight => tr(
            vi,
            "Đặt cửa sổ này vào nửa phải màn hình.",
            "Puts this window on the right half of the screen.",
        ),
        Slot::SnapLeft => tr(
            vi,
            "Đặt cửa sổ này vào nửa trái màn hình.",
            "Puts this window on the left half of the screen.",
        ),
        Slot::Smart => tr(
            vi,
            "Đổi theo nơi bạn đang đứng: trong thư mục thì nộp bài, trong trình duyệt thì chép link, trong VS Code thì sắp lại code, nơi khác thì mở kính lúp lấy màu.",
            "Changes with where you are: hands in files in a folder, copies the link in a browser, tidies code in VS Code, opens the colour magnifier elsewhere.",
        ),
        Slot::Island => tr(
            vi,
            "Tìm tài liệu trong máy bằng Dynamic Island.",
            "Searches your documents through Dynamic Island.",
        ),
        Slot::History => tr(
            vi,
            "Xem lại những lần lấy chữ gần đây và các bài đã nộp.",
            "Looks back at recent text grabs and files you handed in.",
        ),
        Slot::TextTools => tr(
            vi,
            "Sửa chữ vừa chép: bỏ định dạng, đổi hoa thường, bỏ dấu. Lăn chuột trên miếng này để đổi kiểu.",
            "Fixes the text you just copied: plain text, letter case, no accents. Scroll on the slice to switch.",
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
            name: "Menu 1".into(),
            ..Default::default()
        });
    }
    for p in &mut v {
        if p.document_search.is_none() && p.has_document_search() {
            p.document_search = Some(true);
        }
        while p.actions.len() < ROWS {
            p.actions.push(blank_action());
        }
    }
    v
}

/// Vị trí của màu trong hàng chấm màu (0 = Tự động / màu lạ).
fn accent_index(hex: &str) -> usize {
    theme::parse_hex(hex)
        .and_then(|c| theme::ACCENT_PALETTE.iter().position(|&p| p == c))
        .map_or(0, |i| i + 1)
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
            "Không mở khi xem toàn màn hình",
            "Stay closed in full screen",
        ),
        Tog::Autostart => tr(vi, "Mở cùng Windows", "Start with Windows"),
        Tog::Island => tr(
            vi,
            "Báo tin qua Dynamic Island",
            "Messages on Dynamic Island",
        ),
        Tog::Updates => tr(vi, "Tự cập nhật", "Update by itself"),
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
    accent_label: RECT,
    accents: [RECT; 9],
    open_json: RECT,
    cancel: RECT,
    save: RECT,
    status: RECT,
    // Thanh tab dưới tiêu đề.
    tabs: [RECT; 4],
    /// Tâm bánh (pixel) và số pixel mỗi DIP của bánh.
    pie: (f32, f32, f32),
    about_title: RECT,
    about: RECT,
    usage_clear: RECT,
    flick: RECT,
    // Tab Profiles.
    prof_rows: [RECT; LIST_ROWS],
    prof_add: RECT,
    prof_del: RECT,
    prof_up: RECT,
    prof_down: RECT,
    prof_default: RECT,
    pname_label: RECT,
    pname: RECT,
    papps_label: RECT,
    papps: RECT,
    papps_hint: RECT,
    row_head: [RECT; 5],
    row_label: [RECT; ROWS],
    row_slot: [RECT; ROWS],
    row_kind: [RECT; ROWS],
    row_value: [RECT; ROWS],
    row_main: [RECT; ROWS],
    row_pick: [RECT; ROWS],
    import: RECT,
    export: RECT,
    // Thư viện.
    search_label: RECT,
    search: RECT,
    lib_cats: [RECT; CATS.len() + 1],
    lib_items: [RECT; LIB_ROWS],
    lib_back: RECT,
    // Lịch sử nộp bài.
    hist_rows: [RECT; HIST_ROWS],
}

fn layout(k: f32) -> Layout {
    let p = |v: f32| (v * k).round() as i32;
    let rect = |l: f32, t: f32, w: f32, h: f32| gdi::rect(p(l), p(t), p(l + w), p(t + h));
    let body = CONTENT_TOP - 62.0;
    let r = |l, t: f32, w, h| rect(l, t + body, w, h);
    let tab_w = (W - PAD * 2.0) / TABS.len() as f32;
    let col = W / 2.0 - PAD - 18.0;
    let (lx, rx) = (PAD, W - PAD - col);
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
    for (i, t) in [Tog::Autostart, Tog::Island, Tog::Updates]
        .iter()
        .enumerate()
    {
        toggles.push((*t, r(rx, 316.0 + i as f32 * 36.0, col, 34.0)));
    }
    let seg_w = 168.0;
    let footer = H - body - PAD - 34.0;
    // Tab Profiles: danh sách bên trái (rộng 156), chi tiết bên phải (x 196 → W - PAD).
    let (lw, dx) = (156.0, 196.0);
    let (fx, fw) = (dx + 80.0, W - PAD - dx - 80.0);
    let row_y = |i: usize| 182.0 + i as f32 * 34.0;
    let cols = [
        (dx, 118.0),
        (dx + 122.0, 52.0),
        (dx + 178.0, 50.0),
        (dx + 232.0, W - PAD - dx - 232.0 - 68.0),
        (W - PAD - 62.0, 26.0),
        (W - PAD - 32.0, 32.0),
    ];
    let cell = |c: usize, y: f32, h: f32| r(cols[c].0, y, cols[c].1, h);
    let half = lw / 2.0 - 2.0;
    // Thư viện: nhóm bên trái (rộng 132), danh sách bên phải.
    let (cx, cw) = (dx, 132.0);
    let (ix, iw) = (dx + cw + 8.0, W - PAD - dx - cw - 8.0);
    Layout {
        title: rect(PAD + 40.0, 8.0, 250.0, 36.0),
        close: rect(W - 16.0 - 34.0, 9.0, 34.0, 34.0),
        sections: [
            (r(lx, 62.0, col, 20.0), "Nộp bài", "Handing in work"),
            (r(rx, 62.0, col, 20.0), "Mở bánh bằng", "Open the pie with"),
            (r(rx, 240.0, col, 20.0), "Cửa sổ và máy", "On this PC"),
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
        accent_label: r(lx, 382.0, col, 18.0),
        accents: std::array::from_fn(|i| r(lx + i as f32 * (col - 26.0) / 8.0, 402.0, 26.0, 26.0)),
        open_json: r(PAD, footer, 150.0, 34.0),
        cancel: r(W - PAD - 96.0 * 2.0 - 10.0, footer, 96.0, 34.0),
        save: r(W - PAD - 96.0, footer, 96.0, 34.0),
        status: r(
            PAD + 160.0,
            footer,
            W - PAD * 2.0 - 160.0 - 96.0 * 2.0 - 20.0,
            34.0,
        ),
        tabs: std::array::from_fn(|i| rect(PAD + i as f32 * tab_w, 52.0, tab_w, 40.0)),
        pie: (198.0 * k, 292.0 * k, k),
        about_title: rect(396.0, 118.0, W - PAD - 396.0, 30.0),
        about: rect(396.0, 156.0, W - PAD - 396.0, 214.0),
        usage_clear: rect(396.0, 376.0, 180.0, 28.0),
        flick: rect(388.0, 420.0, W - PAD - 388.0, 34.0),
        prof_rows: std::array::from_fn(|i| r(PAD, 62.0 + i as f32 * 32.0, lw, 30.0)),
        prof_add: r(PAD, 322.0, half, 30.0),
        prof_del: r(PAD + lw / 2.0 + 2.0, 322.0, half, 30.0),
        prof_up: r(PAD, 358.0, half, 30.0),
        prof_down: r(PAD + lw / 2.0 + 2.0, 358.0, half, 30.0),
        prof_default: r(PAD, 394.0, lw, 30.0),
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
        row_main: std::array::from_fn(|i| cell(4, row_y(i), 30.0)),
        row_pick: std::array::from_fn(|i| cell(5, row_y(i), 30.0)),
        import: r(PAD, footer, 72.0, 34.0),
        export: r(PAD + 76.0, footer, 72.0, 34.0),
        search_label: r(dx, 62.0, 50.0, 34.0),
        search: r(dx + 54.0, 62.0, W - PAD - dx - 54.0, 34.0),
        lib_cats: std::array::from_fn(|j| r(cx, 104.0 + j as f32 * 27.0, cw, 25.0)),
        lib_items: std::array::from_fn(|i| r(ix, 104.0 + i as f32 * 30.0, iw, 28.0)),
        lib_back: r(PAD, footer, 150.0, 34.0),
        hist_rows: std::array::from_fn(|i| {
            r(PAD, 62.0 + i as f32 * 40.0, W - PAD * 2.0 - 8.0, 38.0)
        }),
    }
}

impl Layout {
    /// `list_top` / `lib_top` = dòng đầu đang hiện của danh sách profile / thư viện.
    #[allow(clippy::too_many_arguments)]
    fn hit(
        &self,
        page: Page,
        x: i32,
        y: i32,
        list_top: usize,
        lib_top: usize,
        hist_top: usize,
    ) -> Option<Item> {
        let c = |r: &RECT| gdi::contains(r, x, y);
        let at = |rs: &[RECT]| rs.iter().position(&c);
        if c(&self.close) {
            return Some(Item::Close);
        }
        if let Some(i) = at(&self.tabs) {
            return Some(Item::Tab(TABS[i]));
        }
        if c(&self.save) {
            return Some(Item::Save);
        }
        if c(&self.cancel) {
            return Some(Item::Cancel);
        }
        match page {
            Page::Wheel => {
                if c(&self.open_json) {
                    Some(Item::WheelReset)
                } else if c(&self.flick) {
                    Some(Item::Flick)
                } else if c(&self.usage_clear) {
                    Some(Item::UsageClear)
                } else {
                    let (cx, cy, k) = self.pie;
                    pie::position_at((x as f32 - cx) / k, (y as f32 - cy) / k).map(Item::Sector)
                }
            }
            Page::History => {
                if c(&self.open_json) {
                    Some(Item::HistLog)
                } else {
                    at(&self.hist_rows).map(|i| Item::HistRow(hist_top + i))
                }
            }
            Page::Library => {
                if c(&self.lib_back) {
                    Some(Item::LibBack)
                } else if let Some(j) = at(&self.lib_cats) {
                    Some(Item::LibCat(j))
                } else {
                    at(&self.lib_items).map(|i| Item::LibEntry(lib_top + i))
                }
            }
            Page::Profiles => {
                if c(&self.import) {
                    Some(Item::Import)
                } else if c(&self.export) {
                    Some(Item::Export)
                } else if let Some(i) = at(&self.prof_rows) {
                    Some(Item::ProfSel(list_top + i))
                } else if c(&self.prof_add) {
                    Some(Item::ProfAdd)
                } else if c(&self.prof_del) {
                    Some(Item::ProfDel)
                } else if c(&self.prof_up) {
                    Some(Item::ProfUp)
                } else if c(&self.prof_down) {
                    Some(Item::ProfDown)
                } else if c(&self.prof_default) {
                    Some(Item::ProfDefault)
                } else if let Some(i) = at(&self.row_slot) {
                    Some(Item::RowSlot(i))
                } else if let Some(i) = at(&self.row_kind) {
                    Some(Item::RowKind(i))
                } else if let Some(i) = at(&self.row_main) {
                    Some(Item::RowMain(i))
                } else {
                    at(&self.row_pick).map(Item::RowPick)
                }
            }
            Page::General => {
                if c(&self.open_json) {
                    Some(Item::OpenJson)
                } else if c(&self.modes[0]) {
                    Some(Item::Mode(SubmitMode::Rename))
                } else if c(&self.modes[1]) {
                    Some(Item::Mode(SubmitMode::Copy))
                } else if c(&self.langs[0]) {
                    Some(Item::Lang(true))
                } else if c(&self.langs[1]) {
                    Some(Item::Lang(false))
                } else if let Some(i) = at(&self.accents) {
                    Some(Item::Accent(i))
                } else {
                    self.toggles
                        .iter()
                        .find(|(_, r)| c(r))
                        .map(|(t, _)| Item::Toggle(*t))
                }
            }
        }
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
    /// Tiêu đề nhỏ trong trang và chữ trên tab.
    font_head: HFONT,
    font_tab: HFONT,
    font_icon: HFONT,
    /// Dấu nhỏ trong ô đánh dấu, nút kính lúp.
    font_mark: HFONT,
    /// Icon bánh ở thanh tiêu đề và ở trang trống: (cạnh, điểm ảnh 0xAARRGGBB).
    logo: (u32, Vec<u32>),
    logo_big: (u32, Vec<u32>),
    /// Bộ vẽ bánh, tạo khi mở trang Xếp bánh.
    art: Option<pie::DcArt>,
    /// Mức nhô ra của từng miếng (theo `Slot::ALL`).
    lift: [Spring; 8],
    /// Đang kéo miếng bánh: lệch bao nhiêu DIP so với chỗ cũ, và điểm bắt đầu kéo (pixel).
    carry: Option<(f32, f32)>,
    grab: (i32, i32),
    calm: bool,
    usage: usage::Usage,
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
                self.font_head,
                self.font_tab,
                self.font_icon,
                self.font_mark,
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

/// Dời `top` để `i` nằm trong `rows` dòng đang thấy.
fn scroll_into_view(top: usize, i: usize, rows: usize) -> usize {
    if i < top {
        i
    } else if i >= top + rows {
        i + 1 - rows
    } else {
        top
    }
}

impl Studio {
    fn vi(&self) -> bool {
        self.cfg.is_vi()
    }

    /// Mục có đang hiện để bấm không (bảng thực đơn chỉ hiện các hàng cần dùng).
    fn reachable(&self, it: Item) -> bool {
        match it {
            Item::RowSlot(i) | Item::RowKind(i) | Item::RowMain(i) | Item::RowPick(i) => {
                i < self.shown_rows()
            }
            Item::UsageClear => self.usage.total() > 0,
            _ => true,
        }
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    /// Đẩy các miếng bánh về đúng mức nhô ra. Chạy theo nhịp timer tới khi mọi thứ đứng yên.
    fn lift_to_focus(&mut self) {
        if self.page != Page::Wheel {
            return;
        }
        let up = self
            .focus_slice()
            .filter(|p| self.dragging_sector() != Some(*p))
            .map(|p| self.cfg.wheel_order[p]);
        for (i, l) in self.lift.iter_mut().enumerate() {
            l.target = if up == Some(i) { 1.0 } else { 0.0 };
            if self.calm {
                l.snap_to(l.target);
            }
        }
        if self.lift.iter().any(|l| !l.is_settled()) {
            unsafe {
                SetTimer(self.hwnd, TIMER_LIFT, LIFT_MS, None);
            }
        }
    }

    fn lift_tick(&mut self) {
        for l in &mut self.lift {
            l.step(LIFT_MS as f32 / 1000.0);
        }
        if self.lift.iter().all(|l| l.is_settled()) {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_LIFT);
            }
        }
        self.invalidate();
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
        self.logo = logo(self.logo.0);
        self.logo_big = logo(self.logo_big.0);
        let name = item_hint(Item::Accent(i), vi).unwrap_or_default();
        self.status = if vi {
            format!("{name}. Bấm Lưu để giữ màu này.")
        } else {
            format!("{name}. Press Save to keep it.")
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
            tr(
                vi,
                "Tên ngắn thôi, tối đa 14 chữ",
                "Keep it short, 14 letters at most",
            )
        } else if id == ID_SEARCH {
            tr(
                vi,
                "Gõ không dấu cũng được, ví dụ khoa may",
                "Like lock, wifi or ctrl+t",
            )
        } else {
            ""
        }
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
        self.sync_rows();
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
            name: format!(
                "{} {}",
                tr(self.vi(), "Thực đơn", "Menu"),
                self.prof.len() + 1
            ),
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
        self.carry = None;
        if matches!(self.pressed.take(), Some(Item::Sector(_))) {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        self.lift_to_focus();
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
        }
        self.page = page;
        if page == Page::Wheel {
            self.enter_wheel();
        }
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
            for e in [self.pname, self.papps] {
                let _ = ShowWindow(e, cmd(page == Page::Profiles));
            }
            self.sync_rows();
            let _ = ShowWindow(self.search, cmd(page == Page::Library));
            let _ = SetFocus(self.hwnd);
        }
    }

    fn enter_wheel(&mut self) {
        self.usage = usage::Usage::load_from(&usage::path());
        for l in &mut self.lift {
            l.snap_to(0.0);
        }
        if self.art.is_none() {
            match pie::DcArt::new() {
                Ok(a) => self.art = Some(a),
                Err(e) => crate::log_line(&format!("Trang Xếp bánh: {e}")),
            }
        }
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
            "Gõ để tìm, mũi tên để chọn, Enter để thêm"
        } else {
            "Type to search, arrows to move, Enter to add"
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
        self.status = if vi {
            format!("Đã thêm {}", PRESETS[pi].label(vi))
        } else {
            format!("Added {}", PRESETS[pi].label(vi))
        };
        self.status_ok = true;
        self.focus_edit(self.rlabel[row]);
    }

    // ── Bàn phím ──

    fn focus_edit(&mut self, h: HWND) {
        unsafe {
            let _ = SetFocus(h);
            SendMessageW(h, EM_SETSEL, WPARAM(0), LPARAM(-1));
            let id = GetDlgCtrlID(h) as usize;
            // EN_SETFOCUS phát sinh lúc đang mượn STUDIO bị bỏ qua → tự cập nhật.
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
        self.lift_to_focus();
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
                if self.usage.total() > 0 {
                    v.push(Stop::It(UsageClear));
                }
                v.push(Stop::It(Flick));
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
            Page::Profiles => {
                v.push(Stop::It(ProfSel(self.sel)));
                for it in [ProfAdd, ProfDel, ProfUp, ProfDown, ProfDefault] {
                    v.push(Stop::It(it));
                }
                v.push(Stop::Edit(self.pname));
                v.push(Stop::Edit(self.papps));
                for i in 0..self.shown_rows() {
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

    /// Dùng cửa sổ nhận phím vì focus có thể đã đổi khi xử lý Tab.
    fn current_stop(&self, from: HWND, stops: &[Stop]) -> Option<usize> {
        stops.iter().position(|s| match s {
            Stop::Edit(h) => *h == from,
            // Mục danh sách: chỉ số có thể đã đổi → so theo loại.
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
        // Ctrl+Tab: đổi tab Chung → Profiles → Lịch sử → Bố cục (Ctrl+Shift+Tab: ngược lại).
        if vk == VK_TAB && ctrl {
            let cur = TABS.iter().position(|p| *p == self.page).unwrap_or(1);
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
            return KeyAct::Close;
        }
        // Ô tìm kiếm: ↑↓ / PgUp PgDn chọn, Enter gắn.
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
        // Các phím còn lại chỉ áp dụng khi focus ở mục tự vẽ.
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

    /// Lăn chuột: danh sách profile / thư viện cuộn, cột nhóm đổi nhóm.
    fn wheel(&mut self, x: i32, y: i32, delta: i16) {
        let step: isize = if delta > 0 { -1 } else { 1 };
        let inside = |rs: &[RECT]| rs.iter().any(|r| gdi::contains(r, x, y));
        match self.page {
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
            Some(n) if vi => format!("Bài nộp sẽ tên là {n}.pdf"),
            Some(n) => format!("Your file becomes {n}.pdf"),
            None => tr(
                vi,
                "Nhập mã số để xem thử tên file",
                "Add your ID to preview the name",
            )
            .to_string(),
        }
    }

    // ── Vẽ ──

    fn down(&self, it: Item) -> bool {
        self.pressed == Some(it)
    }

    fn segment<const N: usize>(
        &self,
        dc: HDC,
        rects: &[RECT; N],
        labels: [&str; N],
        selected: usize,
        hot: [bool; N],
    ) {
        let outer = gdi::union(rects[0], rects[N - 1]);
        gdi::round_rect(
            dc,
            outer,
            self.px(20.0),
            Some(theme::card()),
            theme::line(),
            1,
        );
        for i in 0..N {
            let r = gdi::inflate(rects[i], -self.px(3.0));
            let (fill, fg) = if i == selected {
                (Some(theme::enamel()), theme::ON_ENAMEL)
            } else if hot[i] {
                (Some(theme::hover()), theme::ink())
            } else {
                (None, theme::muted())
            };
            if let Some(f) = fill {
                gdi::round_rect(dc, r, self.px(15.0), Some(f), f, 1);
            }
            let f = if i == selected {
                self.font_bold
            } else {
                self.font
            };
            gdi::text(dc, labels[i], rects[i], f, fg, ONE_LINE | DT_CENTER);
        }
    }

    /// Nút bấm. Nút chính là men màu, nút phụ là men trắng có viền; ấn xuống thì lún nhẹ.
    fn button(&self, dc: HDC, mut r: RECT, label: &str, primary: bool, it: Item) {
        let hot = self.hover == Some(it);
        let (mut fill, border, fg) = if primary {
            let e = theme::enamel();
            (if hot { e.mix(NAVY, 0.18) } else { e }, e, theme::ON_ENAMEL)
        } else {
            let fill = if hot { theme::hover() } else { theme::card() };
            (fill, theme::line(), theme::ink())
        };
        if self.down(it) {
            fill = fill.mix(NAVY, 0.16);
            let d = self.px(1.0);
            r = gdi::rect(r.left + d, r.top + d, r.right - d, r.bottom - d);
        }
        gdi::round_rect(dc, r, self.px(20.0), Some(fill), border, 1);
        let f = if primary { self.font_bold } else { self.font };
        gdi::text(dc, label, r, f, fg, ONE_LINE | DT_CENTER);
    }

    /// Nút phụ có thể bị khóa: chữ mờ, không nền, không đổi màu khi rê chuột.
    fn button_ex(&self, dc: HDC, r: RECT, label: &str, it: Item, enabled: bool) {
        if enabled {
            return self.button(dc, r, label, false, it);
        }
        gdi::round_rect(
            dc,
            r,
            self.px(20.0),
            None,
            theme::line().mix(theme::paper(), 0.5),
            1,
        );
        gdi::text(
            dc,
            label,
            r,
            self.font,
            theme::muted(),
            ONE_LINE | DT_CENTER,
        );
    }

    /// Nút mũi tên lên / xuống, vẽ bằng nét để không phụ thuộc font.
    fn arrow(&self, dc: HDC, r: RECT, up: bool, it: Item, enabled: bool) {
        self.button_ex(dc, r, "", it, enabled);
        let c = if enabled {
            theme::ink()
        } else {
            theme::muted()
        };
        gdi::text(
            dc,
            if up { "\u{E70E}" } else { "\u{E70D}" },
            r,
            self.font_icon,
            c,
            ONE_LINE | DT_CENTER,
        );
    }

    /// Chữ bấm được ở chân trang.
    fn link(&self, dc: HDC, r: RECT, label: &str, it: Item) {
        let hot = self.hover == Some(it);
        let fg = if hot {
            theme::enamel_ink()
        } else {
            theme::ink()
        };
        gdi::text(dc, label, r, self.font, fg, ONE_LINE | DT_LEFT);
        let m = gdi::measure(dc, label, r, self.font, ONE_LINE);
        let y = (r.top + r.bottom) / 2 + self.px(9.0);
        let c = if hot { fg } else { theme::line() };
        let right = (r.left + m.right - m.left).min(r.right);
        gdi::fill(dc, gdi::rect(r.left, y, right, y + self.px(1.0).max(1)), c);
    }

    /// Khung của mục (để vẽ viền focus bàn phím). Miếng bánh tự nhô ra nên không cần khung.
    fn item_rect(&self, it: Item) -> Option<RECT> {
        let l = &self.lay;
        Some(match it {
            Item::Toggle(t) => l.toggles.iter().find(|(x, _)| *x == t)?.1,
            Item::Mode(SubmitMode::Rename) => l.modes[0],
            Item::Mode(SubmitMode::Copy) => l.modes[1],
            Item::Lang(v) => l.langs[(!v) as usize],
            Item::Accent(i) => l.accents[i],
            Item::Save => l.save,
            Item::Cancel => l.cancel,
            Item::OpenJson | Item::WheelReset => l.open_json,
            Item::Close => l.close,
            Item::Sector(_) => return None,
            Item::Flick => l.flick,
            Item::UsageClear => l.usage_clear,
            Item::Tab(Page::Wheel) => l.tabs[3],
            Item::Tab(Page::General) => l.tabs[0],
            Item::Tab(Page::History) => l.tabs[2],
            Item::Tab(_) => l.tabs[1],
            Item::HistRow(i) => *l.hist_rows.get(i.checked_sub(self.hist_top)?)?,
            Item::HistLog => l.open_json,
            Item::ProfSel(i) => *l.prof_rows.get(i.checked_sub(self.list_top)?)?,
            Item::ProfAdd => l.prof_add,
            Item::ProfDel => l.prof_del,
            Item::ProfUp => l.prof_up,
            Item::ProfDown => l.prof_down,
            Item::ProfDefault => l.prof_default,
            Item::RowSlot(i) => l.row_slot[i],
            Item::RowKind(i) => l.row_kind[i],
            Item::RowMain(i) => l.row_main[i],
            Item::RowPick(i) => l.row_pick[i],
            Item::Import => l.import,
            Item::Export => l.export,
            Item::LibCat(j) => l.lib_cats[j],
            Item::LibEntry(i) => *l.lib_items.get(i.checked_sub(self.lib_top)?)?,
            Item::LibBack => l.lib_back,
        })
    }

    /// Thanh cuộn mảnh bên phải danh sách (`total` mục, thấy `rows` mục từ `top`).
    fn scrollbar(&self, dc: HDC, first: RECT, last: RECT, total: usize, rows: usize, top: usize) {
        if total <= rows {
            return;
        }
        let (t, b) = (first.top, last.bottom);
        let x = first.right + self.px(3.0);
        let h = b - t;
        let th = (h * rows as i32 / total as i32).max(self.px(16.0));
        let ty = t + (h - th) * top as i32 / (total - rows) as i32;
        gdi::round_rect(
            dc,
            gdi::rect(x, ty, x + self.px(4.0), ty + th),
            self.px(4.0),
            Some(theme::line()),
            theme::line(),
            1,
        );
    }

    /// Dòng đang chọn trong danh sách = men màu, đang trỏ = nền nhạt. Trả màu chữ.
    fn list_row(&self, dc: HDC, r: RECT, on: bool, hot: bool) -> Rgba {
        if on || hot {
            let f = if on { theme::enamel() } else { theme::hover() };
            gdi::round_rect(dc, r, self.px(16.0), Some(f), f, 1);
        }
        if on {
            theme::ON_ENAMEL
        } else {
            theme::ink()
        }
    }

    /// Thanh trên cùng: men màu có đốm trắng, giống đồ sắt tráng men.
    fn paint_header(&self, dc: HDC, client: RECT) {
        let l = &self.lay;
        let band = gdi::rect(0, 0, client.right, l.tabs[0].bottom);
        let enamel = theme::enamel();
        gdi::fill(dc, band, enamel);
        // Đốm men: vị trí cố định, sinh từ một dãy số giả ngẫu nhiên.
        let mut seed = 0x02f6_e2b1u32;
        let mut next = |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % n.max(1) as u32) as i32
        };
        for _ in 0..130 {
            let (x, y) = (next(W as i32), next(89));
            let d = 1 + next(3);
            let soft = 0.14 + next(34) as f32 / 100.0;
            // Chừa chữ ra cho dễ đọc.
            if (10..42).contains(&y) && !(190..=610).contains(&x) {
                continue;
            }
            let in_tab = |i: usize| (x - (PAD + (i as f32 + 0.5) * 168.0) as i32).abs() < 52;
            if y > 56 && (0..4).any(in_tab) {
                continue;
            }
            let (x, y) = (self.px(x as f32), self.px(y as f32));
            let d = self.px(d as f32).max(1);
            let c = theme::ON_ENAMEL.with_alpha(soft);
            gdi::round_rect(dc, gdi::rect(x, y, x + d, y + d), d, Some(c), c, 1);
        }

        let y = (l.title.top + l.title.bottom - self.logo.0 as i32) / 2;
        gdi::image(dc, self.px(PAD), y, &self.logo);
        gdi::text(
            dc,
            "PieWheel",
            l.title,
            self.font_title,
            theme::ON_ENAMEL,
            ONE_LINE,
        );
        let mut vr = l.title;
        vr.right = l.close.left - self.px(10.0);
        gdi::text(
            dc,
            env!("CARGO_PKG_VERSION"),
            vr,
            self.font_small,
            theme::ON_ENAMEL,
            ONE_LINE | DT_RIGHT,
        );
        if self.hover == Some(Item::Close) {
            let f = theme::ON_ENAMEL;
            gdi::round_rect(dc, l.close, self.px(16.0), Some(f), f, 1);
        }
        gdi::text(
            dc,
            theme::CLOSE_ICON,
            l.close,
            self.font_icon,
            if self.hover == Some(Item::Close) {
                enamel
            } else {
                theme::ON_ENAMEL
            },
            ONE_LINE | DT_CENTER,
        );
        self.paint_tabs(dc);
    }

    fn paint_tabs(&self, dc: HDC) {
        let vi = self.vi();
        let names = [
            tr(vi, "Chung", "General"),
            tr(vi, "Thực đơn", "Menus"),
            tr(vi, "Đã nộp", "Handed in"),
            tr(vi, "Xếp bánh", "The pie"),
        ];
        let selected = if self.page == Page::Library {
            Page::Profiles
        } else {
            self.page
        };
        for ((page, r), label) in TABS.into_iter().zip(self.lay.tabs).zip(names) {
            let on = selected == page;
            let r = gdi::rect(
                r.left + self.px(3.0),
                r.top + self.px(4.0),
                r.right - self.px(3.0),
                r.bottom,
            );
            if on || self.hover == Some(Item::Tab(page)) {
                let f = if on {
                    theme::paper()
                } else {
                    theme::enamel().mix(NAVY, 0.22)
                };
                gdi::round_rect(dc, r, self.px(20.0), Some(f), f, 1);
                // Tab đang mở liền với thân cửa sổ.
                let foot = gdi::rect(r.left, r.bottom - self.px(12.0), r.right, r.bottom);
                gdi::fill(dc, foot, f);
            }
            let fg = if on { theme::ink() } else { theme::ON_ENAMEL };
            gdi::text(dc, label, r, self.font_tab, fg, ONE_LINE | DT_CENTER);
        }
    }

    /// Miếng đang được nói tới ở cột phải: đang kéo, đang chọn, đang trỏ, hoặc bàn phím.
    fn focus_slice(&self) -> Option<usize> {
        let of = |it: Option<Item>| match it {
            Some(Item::Sector(i)) => Some(i),
            _ => None,
        };
        self.dragging_sector()
            .or(of(self.hover))
            .or(of(self.kf))
            .or(self.wheel_selected)
    }

    fn paint_wheel(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        // Cột phải: nói về miếng đang trỏ, hoặc cách xếp bánh.
        let picked = self.dragging_sector().or(self.wheel_selected);
        let slot = self
            .focus_slice()
            .map(|i| Slot::ALL[self.cfg.wheel_order[i]]);
        let title = slot.map_or(tr(vi, "Xếp lại cái bánh", "Rearrange the pie"), |s| {
            theme::slot_label(s, vi)
        });
        gdi::text(
            dc,
            title,
            l.about_title,
            self.font_title,
            theme::ink(),
            ONE_LINE,
        );
        let mut body = match slot {
            Some(s) => {
                let mut t = slice_about(s, vi).to_string();
                let more: Vec<String> = subs::items_for(s, crate::context::AppKind::Explorer, vi)
                    .into_iter()
                    .map(|i| i.label)
                    .collect();
                if !more.is_empty() {
                    t.push_str("\n\n");
                    t.push_str(tr(
                        vi,
                        "Giữ yên một chút để có thêm: ",
                        "Pause on it for more: ",
                    ));
                    t.push_str(&more.join(", "));
                    t.push('.');
                }
                t.push_str("\n\n");
                let n = self.usage.count(s);
                t.push_str(&match (n, vi) {
                    (0, true) => "Bạn chưa chọn miếng này lần nào.".into(),
                    (0, false) => "You haven't chosen this slice yet.".to_string(),
                    (_, true) => format!("Bạn đã chọn miếng này {n} lần."),
                    (1, false) => "You've chosen this slice once.".into(),
                    (_, false) => format!("You've chosen this slice {n} times."),
                });
                t
            }
            None => {
                let mut t = tr(
                    vi,
                    "Kéo một miếng sang chỗ khác để hai miếng đổi chỗ cho nhau. Con số trên miếng cũng là phím bấm: mở bánh rồi gõ số là chọn được ngay, gõ 0 để làm lại việc vừa rồi.",
                    "Drag a slice onto another to swap them. The number on a slice is also its key: open the pie and press it to choose, or press 0 to repeat the last thing you did.",
                )
                .to_string();
                if let Some(best) = self.usage.favourite() {
                    let (n, name) = (self.usage.total(), theme::slot_label(best, vi));
                    let k = self.usage.count(best);
                    t.push_str("\n\n");
                    t.push_str(&if vi {
                        format!("Bạn đã chọn {n} lần, nhiều nhất là {name} ({k} lần).")
                    } else {
                        format!("{n} slices chosen so far, mostly {name} ({k}).")
                    });
                }
                t
            }
        };
        if let Some(p) = picked {
            let name = theme::slot_label(Slot::ALL[self.cfg.wheel_order[p]], vi);
            body = if vi {
                format!("Đang cầm miếng {name}. Chọn chỗ mới để đặt xuống, Esc để thôi.")
            } else {
                format!("Holding {name}. Choose its new place, or press Esc to put it back.")
            };
        }
        gdi::text(
            dc,
            &body,
            l.about,
            self.font,
            theme::ink(),
            DT_WORDBREAK | DT_NOPREFIX,
        );
        if self.usage.total() > 0 {
            self.link(
                dc,
                l.usage_clear,
                tr(vi, "Xóa số lần đã đếm", "Clear these counts"),
                Item::UsageClear,
            );
        }
        self.switch(
            dc,
            l.flick,
            tr(
                vi,
                "Giữ chuột phải rồi vẩy để chọn",
                "Right-button flick to choose",
            ),
            self.cfg.right_flick,
            self.hover == Some(Item::Flick),
        );

        // Cái bánh.
        let (Some(back), Some(art)) = (self.back.as_ref(), self.art.as_ref()) else {
            return;
        };
        let on = picked.map(|p| self.cfg.wheel_order[p]);
        let view = pie::WheelView {
            order: self.cfg.wheel_order,
            hover: std::array::from_fn(|i| {
                if on == Some(i) {
                    1.0
                } else {
                    self.lift[i].value
                }
            }),
            labels: std::array::from_fn(|i| theme::slot_label(Slot::ALL[i], vi)),
            icons: std::array::from_fn(|i| theme::slot_icon(Slot::ALL[i])),
            carry: self
                .dragging_sector()
                .zip(self.carry)
                .map(|(p, by)| (Slot::ALL[self.cfg.wheel_order[p]], by)),
            preview: true,
            ..Default::default()
        };
        let (cx, cy, k) = l.pie;
        if let Err(e) = art.draw(back, cx, cy, k, &view) {
            crate::log_line(&format!("Vẽ bánh trong cài đặt: {e}"));
        }
    }

    fn paint(&self, dc: HDC, client: RECT) {
        let vi = self.vi();
        let l = &self.lay;
        gdi::fill(dc, client, theme::paper());
        self.paint_header(dc, client);
        match self.page {
            Page::Wheel => self.paint_wheel(dc),
            Page::History => self.paint_history(dc),
            Page::General => self.paint_general(dc),
            Page::Profiles => {
                self.paint_profile_list(dc);
                self.paint_profiles(dc);
            }
            Page::Library => self.paint_library(dc),
        }

        // Chân trang.
        match self.page {
            Page::Wheel => self.link(
                dc,
                l.open_json,
                tr(vi, "Xếp lại như ban đầu", "Original order"),
                Item::WheelReset,
            ),
            Page::General => self.link(
                dc,
                l.open_json,
                tr(vi, "Mở file cài đặt", "Open settings file"),
                Item::OpenJson,
            ),
            Page::Profiles => {
                self.link(dc, l.import, tr(vi, "Nhập", "Import"), Item::Import);
                self.link(dc, l.export, tr(vi, "Xuất", "Export"), Item::Export);
            }
            Page::History => self.link(
                dc,
                l.open_json,
                tr(vi, "Mở file nhật ký", "Open the log file"),
                Item::HistLog,
            ),
            Page::Library => self.link(dc, l.lib_back, tr(vi, "Quay lại", "Back"), Item::LibBack),
        }
        let hover_hint = self
            .hover
            .and_then(|it| item_hint(it, vi))
            .or_else(|| self.kf.and_then(|it| item_hint(it, vi)));
        let (msg, fg) = if !self.status.is_empty() {
            let c = if self.status_ok {
                theme::enamel_ink()
            } else {
                theme::danger()
            };
            (self.status.as_str(), c)
        } else {
            (hover_hint.unwrap_or(self.hint), theme::muted())
        };
        gdi::text(dc, msg, l.status, self.font_small, fg, ONE_LINE);
        self.button(dc, l.cancel, tr(vi, "Hủy", "Cancel"), false, Item::Cancel);
        self.button(dc, l.save, tr(vi, "Lưu", "Save"), true, Item::Save);

        // Viền focus bàn phím (chỉ khi cửa sổ đang giữ focus, không phải ô nhập).
        if let Some((it, r)) = self.kf.and_then(|it| Some((it, self.item_rect(it)?))) {
            if unsafe { GetFocus() } == self.hwnd {
                let c = if matches!(it, Item::Tab(_)) {
                    theme::ON_ENAMEL
                } else {
                    theme::ink()
                };
                let r = if matches!(it, Item::Tab(_)) {
                    r
                } else {
                    gdi::inflate(r, self.px(3.0))
                };
                gdi::round_rect(dc, r, self.px(22.0), None, c, self.px(2.0).max(2));
            }
        }
    }

    fn switch(&self, dc: HDC, r: RECT, label: &str, on: bool, hot: bool) {
        if hot {
            gdi::round_rect(
                dc,
                r,
                self.px(16.0),
                Some(theme::hover()),
                theme::hover(),
                1,
            );
        }
        let (sw, sh, pad) = (self.px(40.0), self.px(22.0), self.px(3.0));
        let sx = r.right - self.px(8.0) - sw;
        let sy = r.top + (r.bottom - r.top - sh) / 2;
        let text = gdi::rect(r.left + self.px(8.0), r.top, sx - self.px(8.0), r.bottom);
        gdi::text(dc, label, text, self.font, theme::ink(), ONE_LINE);
        let (fill, border, knob) = if on {
            (theme::enamel(), theme::enamel(), theme::ON_ENAMEL)
        } else {
            (theme::card(), theme::line(), theme::line())
        };
        let groove = gdi::rect(sx, sy, sx + sw, sy + sh);
        gdi::round_rect(dc, groove, sh, Some(fill), border, self.px(1.5).max(1));
        let d = sh - 2 * pad;
        let x = if on { sx + sw - pad - d } else { sx + pad };
        let dot = gdi::rect(x, sy + pad, x + d, sy + pad + d);
        gdi::round_rect(dc, dot, d, Some(knob), knob, 1);
    }

    fn paint_general(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        for (r, v, e) in &l.sections {
            gdi::text(dc, tr(vi, v, e), *r, self.font_head, theme::ink(), ONE_LINE);
        }

        // Ô nhập (EDIT con nằm bên trong, viền vẽ ở đây).
        let names = [
            tr(vi, "Mã số sinh viên", "Student ID"),
            tr(vi, "Họ tên", "Full name"),
            tr(vi, "Tên file khi nộp", "File name to hand in"),
        ];
        for i in 0..3 {
            gdi::text(
                dc,
                names[i],
                l.field_labels[i],
                self.font_small,
                theme::ink(),
                ONE_LINE,
            );
            self.field(dc, l.fields[i], ID_EDIT[i]);
        }
        gdi::text(
            dc,
            &self.preview_text(),
            l.hint,
            self.font_bold,
            theme::enamel_ink(),
            ONE_LINE,
        );
        gdi::text(
            dc,
            tr(
                vi,
                "Ghép từ {MSSV} {HoTen} {HoTenCoDau} {ThuMuc} {N}",
                "Mix {MSSV} {HoTen} {HoTenCoDau} {ThuMuc} {N}",
            ),
            l.preview,
            self.font_small,
            theme::muted(),
            ONE_LINE,
        );

        gdi::text(
            dc,
            tr(vi, "Khi nộp", "When handing in"),
            l.mode_label,
            self.font_small,
            theme::ink(),
            ONE_LINE,
        );
        let mode = (self.cfg.submit_mode == SubmitMode::Copy) as usize;
        self.segment(
            dc,
            &l.modes,
            [
                tr(vi, "Đổi tên file", "Rename it"),
                tr(vi, "Tạo bản sao", "Make a copy"),
            ],
            mode,
            [
                self.hover == Some(Item::Mode(SubmitMode::Rename)),
                self.hover == Some(Item::Mode(SubmitMode::Copy)),
            ],
        );

        for (t, r) in &l.toggles {
            let hot = self.hover == Some(Item::Toggle(*t));
            self.switch(dc, *r, tog_label(*t, vi), self.toggle_value(*t), hot);
        }

        gdi::text(
            dc,
            tr(vi, "Ngôn ngữ", "Language"),
            {
                let mut r = l.lang_label;
                r.left += self.px(8.0);
                r
            },
            self.font,
            theme::ink(),
            ONE_LINE,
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
        self.paint_accents(dc);
    }

    /// Hàng đĩa men nhỏ để chọn màu: "A" (tự động theo Dynamic Island) + 8 màu.
    fn paint_accents(&self, dc: HDC) {
        let l = &self.lay;
        gdi::text(
            dc,
            tr(self.vi(), "Màu men của đĩa", "Dish colour"),
            l.accent_label,
            self.font_small,
            theme::ink(),
            ONE_LINE,
        );
        let cur = accent_index(&self.cfg.accent_color);
        for (i, &r) in l.accents.iter().enumerate() {
            let on = i == cur;
            let hot = self.hover == Some(Item::Accent(i));
            let dish = gdi::inflate(r, -self.px(if on || hot { 0.0 } else { 2.0 }));
            let d = dish.right - dish.left;
            let rim = if i == 0 {
                theme::line()
            } else {
                Rgba::hex(
                    crate::appicon::enamel_rgb(theme::ACCENT_PALETTE[i - 1]),
                    1.0,
                )
            };
            let white = Rgba::hex(0xffffff, 1.0);
            gdi::round_rect(dc, dish, d, Some(white), rim, self.px(4.0));
            if i == 0 {
                gdi::text(dc, "A", dish, self.font_bold, NAVY, ONE_LINE | DT_CENTER);
            }
            if on {
                // Đĩa đang dùng có bánh ở trong.
                if i > 0 {
                    let pie = gdi::inflate(dish, -self.px(7.0));
                    let crust = Rgba::hex(0xe3a552, 1.0);
                    let jam = Rgba::hex(0xb81f36, 1.0);
                    let w = self.px(2.5);
                    gdi::round_rect(dc, pie, pie.right - pie.left, Some(jam), crust, w);
                }
                let ring = gdi::inflate(dish, self.px(3.0));
                let w = self.px(2.0).max(1);
                gdi::round_rect(dc, ring, ring.right - ring.left, None, theme::ink(), w);
            }
        }
    }

    /// Ô nhập: khung bo góc (EDIT con nằm bên trong), viền đậm khi có focus.
    fn field(&self, dc: HDC, r: RECT, id: usize) {
        let focused = self.focused == Some(id);
        let (border, w) = if focused {
            (theme::enamel_ink(), self.px(2.0))
        } else {
            (theme::line(), 1)
        };
        gdi::round_rect(dc, r, self.px(16.0), Some(theme::card()), border, w);
    }

    /// Nút nhỏ bấm để đổi giá trị trong bảng.
    fn chip(&self, dc: HDC, r: RECT, label: &str, hot: bool) {
        let fill = if hot { theme::hover() } else { theme::card() };
        gdi::round_rect(dc, r, self.px(16.0), Some(fill), theme::line(), 1);
        gdi::text(
            dc,
            label,
            r,
            self.font_small,
            theme::ink(),
            ONE_LINE | DT_CENTER,
        );
    }

    /// Ô đánh dấu "thay hẳn miếng bánh".
    fn check(&self, dc: HDC, r: RECT, on: bool, hot: bool) {
        let (fill, border) = if on {
            (theme::enamel(), theme::enamel())
        } else if hot {
            (theme::hover(), theme::line())
        } else {
            (theme::card(), theme::line())
        };
        let side = self.px(22.0);
        let (x, y) = ((r.left + r.right - side) / 2, (r.top + r.bottom - side) / 2);
        let b = gdi::rect(x, y, x + side, y + side);
        gdi::round_rect(dc, b, self.px(12.0), Some(fill), border, 1);
        if on {
            gdi::text(
                dc,
                "\u{E73E}",
                b,
                self.font_mark,
                theme::ON_ENAMEL,
                ONE_LINE | DT_CENTER,
            );
        }
    }

    /// Cột trái: danh sách thực đơn + nút.
    fn paint_profile_list(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        for (row, r) in l.prof_rows.iter().enumerate() {
            let i = self.list_top + row;
            let Some(p) = self.prof.get(i) else {
                break;
            };
            let on = i == self.sel;
            let fg = self.list_row(dc, *r, on, self.hover == Some(Item::ProfSel(i)));
            let name = if p.name.trim().is_empty() {
                tr(vi, "Chưa đặt tên", "No name yet")
            } else {
                p.name.trim()
            };
            let mut t = *r;
            t.left += self.px(12.0);
            t.right -= self.px(10.0);
            if i == self.active {
                let mark = tr(vi, "chính", "main");
                let c = if on { fg } else { theme::muted() };
                gdi::text(dc, mark, t, self.font_small, c, ONE_LINE | DT_RIGHT);
                t.right -= self.px(40.0);
            }
            let f = if on { self.font_bold } else { self.font };
            gdi::text(dc, name, t, f, fg, ONE_LINE);
        }
        self.scrollbar(
            dc,
            l.prof_rows[0],
            l.prof_rows[LIST_ROWS - 1],
            self.prof.len(),
            LIST_ROWS,
            self.list_top,
        );
        let n = self.prof.len();
        self.button_ex(
            dc,
            l.prof_add,
            tr(vi, "Thêm", "Add"),
            Item::ProfAdd,
            n < MAX_PROFILES,
        );
        self.button_ex(
            dc,
            l.prof_del,
            tr(vi, "Xóa", "Delete"),
            Item::ProfDel,
            n > 1,
        );
        self.arrow(dc, l.prof_up, true, Item::ProfUp, self.sel > 0);
        self.arrow(dc, l.prof_down, false, Item::ProfDown, self.sel + 1 < n);
        let is_default = self.sel == self.active;
        self.button_ex(
            dc,
            l.prof_default,
            if is_default {
                tr(vi, "Thực đơn chính", "Main menu")
            } else {
                tr(vi, "Đặt làm chính", "Make it main")
            },
            Item::ProfDefault,
            !is_default,
        );
    }

    fn paint_profiles(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        for (r, field, id, name) in [
            (l.pname_label, l.pname, ID_PNAME, tr(vi, "Tên", "Name")),
            (
                l.papps_label,
                l.papps,
                ID_PAPPS,
                tr(vi, "Dùng cho", "Used in"),
            ),
        ] {
            gdi::text(dc, name, r, self.font, theme::ink(), ONE_LINE);
            self.field(dc, field, id);
        }
        gdi::text(
            dc,
            tr(
                vi,
                "Tên file chạy, cách nhau bằng dấu phẩy, ví dụ code.exe, chrome.exe",
                "Program names with commas between them, like code.exe, chrome.exe",
            ),
            l.papps_hint,
            self.font_small,
            theme::muted(),
            ONE_LINE,
        );
        let heads = [
            tr(vi, "Tên món", "Item"),
            tr(vi, "Miếng", "Slice"),
            tr(vi, "Kiểu", "Kind"),
            tr(vi, "Mở gì, chạy gì", "What it does"),
            tr(vi, "Thay", "Swap"),
        ];
        for (c, h) in heads.iter().enumerate() {
            let f = if matches!(c, 1 | 2 | 4) {
                DT_CENTER
            } else {
                DT_LEFT
            };
            let mut r = l.row_head[c];
            if c == 4 {
                r = gdi::inflate(r, self.px(6.0));
            }
            gdi::text(dc, h, r, self.font_small, theme::muted(), ONE_LINE | f);
        }
        let Some(p) = self.prof.get(self.sel) else {
            return;
        };
        if p.actions.len() > ROWS {
            let n = p.actions.len() - ROWS;
            let more = if vi {
                format!("còn {n} món nữa trong file cài đặt")
            } else {
                format!("{n} more in the settings file")
            };
            gdi::text(
                dc,
                &more,
                l.row_head[3],
                self.font_small,
                theme::muted(),
                ONE_LINE | DT_RIGHT,
            );
        }
        let shown = self.shown_rows();
        for i in 0..shown {
            let a = &p.actions[i];
            self.field(dc, l.row_label[i], ID_RLABEL + i);
            let r = l.row_slot[i];
            let hot = self.hover == Some(Item::RowSlot(i));
            if let Some(pos) = slot_position(&self.cfg.wheel_order, &a.slot) {
                let slot = Slot::ALL[self.cfg.wheel_order[pos]];
                let f = theme::filling(slot);
                let fill = if hot { f.jam.mix(NAVY, 0.15) } else { f.jam };
                let crust = Rgba::hex(0xe3a552, 1.0);
                gdi::round_rect(dc, r, self.px(16.0), Some(fill), crust, self.px(2.0));
                let mid = (r.left + r.right) / 2;
                gdi::text(
                    dc,
                    theme::slot_icon(slot),
                    RECT {
                        right: mid + self.px(5.0),
                        ..r
                    },
                    self.font_mark,
                    f.on,
                    ONE_LINE | DT_CENTER,
                );
                gdi::text(
                    dc,
                    &(pos + 1).to_string(),
                    RECT {
                        left: mid,
                        right: r.right - self.px(4.0),
                        ..r
                    },
                    self.font_bold,
                    f.on,
                    ONE_LINE | DT_CENTER,
                );
            } else {
                self.chip(dc, r, "?", hot);
            }
            self.chip(
                dc,
                l.row_kind[i],
                kind_label(&a.kind, vi),
                self.hover == Some(Item::RowKind(i)),
            );
            self.field(dc, l.row_value[i], ID_RVALUE + i);
            self.check(
                dc,
                l.row_main[i],
                a.main,
                self.hover == Some(Item::RowMain(i)),
            );
            let pick = l.row_pick[i];
            self.chip(dc, pick, "", self.hover == Some(Item::RowPick(i)));
            gdi::text(
                dc,
                "\u{E721}",
                pick,
                self.font_mark,
                theme::enamel_ink(),
                ONE_LINE | DT_CENTER,
            );
        }
        if shown < ROWS {
            let r = gdi::rect(
                l.row_label[shown].left,
                l.row_label[shown].top + self.px(4.0),
                l.row_pick[0].right,
                l.row_label[ROWS - 1].bottom,
            );
            gdi::text(
                dc,
                tr(
                    vi,
                    "Mỗi món hiện thành một thẻ quanh miếng bánh đã chọn. Đánh dấu Thay để món đó chiếm luôn cả miếng. Chưa biết thêm gì? Bấm kính lúp để chọn món có sẵn.",
                    "Each item shows up as a tag around its slice. Tick Swap to give it the whole slice. Not sure what to add? The magnifier lists ready-made ones.",
                ),
                r,
                self.font_small,
                theme::muted(),
                DT_WORDBREAK | DT_NOPREFIX,
            );
        }
    }

    /// Số hàng đang hiện: các hàng đã điền và thêm một hàng trống, ít nhất 3.
    fn shown_rows(&self) -> usize {
        let used = (0..ROWS)
            .rev()
            .find(|&i| {
                let filled = |h: HWND| unsafe { GetWindowTextLengthW(h) } > 0;
                filled(self.rlabel[i]) || filled(self.rvalue[i])
            })
            .map_or(0, |i| i + 1);
        (used + 1).clamp(3, ROWS)
    }

    /// Hiện đúng các ô nhập của những hàng đang dùng.
    fn sync_rows(&self) {
        let shown = if self.page == Page::Profiles {
            self.shown_rows()
        } else {
            0
        };
        for i in 0..ROWS {
            for h in [self.rlabel[i], self.rvalue[i]] {
                unsafe {
                    let _ = ShowWindow(h, if i < shown { SW_SHOW } else { SW_HIDE });
                }
            }
        }
    }

    /// Tab Đã nộp: mỗi dòng = tên đã nộp + giờ, dòng dưới = file gốc.
    fn paint_history(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        if self.hist.is_empty() {
            let mid = (l.hist_rows[0].left + l.hist_rows[0].right) / 2;
            let y = l.hist_rows[2].top;
            let size = self.logo_big.0 as i32;
            gdi::image(dc, mid - size / 2, y, &self.logo_big);
            let top = y + size + self.px(14.0);
            let mut r = l.hist_rows[0];
            (r.top, r.bottom) = (top, top + self.px(26.0));
            gdi::text(
                dc,
                tr(vi, "Chưa nộp bài nào", "Nothing handed in yet"),
                r,
                self.font_head,
                theme::ink(),
                ONE_LINE | DT_CENTER,
            );
            (r.top, r.bottom) = (r.bottom, r.bottom + self.px(48.0));
            gdi::text(
                dc,
                tr(
                    vi,
                    "Chọn file bài làm trong thư mục, mở bánh rồi lấy miếng Nộp bài.\nFile sẽ được đổi đúng tên và ghi lại ở đây.",
                    "Select your work in a folder, open the pie and take the Hand in slice.\nThe file gets the right name and is listed here.",
                ),
                r,
                self.font,
                theme::muted(),
                DT_CENTER | DT_NOPREFIX,
            );
            return;
        }
        let name = |p: &str| {
            std::path::Path::new(p)
                .file_name()
                .map_or_else(|| p.to_string(), |n| n.to_string_lossy().into_owned())
        };
        for (row, r) in l.hist_rows.iter().enumerate() {
            let i = self.hist_top + row;
            let Some(e) = self.hist.get(i) else {
                break;
            };
            if self.hover == Some(Item::HistRow(i)) {
                self.list_row(dc, *r, false, true);
            }
            let mut t = *r;
            t.left += self.px(10.0);
            t.right -= self.px(10.0);
            let mid = (r.top + r.bottom) / 2;
            let mut top = t;
            top.bottom = mid + self.px(1.0);
            let mut bot = t;
            bot.top = mid - self.px(1.0);
            let time = crate::submit_pro::pretty_time(&e.time);
            gdi::text(
                dc,
                &time,
                top,
                self.font_small,
                theme::muted(),
                ONE_LINE | DT_RIGHT,
            );
            top.right -= self.px(130.0);
            gdi::text(
                dc,
                &name(&e.to),
                top,
                self.font_bold,
                theme::ink(),
                ONE_LINE,
            );
            let from: Vec<String> = e.from.iter().map(|f| name(f)).collect();
            let mut detail = format!("{} {}", tr(vi, "từ", "from"), from.join(", "));
            if e.archived.is_some() {
                detail.push_str(tr(
                    vi,
                    ", bản nộp trước cất trong _DaNop",
                    ", earlier version kept in _DaNop",
                ));
            }
            gdi::text(dc, &detail, bot, self.font_small, theme::muted(), ONE_LINE);
        }
        self.scrollbar(
            dc,
            l.hist_rows[0],
            l.hist_rows[HIST_ROWS - 1],
            self.hist.len(),
            HIST_ROWS,
            self.hist_top,
        );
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
                "File đã đổi tên hoặc bị xóa, đã mở thư mục chứa nó",
                "That file has moved, so here is its folder",
            )
            .into();
        } else {
            self.status = tr(vi, "Thư mục này không còn nữa", "That folder is gone").into();
        }
    }

    fn paint_library(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let profile = &self.prof[self.sel];
        let count = if vi {
            format!("{} món", self.lib_items.len())
        } else {
            format!("{} items", self.lib_items.len())
        };
        let what = if vi {
            format!(
                "Chọn một món để thêm vào hàng {} của thực đơn {}.",
                self.lib_row + 1,
                profile.name
            )
        } else {
            format!(
                "Choose one for row {} of the {} menu.",
                self.lib_row + 1,
                profile.name
            )
        };
        gdi::text(
            dc,
            tr(vi, "Món có sẵn", "Ready-made"),
            l.prof_rows[0],
            self.font_head,
            theme::ink(),
            ONE_LINE,
        );
        let mut r = l.prof_rows[1];
        r.bottom = l.prof_rows[4].bottom;
        r.right -= self.px(10.0);
        gdi::text(
            dc,
            &what,
            r,
            self.font,
            theme::ink(),
            DT_WORDBREAK | DT_NOPREFIX,
        );
        gdi::text(
            dc,
            &count,
            l.prof_rows[5],
            self.font_small,
            theme::muted(),
            ONE_LINE,
        );
        gdi::text(
            dc,
            tr(vi, "Tìm", "Find"),
            l.search_label,
            self.font,
            theme::ink(),
            ONE_LINE,
        );
        self.field(dc, l.search, ID_SEARCH);
        for (j, r) in l.lib_cats.iter().enumerate() {
            let name = match j {
                0 => tr(vi, "Tất cả", "All"),
                _ => {
                    let (v, e) = CATS[j - 1];
                    tr(vi, v, e)
                }
            };
            let on = j == self.lib_cat;
            let fg = self.list_row(dc, *r, on, self.hover == Some(Item::LibCat(j)));
            let mut t = *r;
            t.left += self.px(10.0);
            gdi::text(dc, name, t, self.font_small, fg, ONE_LINE);
        }
        if self.lib_items.is_empty() {
            gdi::text(
                dc,
                tr(
                    vi,
                    "Không có món nào như vậy. Thử từ khác xem.",
                    "Nothing like that. Try another word.",
                ),
                l.lib_items[0],
                self.font,
                theme::muted(),
                ONE_LINE | DT_CENTER,
            );
        }
        for (row, r) in l.lib_items.iter().enumerate() {
            let i = self.lib_top + row;
            let Some(&pi) = self.lib_items.get(i) else {
                break;
            };
            let pr = &PRESETS[pi];
            let on = i == self.lib_hi;
            let fg = self.list_row(dc, *r, on, self.hover == Some(Item::LibEntry(i)));
            let mut t = *r;
            t.left += self.px(10.0);
            t.right -= self.px(10.0);
            let split = t.left + (t.right - t.left) * 48 / 100;
            let mut left = t;
            left.right = split;
            let f = if on { self.font_bold } else { self.font };
            gdi::text(dc, pr.label(vi), left, f, fg, ONE_LINE);
            let mut right = t;
            right.left = split + self.px(6.0);
            gdi::text(
                dc,
                &pr.detail(),
                right,
                self.font_small,
                if on { fg } else { theme::muted() },
                ONE_LINE | DT_RIGHT,
            );
        }
        self.scrollbar(
            dc,
            l.lib_items[0],
            l.lib_items[LIB_ROWS - 1],
            self.lib_items.len(),
            LIB_ROWS,
            self.lib_top,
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
        cur.check_updates = self.cfg.check_updates;
        cur.accent_color = self.cfg.accent_color.clone();
        cur.wheel_order = self.cfg.wheel_order;
        cur.right_flick = self.cfg.right_flick;
        if !cur.trigger_caps_lock && !cur.trigger_alt_right_click && !cur.trigger_alt_q {
            self.show_page(Page::General);
            self.focus_item(Item::Toggle(Tog::Caps));
            self.status = tr(
                self.vi(),
                "Cần ít nhất một cách để mở bánh",
                "Keep at least one way to open the pie",
            )
            .into();
            return false;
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
        self.status = if vi {
            format!("Đã lấy {n} thực đơn. Bấm Lưu để dùng.")
        } else {
            format!("Loaded {n} menus. Press Save to use them.")
        };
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

/// Việc cần làm sau khi trả `STUDIO` (hộp thoại file chạy vòng lặp message riêng →
/// không được giữ borrow, nếu không Studio không vẽ lại được trong lúc hộp thoại mở).
enum After {
    None,
    Close,
    OpenJson,
    OpenLog,
    Import,
    Export(Vec<Profile>),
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
                        let name =
                            |p: usize| theme::slot_label(Slot::ALL[s.cfg.wheel_order[p]], s.vi());
                        s.status = if s.vi() {
                            format!("Đã đổi chỗ {} và {}", name(start), name(i))
                        } else {
                            format!("Swapped {} and {}", name(start), name(i))
                        };
                        s.status_ok = true;
                    }
                } else {
                    s.wheel_selected = Some(i);
                }
                s.lift_to_focus();
            }
            Item::UsageClear => {
                let empty = usage::Usage::default();
                match empty.save_to(&usage::path()) {
                    Ok(()) => {
                        s.usage = empty;
                        s.kf = None;
                        s.status = tr(s.vi(), "Đã xóa số lần đếm", "Counts cleared").into();
                        s.status_ok = true;
                    }
                    Err(e) => s.status = e.to_string(),
                }
            }
            Item::WheelReset => {
                s.cancel_sector();
                s.cfg.wheel_order = std::array::from_fn(|i| i);
                s.status = tr(s.vi(), "Các miếng đã về chỗ cũ", "Slices are back in order").into();
                s.status_ok = true;
            }
            Item::Flick => s.cfg.right_flick = !s.cfg.right_flick,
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
                            s.status =
                                format!("{} {}: {name}", tr(vi, "Miếng số", "Slice"), pos + 1);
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
                        s.status = match (a.main, vi) {
                            (true, true) => format!("Món này chiếm cả miếng số {number}"),
                            (true, false) => format!("This item now owns slice {number}"),
                            (false, true) => format!("Miếng số {number} về như cũ"),
                            (false, false) => format!("Slice {number} is back to normal"),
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
        After::Import => {
            let title = tr(vi, "Lấy thực đơn từ file", "Load menus from a file");
            if let Some(path) = crate::tray::file_dialog(owner, false, title) {
                let r = profiles::import(&path);
                // Hỏi trước khi mượn Studio vì hộp thoại có vòng xử lý thông điệp riêng.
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
            let title = tr(vi, "Lưu thực đơn ra file", "Save menus to a file");
            if let Some(path) = crate::tray::file_dialog(owner, true, title) {
                let r = profiles::export(&path, &list);
                with_studio(|s| {
                    match r {
                        Ok(()) => {
                            s.status = format!(
                                "{} {}",
                                tr(vi, "Đã lưu", "Saved"),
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
        WM_TIMER if wparam.0 == TIMER_LIFT => {
            with_studio(|s| s.lift_tick());
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => return LRESULT(0),
        WM_CTLCOLOREDIT => {
            let dc = HDC(wparam.0 as *mut _);
            if let Some(br) = with_studio(|s| s.edit_brush) {
                SetTextColor(dc, gdi::colorref(theme::ink()));
                SetBkColor(dc, gdi::colorref(theme::card()));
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
                // Hàng ẩn trong bảng thực đơn thì không bấm được.
                let h = h.filter(|it| s.reachable(*it));
                let was = s.carry;
                if s.dragging_sector().is_some() {
                    let k = s.lay.pie.2;
                    let by = ((x - s.grab.0) as f32 / k, (y - s.grab.1) as f32 / k);
                    if s.carry.is_some() || by.0.hypot(by.1) > 4.0 {
                        s.carry = Some(by);
                    }
                }
                if h != s.hover || s.carry != was {
                    s.hover = h;
                    s.lift_to_focus();
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_studio(|s| {
                s.tracking = false;
                let left = s.hover.take().is_some();
                s.lift_to_focus();
                if left {
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            // Toạ độ trong lParam là toạ độ màn hình.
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
                    s.carry = None;
                    s.wheel_selected = None;
                    s.lift_to_focus();
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            if with_studio(|s| {
                s.pressed = s
                    .lay
                    .hit(s.page, x, y, s.list_top, s.lib_top, s.hist_top)
                    .filter(|it| s.reachable(*it));
                s.grab = (x, y);
                s.carry = None;
                s.invalidate();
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
            // Lấy nguồn trước khi ReleaseCapture gửi WM_CAPTURECHANGED.
            let Some((Some(pressed), item)) = with_studio(|s| {
                let item = s.lay.hit(s.page, x, y, s.list_top, s.lib_top, s.hist_top);
                s.carry = None;
                s.invalidate();
                (s.pressed.take(), item)
            }) else {
                return LRESULT(0);
            };
            if let Item::Sector(start) = pressed {
                let _ = ReleaseCapture();
                let Some(Item::Sector(end)) = item else {
                    with_studio(|s| {
                        s.wheel_selected = None;
                        s.lift_to_focus();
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
                    if general || profile || id == ID_SEARCH {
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
                                EN_CHANGE if id == ID_SEARCH => s.refilter(),
                                // Tên profile đổi → cập nhật danh sách bên trái ngay.
                                EN_CHANGE if id == ID_PNAME => {
                                    let name = edit_text(s.pname);
                                    if let Some(p) = s.prof.get_mut(s.sel) {
                                        p.name = name;
                                    }
                                }
                                EN_CHANGE if row_label || row_value => s.sync_rows(),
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
            // Đóng mà không lưu → bỏ màu đang xem trước, trả về màu đã lưu.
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

// Studio mở nhiều lần → chỉ tạo lại icon khi màu nhấn đổi (icon cũ không xóa vì có thể
// vẫn là icon của window class đã đăng ký; chỉ tốn vài KB mỗi lần đổi màu).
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

/// Đặt icon cho cửa sổ Studio: taskbar / Alt+Tab đọc WM_GETICON trước icon của class.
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

/// Icon bánh cạnh `size` pixel theo màu men đang chọn.
fn logo(size: u32) -> (u32, Vec<u32>) {
    (size, crate::appicon::pixels(size, theme::accent_rgb()))
}

fn studio_scale(dpi: u32, work: RECT) -> f32 {
    let k = dpi.max(96) as f32 / 96.0;
    if work.right <= work.left || work.bottom <= work.top {
        return k;
    }
    k.min((work.right - work.left) as f32 / W)
        .min((work.bottom - work.top) as f32 / H)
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

    theme::sync_dark();
    crate::island::sync_theme();
    let font = gdi::font(px(15.0), false);
    let font_small = gdi::font(px(13.5), false);
    let font_bold = gdi::font(px(15.0), true);
    let font_title = gdi::display_font(px(21.0));
    let font_head = gdi::display_font(px(16.5));
    let font_tab = gdi::display_font(px(15.0));
    let font_icon = gdi::icon_font(px(15.0));
    let font_mark = gdi::icon_font(px(13.0));
    let fonts = [
        font, font_small, font_bold, font_title, font_head, font_tab, font_icon, font_mark,
    ];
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
            w!("PieWheel"),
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
        let border: COLORREF = gdi::colorref(theme::enamel());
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
        // Thứ tự tạo = thứ tự phím Tab: tên → app → (nút, giá trị) từng hàng.
        let pname = make(lay.pname, ID_PNAME, "", 32, profiles_page);
        let papps = make(lay.papps, ID_PAPPS, "", 400, profiles_page);
        let mut rlabel = [HWND::default(); ROWS];
        let mut rvalue = [HWND::default(); ROWS];
        for i in 0..ROWS {
            rlabel[i] = make(lay.row_label[i], ID_RLABEL + i, "", 14, profiles_page);
            rvalue[i] = make(lay.row_value[i], ID_RVALUE + i, "", 260, profiles_page);
        }
        let search = make(lay.search, ID_SEARCH, "", 40, false);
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
                font_head,
                font_tab,
                font_icon,
                font_mark,
                logo: logo(px(32.0) as u32),
                logo_big: logo(px(88.0) as u32),
                art: None,
                lift: [Spring::new(0.0, 480.0, 28.0); 8],
                carry: None,
                grab: (0, 0),
                calm: crate::island::reduce_motion() || !gdi::animations_on(),
                usage: usage::Usage::default(),
                edit_brush: CreateSolidBrush(gdi::colorref(theme::card())),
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
        });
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
    use crate::geometry;

    fn center(r: RECT) -> (i32, i32) {
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }

    #[test]
    fn studio_fits_small_high_dpi_work_areas() {
        for (dpi, work) in [
            (192, gdi::rect(-1366, 0, 0, 720)),
            (144, gdi::rect(0, -900, 800, -40)),
            (120, gdi::rect(0, 0, 1920, 1040)),
        ] {
            let k = studio_scale(dpi, work);
            assert!((W * k).round() as i32 <= work.right - work.left);
            assert!((H * k).round() as i32 <= work.bottom - work.top);
            let l = layout(k);
            let (x, y) = center(l.save);
            assert_eq!(l.hit(Page::General, x, y, 0, 0, 0), Some(Item::Save));
        }
        assert_eq!(studio_scale(120, gdi::rect(0, 0, 1920, 1040)), 1.25);
    }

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
            assert!(l.modes[0].bottom < l.save.top);
            assert!(l.toggles.last().unwrap().1.bottom < l.save.top);
            let g = Page::General;
            let hit = |x, y| l.hit(g, x, y, 0, 0, 0);
            let (x, y) = center(l.save);
            assert_eq!(hit(x, y), Some(Item::Save));
            let (x, y) = center(l.toggles[0].1);
            assert_eq!(hit(x, y), Some(Item::Toggle(Tog::Caps)));
            let (x, y) = center(l.toggles.last().unwrap().1);
            assert_eq!(hit(x, y), Some(Item::Toggle(Tog::Updates)));
            let (x, y) = center(l.langs[1]);
            assert_eq!(hit(x, y), Some(Item::Lang(false)));
            let (x, y) = center(l.modes[1]);
            assert_eq!(hit(x, y), Some(Item::Mode(SubmitMode::Copy)));
            // Hàng màu nhấn: dưới chế độ nộp, trên chân trang, không tràn sang cột phải.
            assert!(l.accent_label.top >= l.modes[0].bottom);
            assert!(l.accents[8].bottom < l.save.top);
            assert!(l.accents[8].right <= l.toggles[0].1.left);
            for i in [0, 3, 8] {
                let (x, y) = center(l.accents[i]);
                assert_eq!(hit(x, y), Some(Item::Accent(i)));
            }
        }
    }

    #[test]
    fn accent_index_matches_palette() {
        assert_eq!(accent_index(""), 0);
        assert_eq!(accent_index("#123456"), 0);
        assert_eq!(accent_index("#539bf5"), 1);
        assert_eq!(accent_index("#A78BFA"), 3);
        assert_eq!(accent_index("#cdd9e5"), 8);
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
                    &l.prof_up,
                    &l.prof_down,
                    &l.prof_default,
                    &l.pname,
                    &l.papps,
                ])
                .chain(l.row_label.iter())
                .chain(l.row_slot.iter())
                .chain(l.row_kind.iter())
                .chain(l.row_value.iter())
                .chain(l.row_pick.iter())
                .chain(l.lib_cats.iter())
                .chain(l.lib_items.iter())
                .chain([&l.search]);
            for r in all {
                assert!(r.left >= 0 && r.right <= w && r.top >= 0, "{r:?}");
                assert!(r.bottom < l.save.top, "{r:?}");
            }
            // Các cột không chồng nhau.
            assert!(l.prof_rows[0].right < l.pname_label.left);
            assert!(l.row_label[0].right < l.row_slot[0].left);
            assert!(l.row_slot[0].right < l.row_kind[0].left);
            assert!(l.row_kind[0].right < l.row_value[0].left);
            assert!(l.row_value[0].right < l.row_main[0].left);
            assert!(l.row_main[0].right < l.row_pick[0].left);
            // Lịch sử nộp bài nằm trên chân trang.
            assert!(l.hist_rows[HIST_ROWS - 1].bottom < l.save.top);
            assert!(l.lib_cats[0].right < l.lib_items[0].left);
            assert!(l.prof_default.top > l.prof_up.bottom);
            // Link chân trang không đè vùng thông báo.
            assert!(l.export.right < l.status.left);
            // Bốn tab nằm dưới nút đóng và trên nội dung.
            for (i, tab) in l.tabs.iter().enumerate() {
                assert!(tab.left >= 0 && tab.right <= w && tab.top > l.close.bottom);
                assert!(tab.bottom < l.prof_rows[0].top && tab.bottom < l.sections[0].0.top);
                let (x, y) = center(*tab);
                let page = match i {
                    0 => Page::General,
                    1 => Page::Profiles,
                    2 => Page::History,
                    _ => Page::Wheel,
                };
                assert_eq!(l.hit(Page::General, x, y, 0, 0, 0), Some(Item::Tab(page)));
            }
            let p = Page::Profiles;
            // Danh sách đã cuộn 5 dòng → dòng thấy thứ 2 là profile số 7.
            let (x, y) = center(l.prof_rows[2]);
            assert_eq!(l.hit(p, x, y, 5, 0, 0), Some(Item::ProfSel(7)));
            let (x, y) = center(l.row_kind[3]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::RowKind(3)));
            let (x, y) = center(l.row_pick[ROWS - 1]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::RowPick(ROWS - 1)));
            let (x, y) = center(l.prof_down);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::ProfDown));
            let (x, y) = center(l.export);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::Export));
            // Ô nhập không bắt click (EDIT con tự nhận).
            let (x, y) = center(l.row_value[0]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), None);
            // Công tắc của tab Chung không bấm được ở tab Profiles.
            let (x, y) = center(l.toggles[0].1);
            assert_ne!(l.hit(p, x, y, 0, 0, 0), Some(Item::Toggle(Tog::Caps)));
            // Thư viện.
            let lib = Page::Library;
            let (x, y) = center(l.lib_items[1]);
            assert_eq!(l.hit(lib, x, y, 0, 20, 0), Some(Item::LibEntry(21)));
            let (x, y) = center(l.lib_cats[CATS.len()]);
            assert_eq!(l.hit(lib, x, y, 0, 0, 0), Some(Item::LibCat(CATS.len())));
            let (x, y) = center(l.lib_back);
            assert_eq!(l.hit(lib, x, y, 0, 0, 0), Some(Item::LibBack));
            // Cột ★ (thay cánh chính).
            let (x, y) = center(l.row_main[2]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::RowMain(2)));
            // Tab Lịch sử: dòng đã cuộn 4 → dòng thấy thứ 1 là mục số 5.
            let h = Page::History;
            let (x, y) = center(l.tabs[2]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::Tab(Page::History)));
            let (x, y) = center(l.hist_rows[1]);
            assert_eq!(l.hit(h, x, y, 0, 0, 4), Some(Item::HistRow(5)));
            let (x, y) = center(l.open_json);
            assert_eq!(l.hit(h, x, y, 0, 0, 0), Some(Item::HistLog));
        }
    }

    #[test]
    fn profile_slots_follow_visible_order_and_wrap() {
        let order = [2, 0, 5, 1, 4, 6, 7, 3];
        for (i, &index) in order.iter().enumerate() {
            let name = profiles::SLOTS[index];
            assert_eq!(slot_position(&order, name), Some(i));
            assert_eq!(
                next_profile_slot(&order, name),
                profiles::SLOTS[order[(i + 1) % 8]]
            );
        }
        assert_eq!(next_profile_slot(&order, "12"), "history");
        assert_eq!(next_profile_slot(&order, "unknown"), "3h");
    }

    #[test]
    fn wheel_layout_has_separate_targets() {
        for k in [0.8, 1.0, 1.25, 1.5, 2.0] {
            let l = layout(k);
            let (cx, cy, z) = l.pie;
            let edge = pie::DISH_R * z;
            assert!(cx - edge >= 0.0 && cx + edge < l.about.left as f32);
            assert!(cy - edge > l.tabs[0].bottom as f32 && cy + edge < l.save.top as f32);
            for i in 0..8 {
                let (x, y) = geometry::polar(cx, cy, 100.0 * z, Slot::ALL[i].angle());
                assert_eq!(
                    l.hit(Page::Wheel, x as i32, y as i32, 0, 0, 0),
                    Some(Item::Sector(i))
                );
            }
            assert!(l.about.bottom < l.usage_clear.top && l.usage_clear.bottom < l.flick.top);
            assert!(l.flick.bottom < l.save.top);
            let (x, y) = center(l.flick);
            assert_eq!(l.hit(Page::Wheel, x, y, 0, 0, 0), Some(Item::Flick));
            let (x, y) = center(l.open_json);
            assert_eq!(l.hit(Page::Wheel, x, y, 0, 0, 0), Some(Item::WheelReset));
            assert!(l.open_json.right < l.status.left);
        }
    }

    #[test]
    fn scroll_keeps_item_visible() {
        assert_eq!(scroll_into_view(0, 3, 8), 0);
        assert_eq!(scroll_into_view(0, 8, 8), 1);
        assert_eq!(scroll_into_view(5, 2, 8), 2);
        assert_eq!(scroll_into_view(5, 12, 8), 5);
        assert_eq!(scroll_into_view(5, 13, 8), 6);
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
    fn hints_and_labels() {
        assert!(tog_label(Tog::Island, true).contains("Island"));
        assert_eq!(tr(false, "a", "b"), "b");
        assert!(item_hint(Item::RowPick(0), true).is_some());
        assert!(item_hint(Item::Save, true).is_none());
        for vi in [true, false] {
            for i in 0..=theme::ACCENT_PALETTE.len() {
                assert!(item_hint(Item::Accent(i), vi).is_some());
            }
            for slot in Slot::ALL {
                assert!(slice_about(slot, vi).chars().count() < 190, "{slot:?}");
            }
        }
    }
}
