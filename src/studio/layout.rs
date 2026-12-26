//! Bố cục, kiểu mục bấm, gợi ý và hằng số giao diện cho PieWheel Studio.
//! Toàn bộ toạ độ quy về DIP rồi nhân tỉ lệ `k` → `paint` và `hit` luôn đồng bộ tuyệt đối.

use super::folders::FOLDER_ROWS;
use crate::geometry::{self, Slot};
use crate::presets::CATS;
use crate::profiles::{self, CustomAction, Profile};
use crate::submit::SubmitMode;
use crate::theme::{self, Rgba};
use crate::gdi;
use windows::Win32::Foundation::{HWND, RECT};

pub(super) const ID_EDIT: [usize; 3] = [101, 102, 103];
pub(super) const ID_PNAME: usize = 201;
pub(super) const ID_PAPPS: usize = 202;
/// Ô tên nút / giá trị của hàng `i` = `ID_RLABEL + i` / `ID_RVALUE + i`.
pub(super) const ID_RLABEL: usize = 210;
pub(super) const ID_RVALUE: usize = 230;
pub(super) const ID_SEARCH: usize = 301;
/// Ô đường dẫn thư mục / mẫu tên trong `Page::Folders`.
pub(super) const ID_FDIR: usize = 400;
pub(super) const ID_FTMPL: usize = 420;
/// Số hàng hành động sửa được mỗi profile (hàng thừa trong config vẫn giữ nguyên).
pub(super) const ROWS: usize = 7;
/// Số dòng profile nhìn thấy (cuộn chuột / mũi tên để xem thêm).
pub(super) const LIST_ROWS: usize = 8;
/// Tối đa số profile.
pub(super) const MAX_PROFILES: usize = 30;
/// Số dòng thấy được trong thư viện.
pub(super) const LIB_ROWS: usize = 10;
/// Số dòng lịch sử nộp bài hiện cùng lúc.
pub(super) const HIST_ROWS: usize = 9;

// ID ô nhập không được trùng nhau (kiểm lúc biên dịch).
const _: () = assert!(
    ID_RLABEL + ROWS <= ID_RVALUE
        && ID_RVALUE + ROWS <= ID_SEARCH
        && ID_SEARCH < ID_FDIR
        && ID_FDIR + FOLDER_ROWS <= ID_FTMPL
);

/// Kích thước khung (DIP).
pub(super) const W: f32 = 720.0;
pub(super) const CONTENT_TOP: f32 = 110.0;
pub(super) const H: f32 = CONTENT_TOP + 444.0;
pub(super) const PAD: f32 = 24.0;
pub(super) const CANVAS: Rgba = Rgba::hex(0x191d24, 1.0);
pub(super) const BAR: Rgba = Rgba::hex(0x101319, 1.0);
pub(super) const TEXT: Rgba = Rgba::hex(0xf0f4f8, 1.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tog {
    Caps,
    AltRight,
    AltQ,
    Fullscreen,
    Autostart,
    Island,
    Updates,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    Wheel,
    General,
    /// Quy tắc mẫu tên nộp bài theo thư mục (`folder_templates`), trang con của Chung.
    Folders,
    Profiles,
    /// Thư viện hành động cho hàng đang chọn.
    Library,
    /// Lịch sử nộp bài (đọc từ `submissions_log.json`).
    History,
}

pub(super) const TABS: [Page; 4] = [Page::General, Page::Profiles, Page::History, Page::Wheel];

/// Mục bấm được (chuột hoặc bàn phím). Chỉ số danh sách là chỉ số tuyệt đối.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Sector(usize),
    WheelReset,
    Flick,
    /// Bật/tắt vẩy xuyên ra ngoài vành để mở nhanh vòng phụ (Gesture Chaining).
    SubFlick,
    /// Mở trình chỉnh sửa `folder_templates` từ tab Chung.
    FolderRules,
    FolderBrowse(usize),
    FolderDel(usize),
    FolderAdd,
    FolderBack,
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
pub(super) enum Stop {
    Edit(HWND),
    It(Item),
}

pub(super) fn slot_position(order: &[usize; 8], name: &str) -> Option<usize> {
    let index = profiles::slot_of(name)?.index();
    order.iter().position(|&i| i == index)
}

pub(super) fn next_profile_slot(order: &[usize; 8], current: &str) -> &'static str {
    let next = slot_position(order, current).map_or(0, |i| (i + 1) % order.len());
    profiles::SLOTS[order[next]]
}

pub(super) fn kind_label(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(vi, "Phím", "Keys"),
        "url" => "URL",
        "open" => tr(vi, "Mở", "Open"),
        "run" => tr(vi, "Chạy", "Run"),
        _ => "?",
    }
}

/// Gợi ý cách nhập giá trị theo loại (hiện ở chân trang khi ô giá trị đang được gõ).
pub(super) fn kind_hint(kind: &str, vi: bool) -> &'static str {
    match kind {
        "keys" => tr(vi, "Vd: Ctrl+Shift+T, Win+V", "e.g. Ctrl+Shift+T, Win+V"),
        "url" => tr(vi, "Vd: github.com", "e.g. github.com"),
        "open" => tr(
            vi,
            "File / thư mục / shell:Downloads",
            "File, folder, shell:…",
        ),
        _ => tr(
            vi,
            "Lệnh + tham số, {text} {file}",
            "Command + args, {text} {file}",
        ),
    }
}

/// Gợi ý khi rê chuột / di chuyển bàn phím vào mục.
pub(super) fn item_hint(it: Item, vi: bool) -> Option<&'static str> {
    Some(match it {
        Item::FolderRules => tr(
            vi,
            "Đặt mẫu tên nộp bài riêng cho từng thư mục môn học",
            "Configure per-folder submission templates without editing JSON",
        ),
        Item::FolderBrowse(_) => tr(vi, "Chọn thư mục từ Windows", "Browse for folder"),
        Item::FolderDel(_) => tr(vi, "Xóa quy tắc dòng này", "Delete this folder rule"),
        Item::FolderAdd => tr(vi, "Thêm một dòng thư mục mới", "Add a new folder rule row"),
        Item::SubFlick => tr(
            vi,
            "Vẩy xuyên qua vành chính để mở ngay vòng phụ (không chờ 220ms)",
            "Flick past outer ring to chain directly into sub-ring (skip 220ms dwell)",
        ),
        Item::RowPick(_) => tr(
            vi,
            "Chọn từ thư viện ~190 hành động",
            "Pick from ~190 actions",
        ),
        Item::RowSlot(_) => tr(vi, "Bấm để đổi cánh hiện chip", "Click to change slot"),
        Item::RowKind(_) => tr(vi, "Bấm để đổi loại hành động", "Click to change kind"),
        Item::RowMain(_) => tr(
            vi,
            "★ = thay luôn cánh chính bằng hành động này",
            "★ = replace the main petal with this action",
        ),
        Item::ProfUp | Item::ProfDown => tr(vi, "Đổi thứ tự profile", "Reorder profile"),
        Item::ProfDefault => tr(vi, "Dùng khi app không khớp", "Used when no app matches"),
        Item::Import => tr(
            vi,
            "Nhập profile từ file .json",
            "Import profiles from .json",
        ),
        Item::Export => tr(vi, "Xuất ra .json để sao lưu", "Export to .json backup"),
        Item::ProfSel(_) => tr(vi, "↑↓ để chọn profile", "↑↓ to pick a profile"),
        Item::LibCat(_) => tr(vi, "↑↓ để đổi nhóm", "↑↓ to change group"),
        Item::LibEntry(_) => tr(vi, "Enter để gắn vào hàng", "Enter to assign"),
        Item::HistRow(_) => tr(
            vi,
            "Bấm để mở thư mục, chọn sẵn file đã nộp",
            "Click to show the file in Explorer",
        ),
        Item::Toggle(Tog::Updates) => tr(
            vi,
            "1 lần/ngày, chỉ tải bản chính thức (SHA-256)",
            "Once a day, official builds only (SHA-256)",
        ),
        _ => return None,
    })
}

/// Hàng mới / hàng trống: mặc định cánh 6h, loại URL.
pub(super) fn blank_action() -> CustomAction {
    CustomAction {
        slot: "6h".into(),
        kind: "url".into(),
        ..Default::default()
    }
}

/// Bản sao để sửa: đủ `ROWS` hàng (hàng trống bị bỏ khi lưu).
pub(super) fn padded(list: &[Profile]) -> Vec<Profile> {
    let mut v = list.to_vec();
    if v.is_empty() {
        v.push(Profile {
            name: "Profile 1".into(),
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
pub(super) fn accent_index(hex: &str) -> usize {
    theme::parse_hex(hex)
        .and_then(|c| theme::ACCENT_PALETTE.iter().position(|&p| p == c))
        .map_or(0, |i| i + 1)
}

pub(super) fn tr(vi: bool, v: &'static str, e: &'static str) -> &'static str {
    if vi {
        v
    } else {
        e
    }
}

pub(super) fn tog_label(t: Tog, vi: bool) -> &'static str {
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
        Tog::Updates => tr(vi, "Tự động cập nhật", "Auto-update"),
    }
}

/// Dời `top` để `i` nằm trong `rows` dòng đang thấy.
pub(super) fn scroll_into_view(top: usize, i: usize, rows: usize) -> usize {
    if i < top {
        i
    } else if i >= top + rows {
        i + 1 - rows
    } else {
        top
    }
}

pub(super) fn studio_scale(dpi: u32, work: RECT) -> f32 {
    let k = dpi.max(96) as f32 / 96.0;
    if work.right <= work.left || work.bottom <= work.top {
        return k;
    }
    k.min((work.right - work.left) as f32 / W)
        .min((work.bottom - work.top) as f32 / H)
}

/// Bố cục tính sẵn (pixel vật lý) — `paint` và `hit` dùng chung.
pub(super) struct Layout {
    pub title: RECT,
    pub close: RECT,
    pub sections: [(RECT, &'static str, &'static str); 3],
    pub field_labels: [RECT; 3],
    pub fields: [RECT; 3],
    pub folder_rules_btn: RECT,
    pub hint: RECT,
    pub preview: RECT,
    pub mode_label: RECT,
    pub modes: [RECT; 2],
    pub toggles: Vec<(Tog, RECT)>,
    pub lang_label: RECT,
    pub langs: [RECT; 2],
    pub accent_label: RECT,
    pub accents: [RECT; 9],
    pub separator: RECT,
    pub open_json: RECT,
    pub cancel: RECT,
    pub save: RECT,
    pub status: RECT,
    // Thanh tab dưới tiêu đề.
    pub tabs: [RECT; 4],
    pub sectors: [RECT; 8],
    pub flick: RECT,
    pub sub_flick: RECT,
    // Trang con Mẫu theo thư mục (`folder_templates`).
    pub folder_title: RECT,
    pub folder_sub: RECT,
    pub folder_head: [RECT; 2],
    pub folder_dir: [RECT; FOLDER_ROWS],
    pub folder_tmpl: [RECT; FOLDER_ROWS],
    pub folder_browse: [RECT; FOLDER_ROWS],
    pub folder_del: [RECT; FOLDER_ROWS],
    pub folder_add: RECT,
    pub folder_preview: RECT,
    // Tab Profiles.
    pub prof_rows: [RECT; LIST_ROWS],
    pub prof_add: RECT,
    pub prof_del: RECT,
    pub prof_up: RECT,
    pub prof_down: RECT,
    pub prof_default: RECT,
    pub pname_label: RECT,
    pub pname: RECT,
    pub papps_label: RECT,
    pub papps: RECT,
    pub papps_hint: RECT,
    pub row_head: [RECT; 5],
    pub row_label: [RECT; ROWS],
    pub row_slot: [RECT; ROWS],
    pub row_kind: [RECT; ROWS],
    pub row_value: [RECT; ROWS],
    pub row_main: [RECT; ROWS],
    pub row_pick: [RECT; ROWS],
    pub import: RECT,
    pub export: RECT,
    // Thư viện.
    pub search_label: RECT,
    pub search: RECT,
    pub lib_cats: [RECT; CATS.len() + 1],
    pub lib_items: [RECT; LIB_ROWS],
    pub lib_back: RECT,
    // Lịch sử nộp bài.
    pub hist_rows: [RECT; HIST_ROWS],
}

pub(super) fn layout(k: f32) -> Layout {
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
        (dx, 100.0),
        (dx + 104.0, 52.0),
        (dx + 160.0, 58.0),
        (dx + 222.0, W - PAD - dx - 222.0 - 68.0),
        (W - PAD - 62.0, 26.0),
        (W - PAD - 32.0, 32.0),
    ];
    let cell = |c: usize, y: f32, h: f32| r(cols[c].0, y, cols[c].1, h);
    let half = lw / 2.0 - 2.0;
    // Thư viện: nhóm bên trái (rộng 132), danh sách bên phải.
    let (cx, cw) = (dx, 132.0);
    let (ix, iw) = (dx + cw + 8.0, W - PAD - dx - cw - 8.0);
    // Trang con Mẫu thư mục (`folder_templates`).
    let fy = |i: usize| 132.0 + i as f32 * 38.0;
    let (fdir_w, ftmpl_x, ftmpl_w) = (324.0, PAD + 332.0, 268.0);
    let (fbr_x, fdel_x) = (W - PAD - 64.0, W - PAD - 30.0);

    Layout {
        title: rect(PAD + 36.0, 10.0, 250.0, 32.0),
        close: rect(W - 16.0 - 34.0, 9.0, 34.0, 34.0),
        sections: [
            (r(lx, 62.0, col, 20.0), "Nộp bài", "Submission"),
            (r(rx, 62.0, col, 20.0), "Mở vòng chọn", "Activation"),
            (r(rx, 240.0, col, 20.0), "Hệ thống", "System"),
        ],
        field_labels: [fl0, fl1, fl2],
        fields: [f0, f1, f2],
        folder_rules_btn: r(lx + col - 144.0, 88.0 + 2.0 * 62.0 - 2.0, 144.0, 20.0),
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
        tabs: std::array::from_fn(|i| rect(PAD + i as f32 * tab_w, 52.0, tab_w, 40.0)),
        sectors: std::array::from_fn(|i| {
            let (x, y) = geometry::polar(0.0, 0.0, 1.0, Slot::ALL[i].angle());
            r(
                W / 2.0 + 216.0 * x - 71.0,
                240.0 + 124.0 * y - 24.0,
                142.0,
                48.0,
            )
        }),
        flick: r(W / 2.0 - 120.0, 398.0, 240.0, 30.0),
        sub_flick: r(W / 2.0 + 128.0, 398.0, W - PAD - (W / 2.0 + 128.0), 30.0),
        folder_title: r(PAD, 62.0, W - PAD * 2.0, 22.0),
        folder_sub: r(PAD, 86.0, W - PAD * 2.0, 18.0),
        folder_head: [r(PAD, 110.0, fdir_w, 18.0), r(ftmpl_x, 110.0, ftmpl_w, 18.0)],
        folder_dir: std::array::from_fn(|i| r(PAD, fy(i), fdir_w, 32.0)),
        folder_tmpl: std::array::from_fn(|i| r(ftmpl_x, fy(i), ftmpl_w, 32.0)),
        folder_browse: std::array::from_fn(|i| r(fbr_x, fy(i), 30.0, 32.0)),
        folder_del: std::array::from_fn(|i| r(fdel_x, fy(i), 30.0, 32.0)),
        folder_add: r(PAD, 368.0, 148.0, 30.0),
        folder_preview: r(PAD + 160.0, 368.0, W - PAD * 2.0 - 160.0, 30.0),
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
    /// `list_top` / `lib_top` / `hist_top` = dòng đầu đang hiện của các danh sách có cuộn.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn hit(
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
                } else if c(&self.sub_flick) {
                    Some(Item::SubFlick)
                } else {
                    at(&self.sectors).map(Item::Sector)
                }
            }
            Page::Folders => {
                if c(&self.lib_back) {
                    Some(Item::FolderBack)
                } else if c(&self.folder_add) {
                    Some(Item::FolderAdd)
                } else if let Some(i) = at(&self.folder_browse) {
                    Some(Item::FolderBrowse(i))
                } else {
                    at(&self.folder_del).map(Item::FolderDel)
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
                } else if c(&self.folder_rules_btn) {
                    Some(Item::FolderRules)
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

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(l.modes[0].bottom < l.separator.top);
            assert!(l.toggles.last().unwrap().1.bottom < l.separator.top);
            let g = Page::General;
            let hit = |x, y| l.hit(g, x, y, 0, 0, 0);
            let (x, y) = center(l.save);
            assert_eq!(hit(x, y), Some(Item::Save));
            let (x, y) = center(l.folder_rules_btn);
            assert_eq!(hit(x, y), Some(Item::FolderRules));
            assert!(l.folder_rules_btn.bottom <= l.fields[2].top);
            let (x, y) = center(l.toggles[0].1);
            assert_eq!(hit(x, y), Some(Item::Toggle(Tog::Caps)));
            let (x, y) = center(l.toggles.last().unwrap().1);
            assert_eq!(hit(x, y), Some(Item::Toggle(Tog::Updates)));
            let (x, y) = center(l.langs[1]);
            assert_eq!(hit(x, y), Some(Item::Lang(false)));
            let (x, y) = center(l.modes[1]);
            assert_eq!(hit(x, y), Some(Item::Mode(SubmitMode::Copy)));
            assert!(l.accent_label.top >= l.modes[0].bottom);
            assert!(l.accents[8].bottom < l.separator.top);
            assert!(l.accents[8].right <= l.toggles[0].1.left);
            for i in [0, 3, 8] {
                let (x, y) = center(l.accents[i]);
                assert_eq!(hit(x, y), Some(Item::Accent(i)));
            }
        }
    }

    #[test]
    fn folders_page_layout_fits_and_hits() {
        for k in [1.0f32, 1.25, 1.5, 2.0] {
            let l = layout(k);
            let w = (W * k).round() as i32;
            for i in 0..FOLDER_ROWS {
                assert!(l.folder_dir[i].right < l.folder_tmpl[i].left);
                assert!(l.folder_tmpl[i].right < l.folder_browse[i].left);
                assert!(l.folder_browse[i].right < l.folder_del[i].left);
                assert!(l.folder_del[i].right <= w);
                assert!(l.folder_dir[i].bottom < l.folder_add.top);
                let (bx, by) = center(l.folder_browse[i]);
                assert_eq!(
                    l.hit(Page::Folders, bx, by, 0, 0, 0),
                    Some(Item::FolderBrowse(i))
                );
                let (dx, dy) = center(l.folder_del[i]);
                assert_eq!(
                    l.hit(Page::Folders, dx, dy, 0, 0, 0),
                    Some(Item::FolderDel(i))
                );
            }
            assert!(l.folder_add.bottom < l.separator.top);
            let (ax, ay) = center(l.folder_add);
            assert_eq!(l.hit(Page::Folders, ax, ay, 0, 0, 0), Some(Item::FolderAdd));
            let (kx, ky) = center(l.lib_back);
            assert_eq!(l.hit(Page::Folders, kx, ky, 0, 0, 0), Some(Item::FolderBack));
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
                assert!(r.bottom < l.separator.top, "{r:?}");
            }
            assert!(l.prof_rows[0].right < l.pname_label.left);
            assert!(l.row_label[0].right < l.row_slot[0].left);
            assert!(l.row_slot[0].right < l.row_kind[0].left);
            assert!(l.row_kind[0].right < l.row_value[0].left);
            assert!(l.row_value[0].right < l.row_main[0].left);
            assert!(l.row_main[0].right < l.row_pick[0].left);
            assert!(l.hist_rows[HIST_ROWS - 1].bottom < l.separator.top);
            assert!(l.lib_cats[0].right < l.lib_items[0].left);
            assert!(l.prof_default.top > l.prof_up.bottom);
            assert!(l.export.right < l.status.left);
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
            let (x, y) = center(l.row_value[0]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), None);
            let (x, y) = center(l.toggles[0].1);
            assert_ne!(l.hit(p, x, y, 0, 0, 0), Some(Item::Toggle(Tog::Caps)));
            let lib = Page::Library;
            let (x, y) = center(l.lib_items[1]);
            assert_eq!(l.hit(lib, x, y, 0, 20, 0), Some(Item::LibEntry(21)));
            let (x, y) = center(l.lib_cats[CATS.len()]);
            assert_eq!(l.hit(lib, x, y, 0, 0, 0), Some(Item::LibCat(CATS.len())));
            let (x, y) = center(l.lib_back);
            assert_eq!(l.hit(lib, x, y, 0, 0, 0), Some(Item::LibBack));
            let (x, y) = center(l.row_main[2]);
            assert_eq!(l.hit(p, x, y, 0, 0, 0), Some(Item::RowMain(2)));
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
            for (i, &r) in l.sectors.iter().enumerate() {
                assert!(r.top > l.sections[0].0.bottom && r.bottom < l.flick.top);
                assert!(r.left >= 0 && r.right <= (W * k).round() as i32);
                for other in &l.sectors[..i] {
                    assert!(
                        r.bottom < other.top
                            || r.top > other.bottom
                            || r.right < other.left
                            || r.left > other.right
                    );
                }
                let (x, y) = center(r);
                assert_eq!(l.hit(Page::Wheel, x, y, 0, 0, 0), Some(Item::Sector(i)));
            }
            let (x, y) = center(l.flick);
            assert_eq!(l.hit(Page::Wheel, x, y, 0, 0, 0), Some(Item::Flick));
            let (sx, sy) = center(l.sub_flick);
            assert_eq!(l.hit(Page::Wheel, sx, sy, 0, 0, 0), Some(Item::SubFlick));
            assert!(l.flick.right < l.sub_flick.left);
            assert!(l.sub_flick.right <= (W * k).round() as i32);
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
        assert!(item_hint(Item::FolderRules, true).is_some());
        assert!(item_hint(Item::SubFlick, false).is_some());
        assert!(item_hint(Item::Save, true).is_none());
    }
}
