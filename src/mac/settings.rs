//! Cửa sổ Cài đặt (Studio) trên macOS: Chung · Nộp bài · Profiles.
//! Layout cố định 2 cột (view lật trục y cho dễ xếp từ trên xuống).

use super::ffi::*;
use crate::config::AppConfig;
use crate::macplan;
use crate::profiles::{self, CustomAction, Profile};
use crate::submit::SubmitMode;
use crate::theme;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

const W: f64 = 1010.0;
const H: f64 = 560.0;
/// Số hàng hành động hiện được cho 1 profile.
pub const MAX_ROWS: usize = 10;
const ROW_H: f64 = 30.0;

// Tag nút.
const T_SAVE: isize = 1;
const T_CANCEL: isize = 2;
const T_ADD_ROW: isize = 3;
const T_PROFILE: isize = 4;
const T_ADD_PROFILE: isize = 5;
const T_DEL_PROFILE: isize = 6;
const T_PREVIEW: isize = 7;
const T_QUIT: isize = 8;
const T_FOLDER: isize = 9;
const T_DEL_ROW: isize = 100;

struct RowCtl {
    label: Id,
    slot: Id,
    kind: Id,
    value: Id,
    main: Id,
}

struct Settings {
    win: Id,
    target: Id,
    /// Bản nháp đang sửa (chỉ ghi khi bấm Lưu).
    cfg: AppConfig,
    profile: usize,
    lang: Id,
    hotkey: Id,
    accent: Id,
    autostart: Id,
    updates: Id,
    hide_icon: Id,
    island: Id,
    mssv: Id,
    hoten: Id,
    tmpl: Id,
    mode: Id,
    maxmb: Id,
    preview: Id,
    status: Id,
    pbox: Id,
    prof_popup: Id,
    pname: Id,
    apps: Id,
    rows: Vec<RowCtl>,
}

thread_local! {
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);

/// Kiểm tra an toàn từ thread nền (vd auto-update) xem cửa sổ Cài đặt có đang mở không.
pub fn is_open_atomic() -> bool {
    SETTINGS_OPEN.load(Ordering::Acquire)
}

extern "C" fn settings_will_close(_this: Id, _s: Sel, _note: Id) {
    SETTINGS_OPEN.store(false, Ordering::Release);
}

// ---------------------------------------------------------------------------
// Control helpers
// ---------------------------------------------------------------------------

unsafe fn add(parent: Id, v: Id, x: f64, y: f64, w: f64, h: f64) -> Id {
    let _: () = send1(v, "setFrame:", CGRect::new(x, y, w, h));
    let _: () = send1(parent, "addSubview:", v);
    v
}

unsafe fn label(parent: Id, text: &str, x: f64, y: f64, w: f64, bold: bool) -> Id {
    let l: Id = send1(cls("NSTextField"), "labelWithString:", ns_string(text));
    if bold {
        let f: Id = send1(cls("NSFont"), "boldSystemFontOfSize:", 13.0f64);
        let _: () = send1(l, "setFont:", f);
    }
    add(parent, l, x, y + 4.0, w, 18.0)
}

unsafe fn field(parent: Id, text: &str, placeholder: &str, x: f64, y: f64, w: f64) -> Id {
    let f: Id = send(send(cls("NSTextField"), "alloc"), "init");
    let _: () = send1(f, "setStringValue:", ns_string(text));
    let _: () = send1(f, "setPlaceholderString:", ns_string(placeholder));
    let _: () = send1(f, "setUsesSingleLineMode:", YES);
    add(parent, f, x, y, w, 24.0);
    let _: () = send(f, "release");
    f
}

#[allow(clippy::too_many_arguments)]
unsafe fn popup(
    parent: Id,
    items: &[String],
    sel: usize,
    x: f64,
    y: f64,
    w: f64,
    target: Id,
    tag: isize,
) -> Id {
    let p: Id = send2(
        send(cls("NSPopUpButton"), "alloc"),
        "initWithFrame:pullsDown:",
        CGRect::new(x, y, w, 26.0),
        NO,
    );
    for it in items {
        let _: () = send1(p, "addItemWithTitle:", ns_string(it));
    }
    if sel < items.len() {
        let _: () = send1(p, "selectItemAtIndex:", sel as isize);
    }
    if tag != 0 {
        let _: () = send1(p, "setTarget:", target);
        let _: () = send1(p, "setAction:", sel_of("act:"));
        let _: () = send1(p, "setTag:", tag);
    }
    let _: () = send1(parent, "addSubview:", p);
    let _: () = send(p, "release");
    p
}

fn sel_of(s: &str) -> Sel {
    sel(s)
}

unsafe fn checkbox(parent: Id, title: &str, on: bool, x: f64, y: f64, w: f64) -> Id {
    let b: Id = send3(
        cls("NSButton"),
        "checkboxWithTitle:target:action:",
        ns_string(title),
        NIL,
        std::ptr::null_mut::<c_void>(),
    );
    let _: () = send1(b, "setState:", if on { 1isize } else { 0 });
    add(parent, b, x, y + 2.0, w, 22.0)
}

unsafe fn button(parent: Id, title: &str, x: f64, y: f64, w: f64, target: Id, tag: isize) -> Id {
    let b: Id = send3(
        cls("NSButton"),
        "buttonWithTitle:target:action:",
        ns_string(title),
        target,
        sel_of("act:"),
    );
    let _: () = send1(b, "setTag:", tag);
    add(parent, b, x, y, w, 28.0)
}

fn get_str(f: Id) -> String {
    unsafe { from_ns_string(send(f, "stringValue")) }
}
fn get_idx(p: Id) -> usize {
    let i: isize = unsafe { send(p, "indexOfSelectedItem") };
    i.max(0) as usize
}
fn get_on(c: Id) -> bool {
    let s: isize = unsafe { send(c, "state") };
    s != 0
}
fn set_text(f: Id, s: &str) {
    unsafe {
        let _: () = send1(f, "setStringValue:", ns_string(s));
    }
}

// ---------------------------------------------------------------------------
// Dữ liệu ↔ điều khiển
// ---------------------------------------------------------------------------

fn kind_labels(vi: bool) -> Vec<String> {
    profiles::KINDS
        .iter()
        .map(|k| {
            match (*k, vi) {
                ("keys", true) => "Phím tắt",
                ("keys", false) => "Keys",
                ("url", _) => "URL",
                ("open", true) => "Mở app/file",
                ("open", false) => "Open",
                (_, true) => "Chạy lệnh",
                (_, false) => "Run",
            }
            .to_string()
        })
        .collect()
}

/// Đọc bảng hành động của profile đang mở vào bản nháp.
fn harvest_profile(s: &mut Settings) {
    let Some(p) = s.cfg.profiles.get_mut(s.profile) else {
        return;
    };
    p.name = get_str(s.pname).trim().to_string();
    p.apps = profiles::parse_apps(&get_str(s.apps));
    for (i, r) in s.rows.iter().enumerate() {
        let Some(a) = p.actions.get_mut(i) else { break };
        a.label = get_str(r.label);
        a.slot = profiles::SLOTS[get_idx(r.slot).min(5)].to_string();
        a.kind = profiles::KINDS[get_idx(r.kind).min(3)].to_string();
        a.value = get_str(r.value);
        a.main = get_on(r.main);
    }
    // Mỗi cánh chỉ 1 hàng ★ (hàng trên thắng).
    let mut seen = [false; 6];
    for a in p.actions.iter_mut() {
        if let Some(sl) = profiles::slot_of(&a.slot) {
            if a.main {
                if seen[sl.index()] {
                    a.main = false;
                }
                seen[sl.index()] = true;
            }
        }
    }
}

/// Đọc mọi ô vào bản nháp.
fn harvest(s: &mut Settings) {
    harvest_profile(s);
    let c = &mut s.cfg;
    c.language = if get_idx(s.lang) == 1 { "en" } else { "vi" }.into();
    c.mac_hotkey = macplan::HOTKEYS[get_idx(s.hotkey).min(macplan::HOTKEYS.len() - 1)].into();
    c.accent_color = match get_idx(s.accent) {
        0 => String::new(),
        i => format!("#{:06x}", theme::ACCENT_PALETTE[(i - 1).min(7)]),
    };
    c.check_updates = get_on(s.updates);
    c.mac_hide_icon = get_on(s.hide_icon);
    c.island_hud = get_on(s.island);
    c.mssv = get_str(s.mssv).trim().to_string();
    c.ho_ten = get_str(s.hoten).trim().to_string();
    let t = get_str(s.tmpl);
    c.submit_template = if t.trim().is_empty() {
        "{MSSV}_{HoTen}".into()
    } else {
        t.trim().to_string()
    };
    c.submit_mode = if get_idx(s.mode) == 1 {
        SubmitMode::Copy
    } else {
        SubmitMode::Rename
    };
    c.submit_max_mb = get_str(s.maxmb).trim().parse().unwrap_or(c.submit_max_mb);
    c.active_profile = s.profile.min(c.profiles.len().saturating_sub(1));
}

fn update_preview(s: &Settings) {
    let vi = s.cfg.is_vi();
    let text = match crate::submit_pro::preview_name(&s.cfg) {
        Some(n) => format!("{} {n}.docx", if vi { "Ví dụ:" } else { "Example:" }),
        None => if vi {
            "Nhập MSSV để xem tên mẫu"
        } else {
            "Enter your student ID to preview"
        }
        .into(),
    };
    set_text(s.preview, &text);
}

/// Vẽ lại phần Profiles (sau khi đổi profile / thêm / xoá hàng).
unsafe fn build_profiles(s: &mut Settings) {
    let vi = s.cfg.is_vi();
    let tr = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    let pb = s.pbox;
    let empty: Id = send(cls("NSArray"), "array");
    let _: () = send1(pb, "setSubviews:", empty);
    s.rows.clear();
    let names: Vec<String> = s.cfg.profiles.iter().map(|p| p.name.clone()).collect();
    label(pb, &tr("Profiles", "Profiles"), 0.0, 0.0, 200.0, true);
    s.prof_popup = popup(pb, &names, s.profile, 0.0, 28.0, 200.0, s.target, T_PROFILE);
    button(
        pb,
        &tr("+ Profile", "+ Profile"),
        208.0,
        27.0,
        100.0,
        s.target,
        T_ADD_PROFILE,
    );
    button(
        pb,
        &tr("Xoá profile", "Delete"),
        312.0,
        27.0,
        100.0,
        s.target,
        T_DEL_PROFILE,
    );
    let p = s.cfg.profiles.get(s.profile).cloned().unwrap_or_default();
    label(pb, &tr("Tên", "Name"), 0.0, 62.0, 90.0, false);
    s.pname = field(pb, &p.name, "", 96.0, 62.0, 200.0);
    label(
        pb,
        &tr("Tự bật cho app", "Auto for apps"),
        0.0,
        94.0,
        96.0,
        false,
    );
    s.apps = field(
        pb,
        &p.apps.join(", "),
        "com.apple.Safari, Safari",
        96.0,
        94.0,
        404.0,
    );
    let y0 = 132.0;
    let heads = [
        (tr("Tên nút", "Label"), 0.0),
        (tr("Cánh", "Petal"), 112.0),
        (tr("Loại", "Kind"), 184.0),
        (tr("Giá trị", "Value"), 296.0),
        ("★".to_string(), 444.0),
    ];
    for (h, x) in heads {
        label(pb, &h, x, y0, 100.0, true);
    }
    let slots: Vec<String> = profiles::SLOTS.iter().map(|x| x.to_string()).collect();
    let kinds = kind_labels(vi);
    for (i, a) in p.actions.iter().take(MAX_ROWS).enumerate() {
        let y = y0 + 24.0 + i as f64 * ROW_H;
        let si = profiles::SLOTS
            .iter()
            .position(|x| x.eq_ignore_ascii_case(&a.slot))
            .unwrap_or(0);
        let ki = profiles::KINDS
            .iter()
            .position(|x| *x == a.kind)
            .unwrap_or(0);
        let row = RowCtl {
            label: field(pb, &a.label, "", 0.0, y, 106.0),
            slot: popup(pb, &slots, si, 110.0, y - 1.0, 70.0, NIL, 0),
            kind: popup(pb, &kinds, ki, 182.0, y - 1.0, 110.0, NIL, 0),
            value: field(
                pb,
                &a.value,
                "https://… · Cmd+Shift+T · Calculator",
                296.0,
                y,
                140.0,
            ),
            main: checkbox(pb, "", a.main, 446.0, y, 24.0),
        };
        button(
            pb,
            "✕",
            470.0,
            y - 2.0,
            32.0,
            s.target,
            T_DEL_ROW + i as isize,
        );
        s.rows.push(row);
    }
    let yb = y0 + 24.0 + p.actions.len().min(MAX_ROWS) as f64 * ROW_H + 4.0;
    if p.actions.len() < MAX_ROWS {
        button(
            pb,
            &tr("+ Thêm hành động", "+ Add action"),
            0.0,
            yb,
            160.0,
            s.target,
            T_ADD_ROW,
        );
    }
    label(
        pb,
        &tr(
            "★ = thay hành động chính của cánh · trống = chip trong vòng phụ",
            "★ = replaces the petal's main action · otherwise a chip",
        ),
        0.0,
        yb + 34.0,
        500.0,
        false,
    );
}

unsafe fn build(win: Id, target: Id, cfg: AppConfig) -> Settings {
    let vi = cfg.is_vi();
    let tr = |v: &str, e: &str| if vi { v.to_string() } else { e.to_string() };
    let flip = make_class(
        "PWFlipView",
        "NSView",
        &[("isFlipped", flip_yes as *const c_void, "c@:")],
    );
    let root: Id = send1(
        send(flip, "alloc"),
        "initWithFrame:",
        CGRect::new(0.0, 0.0, W, H),
    );
    let _: () = send1(win, "setContentView:", root);
    let _: () = send(root, "release");

    // Cột trái: Chung.
    let (x, lw, cx) = (24.0, 150.0, 180.0);
    let mut y = 20.0;
    label(root, &tr("Chung", "General"), x, y, 200.0, true);
    y += 30.0;
    label(root, &tr("Ngôn ngữ", "Language"), x, y, lw, false);
    let lang = popup(
        root,
        &["Tiếng Việt".into(), "English".into()],
        if vi { 0 } else { 1 },
        cx,
        y,
        220.0,
        NIL,
        0,
    );
    y += ROW_H;
    label(root, &tr("Giữ phím để mở", "Hold to open"), x, y, lw, false);
    let hk: Vec<String> = macplan::HOTKEYS
        .iter()
        .map(|h| macplan::hotkey_label(h))
        .collect();
    let hsel = macplan::HOTKEYS
        .iter()
        .position(|h| h.eq_ignore_ascii_case(&cfg.mac_hotkey))
        .unwrap_or(0);
    let hotkey = popup(root, &hk, hsel, cx, y, 220.0, NIL, 0);
    y += ROW_H;
    label(root, &tr("Màu nhấn", "Accent color"), x, y, lw, false);
    let names = [
        ("Mặc định", "Default"),
        ("Xanh dương", "Blue"),
        ("Tím", "Purple"),
        ("Hồng", "Pink"),
        ("Đỏ", "Red"),
        ("Cam", "Orange"),
        ("Vàng", "Yellow"),
        ("Xanh lá", "Green"),
        ("Xanh ngọc", "Teal"),
    ];
    let acc: Vec<String> = names.iter().map(|(v, e)| tr(v, e)).collect();
    let asel = theme::parse_hex(&cfg.accent_color)
        .and_then(|c| theme::ACCENT_PALETTE.iter().position(|x| *x == c))
        .map(|i| i + 1)
        .unwrap_or(0);
    let accent = popup(root, &acc, asel, cx, y, 220.0, NIL, 0);
    y += ROW_H + 2.0;
    let autostart = checkbox(
        root,
        &tr("Khởi động cùng máy", "Launch at login"),
        super::app::autostart_enabled(),
        cx,
        y,
        260.0,
    );
    y += 26.0;
    let updates = checkbox(
        root,
        &tr("Báo khi có bản mới", "Notify about updates"),
        cfg.check_updates,
        cx,
        y,
        260.0,
    );
    y += 26.0;
    let hide_icon = checkbox(
        root,
        &tr(
            "Ẩn icon thanh menu (mở lại app → Cài đặt)",
            "Hide menu bar icon (reopen app → Settings)",
        ),
        cfg.mac_hide_icon,
        cx,
        y,
        300.0,
    );
    y += 26.0;
    let island = checkbox(
        root,
        &tr(
            "Thông báo kiểu Island (mép trên màn hình)",
            "Island-style notices (top of screen)",
        ),
        cfg.island_hud,
        cx,
        y,
        300.0,
    );

    // Cột trái: Nộp bài.
    y += 44.0;
    label(
        root,
        &tr(
            "Nộp bài (cánh 6h trong Finder)",
            "Submit (6 o'clock petal in Finder)",
        ),
        x,
        y,
        400.0,
        true,
    );
    y += 30.0;
    label(root, "MSSV", x, y, lw, false);
    let mssv = field(root, &cfg.mssv, "SV001", cx, y, 220.0);
    y += ROW_H;
    label(root, &tr("Họ tên", "Full name"), x, y, lw, false);
    let hoten = field(root, &cfg.ho_ten, "Nguyễn Văn A", cx, y, 220.0);
    y += ROW_H;
    label(root, &tr("Mẫu tên", "Name template"), x, y, lw, false);
    let tmpl = field(root, &cfg.submit_template, "{MSSV}_{HoTen}", cx, y, 220.0);
    button(
        root,
        &tr("Xem", "Preview"),
        cx + 226.0,
        y - 2.0,
        60.0,
        target,
        T_PREVIEW,
    );
    y += ROW_H;
    let preview = label(root, "", cx, y - 4.0, 300.0, false);
    y += 22.0;
    label(root, &tr("Cách nộp", "Mode"), x, y, lw, false);
    let modes = [
        tr("Đổi tên (cất bản cũ vào _DaNop)", "Rename (old → _DaNop)"),
        tr("Tạo bản sao vào NopBai/", "Copy into NopBai/"),
    ];
    let mode = popup(
        root,
        &modes,
        if cfg.submit_mode == SubmitMode::Copy {
            1
        } else {
            0
        },
        cx,
        y,
        260.0,
        NIL,
        0,
    );
    y += ROW_H;
    label(
        root,
        &tr("Giới hạn (MB, 0 = không)", "Size limit (MB, 0 = none)"),
        x,
        y,
        lw + 10.0,
        false,
    );
    let maxmb = field(root, &cfg.submit_max_mb.to_string(), "20", cx, y, 80.0);

    // Cột phải: Profiles.
    let pbox: Id = send1(
        send(flip, "alloc"),
        "initWithFrame:",
        CGRect::new(460.0, 20.0, 510.0, H - 80.0),
    );
    let _: () = send1(root, "addSubview:", pbox);
    let _: () = send(pbox, "release");

    // Chân: trạng thái + nút.
    let status = label(root, "", 24.0, H - 44.0, 300.0, false);
    // Khi icon thanh menu đang ẩn, đây là lối duy nhất để mở thư mục dữ liệu / thoát.
    button(
        root,
        &tr("Thư mục dữ liệu", "Data folder"),
        W - 540.0,
        H - 48.0,
        150.0,
        target,
        T_FOLDER,
    );
    button(
        root,
        &tr("Thoát PieWheel", "Quit PieWheel"),
        W - 380.0,
        H - 48.0,
        150.0,
        target,
        T_QUIT,
    );
    button(
        root,
        &tr("Hủy", "Cancel"),
        W - 220.0,
        H - 48.0,
        96.0,
        target,
        T_CANCEL,
    );
    let save = button(
        root,
        &tr("Lưu", "Save"),
        W - 116.0,
        H - 48.0,
        96.0,
        target,
        T_SAVE,
    );
    let _: () = send1(save, "setKeyEquivalent:", ns_string("\r"));

    let profile = cfg.active_profile.min(cfg.profiles.len().saturating_sub(1));
    let mut s = Settings {
        win,
        target,
        cfg,
        profile,
        lang,
        hotkey,
        accent,
        autostart,
        updates,
        hide_icon,
        island,
        mssv,
        hoten,
        tmpl,
        mode,
        maxmb,
        preview,
        status,
        pbox,
        prof_popup: NIL,
        pname: NIL,
        apps: NIL,
        rows: Vec::new(),
    };
    if s.cfg.profiles.is_empty() {
        s.cfg.profiles = profiles::defaults();
    }
    build_profiles(&mut s);
    update_preview(&s);
    s
}

extern "C" fn flip_yes(_: Id, _: Sel) -> Bool {
    YES
}

extern "C" fn settings_act(_this: Id, _s: Sel, sender: Id) {
    let tag: isize = unsafe { send(sender, "tag") };
    on_act(tag);
}

fn on_act(tag: isize) {
    let mut close = false;
    let mut saved: Option<(AppConfig, bool)> = None;
    SETTINGS.with(|st| {
        let Ok(mut g) = st.try_borrow_mut() else {
            return;
        };
        let Some(s) = g.as_mut() else { return };
        let vi = s.cfg.is_vi();
        unsafe {
            match tag {
                T_SAVE => {
                    harvest(s);
                    let list = profiles::clean(&s.cfg.profiles);
                    match profiles::validate(&list, vi) {
                        Err((i, msg)) => {
                            s.profile = i;
                            build_profiles(s);
                            set_text(s.status, &format!("⚠ {}: {msg}", s.cfg.profiles[i].name));
                        }
                        Ok(()) => {
                            s.cfg.profiles = list;
                            match crate::config::save_config(&s.cfg) {
                                Ok(()) => {
                                    saved = Some((s.cfg.clone(), get_on(s.autostart)));
                                    close = true;
                                }
                                Err(e) => set_text(s.status, &format!("⚠ {e}")),
                            }
                        }
                    }
                }
                T_CANCEL => close = true,
                T_QUIT => super::app::quit(),
                T_FOLDER => {
                    let d = crate::config::app_data_dir();
                    let _ = std::fs::create_dir_all(&d);
                    super::sys::open(&[&d.to_string_lossy()]);
                }
                T_PREVIEW => {
                    harvest(s);
                    update_preview(s);
                }
                T_PROFILE => {
                    harvest_profile(s);
                    s.profile = get_idx(s.prof_popup);
                    build_profiles(s);
                }
                T_ADD_PROFILE => {
                    harvest_profile(s);
                    let n = s.cfg.profiles.len() + 1;
                    s.cfg.profiles.push(Profile {
                        name: format!("Profile {n}"),
                        ..Default::default()
                    });
                    s.profile = s.cfg.profiles.len() - 1;
                    build_profiles(s);
                }
                T_DEL_PROFILE => {
                    if s.cfg.profiles.len() > 1 {
                        s.cfg.profiles.remove(s.profile);
                        s.profile = s.profile.min(s.cfg.profiles.len() - 1);
                        build_profiles(s);
                    } else {
                        set_text(
                            s.status,
                            if vi {
                                "Cần giữ ít nhất 1 profile."
                            } else {
                                "Keep at least one profile."
                            },
                        );
                    }
                }
                T_ADD_ROW => {
                    harvest_profile(s);
                    if let Some(p) = s.cfg.profiles.get_mut(s.profile) {
                        p.actions.push(CustomAction {
                            slot: "6h".into(),
                            kind: "url".into(),
                            ..Default::default()
                        });
                    }
                    build_profiles(s);
                }
                t if t >= T_DEL_ROW => {
                    harvest_profile(s);
                    let i = (t - T_DEL_ROW) as usize;
                    if let Some(p) = s.cfg.profiles.get_mut(s.profile) {
                        if i < p.actions.len() {
                            p.actions.remove(i);
                        }
                    }
                    build_profiles(s);
                }
                _ => {}
            }
            if close {
                SETTINGS_OPEN.store(false, Ordering::Release);
                let _: () = send(s.win, "close");
            }
        }
    });
    if let Some((cfg, autostart)) = saved {
        super::app::apply_settings(cfg, autostart);
    }
}

/// Mở (hoặc đưa lên trước) cửa sổ Cài đặt với cấu hình hiện tại.
pub fn open(cfg: AppConfig) {
    SETTINGS.with(|st| {
        let mut g = st.borrow_mut();
        if let Some(old) = g.take() {
            unsafe {
                let _: () = send(old.win, "close");
                let _: () = send(old.win, "release");
            }
        }
        autorelease(|| unsafe {
            let tcls = make_class(
                "PWSettingsTarget",
                "NSObject",
                &[
                    ("act:", settings_act as *const c_void, "v@:@"),
                    ("windowWillClose:", settings_will_close as *const c_void, "v@:@"),
                ],
            );
            let target: Id = send(send(tcls, "alloc"), "init");
            // NSWindowStyleMaskTitled | Closable | Miniaturizable.
            let win: Id = send4(
                send(cls("NSWindow"), "alloc"),
                "initWithContentRect:styleMask:backing:defer:",
                CGRect::new(0.0, 0.0, W, H),
                1usize | 2 | 4,
                2usize,
                NO,
            );
            let _: () = send1(win, "setDelegate:", target);
            let _: () = send1(win, "setReleasedWhenClosed:", NO);
            let title = if cfg.is_vi() {
                "PieWheel — Cài đặt"
            } else {
                "PieWheel — Settings"
            };
            let _: () = send1(win, "setTitle:", ns_string(title));
            let s = build(win, target, cfg);
            let _: () = send(win, "center");
            let app: Id = send(cls("NSApplication"), "sharedApplication");
            let _: () = send1(app, "activateIgnoringOtherApps:", YES);
            SETTINGS_OPEN.store(true, Ordering::Release);
            let _: () = send1(win, "makeKeyAndOrderFront:", NIL);
            *g = Some(s);
        });
    });
}

// ---------------------------------------------------------------------------
// Dùng cho E2E
// ---------------------------------------------------------------------------

/// Điền MSSV / Họ tên vào ô rồi bấm Lưu (như người dùng gõ).
pub fn e2e_fill_and_save(mssv: &str, ho_ten: &str, add_url: &str) -> bool {
    let ok = SETTINGS.with(|st| {
        let g = st.borrow();
        let Some(s) = g.as_ref() else { return false };
        set_text(s.mssv, mssv);
        set_text(s.hoten, ho_ten);
        true
    });
    if !ok {
        return false;
    }
    on_act(T_ADD_ROW);
    SETTINGS.with(|st| {
        let g = st.borrow();
        if let Some(s) = g.as_ref() {
            if let Some(r) = s.rows.last() {
                set_text(r.label, "E2E");
                set_text(r.value, add_url);
            }
        }
    });
    on_act(T_SAVE);
    true
}

/// Chụp nội dung cửa sổ Cài đặt ra PNG (không cần quyền ghi màn hình).
pub fn e2e_snapshot(path: &std::path::Path) -> bool {
    SETTINGS.with(|st| {
        let g = st.borrow();
        let Some(s) = g.as_ref() else { return false };
        autorelease(|| unsafe {
            let view: Id = send(s.win, "contentView");
            let b = send_rect(view, "bounds");
            let rep: Id = send1(view, "bitmapImageRepForCachingDisplayInRect:", b);
            if rep.is_null() {
                return false;
            }
            let _: () = send2(view, "cacheDisplayInRect:toBitmapImageRep:", b, rep);
            let dict: Id = send(cls("NSDictionary"), "dictionary");
            // NSBitmapImageFileTypePNG = 4.
            let data: Id = send2(rep, "representationUsingType:properties:", 4usize, dict);
            if data.is_null() {
                return false;
            }
            let p = ns_string(&path.to_string_lossy());
            let ok: Bool = send2(data, "writeToFile:atomically:", p, YES);
            ok != NO
        })
    })
}

/// Cửa sổ Cài đặt đang hiện? (không giao việc cho helper khi người dùng đang sửa)
pub fn is_visible() -> bool {
    SETTINGS.with(|st| {
        // Đang bận (đang mượn) → coi như đang hiện.
        st.try_borrow().map_or(true, |g| {
            g.as_ref()
                .is_some_and(|s| unsafe { send::<Bool>(s.win, "isVisible") } != NO)
        })
    })
}
