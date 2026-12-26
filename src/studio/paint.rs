//! Vẽ giao diện PieWheel Studio bằng GDI (GitHub Dark Dimmed).

use super::folders::{self, FOLDER_ROWS, MAX_FOLDER_RULES};
use super::layout::{
    accent_index, item_hint, kind_label, slot_position, tog_label, tr, Item, Page, BAR, CANVAS,
    HIST_ROWS, ID_EDIT, ID_FDIR, ID_FTMPL, ID_PAPPS, ID_PNAME, ID_RLABEL, ID_RVALUE, ID_SEARCH,
    LIB_ROWS, LIST_ROWS, PAD, ROWS, TABS, TEXT, W,
};
use super::Studio;
use crate::gdi;
use crate::geometry::{self, Slot};
use crate::presets::{CATS, PRESETS};
use crate::submit::SubmitMode;
use crate::theme::{self, Rgba};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;

impl Studio {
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
            self.px(10.0),
            Some(theme::CARD),
            theme::BORDER,
            1,
        );
        for i in 0..N {
            let r = gdi::inflate(rects[i], -self.px(3.0));
            if i == selected {
                gdi::round_rect(
                    dc,
                    r,
                    self.px(8.0),
                    Some(CANVAS.mix(theme::highlight(), 0.22)),
                    theme::highlight(),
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
            let fill = theme::highlight().mix(TEXT, if hot { 0.28 } else { 0.0 });
            (fill, fill, BAR)
        } else {
            let fill = if hot { theme::BORDER } else { theme::CARD };
            (fill, theme::BORDER, theme::FG)
        };
        gdi::round_rect(dc, r, self.px(8.0), Some(fill), border, 1);
        gdi::text(
            dc,
            label,
            r,
            if primary { self.font_bold } else { self.font },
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

    /// Link chữ ở chân trang (Mở config.json / Nhập / Xuất / Quay lại).
    fn link(&self, dc: HDC, r: RECT, label: &str, it: Item) {
        let fg = if self.hover == Some(it) {
            theme::highlight()
        } else {
            theme::FG_MUTED
        };
        gdi::text(
            dc,
            label,
            r,
            self.font_small,
            fg,
            DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | DT_LEFT,
        );
    }

    /// Khung của mục (để vẽ viền focus bàn phím).
    fn item_rect(&self, it: Item) -> Option<RECT> {
        let l = &self.lay;
        Some(match it {
            Item::Toggle(t) => l.toggles.iter().find(|(x, _)| *x == t)?.1,
            Item::Mode(SubmitMode::Rename) => l.modes[0],
            Item::Mode(SubmitMode::Copy) => l.modes[1],
            Item::Lang(v) => l.langs[(!v) as usize],
            Item::Accent(i) => l.accents[i],
            Item::FolderRules => l.folder_rules_btn,
            Item::FolderBrowse(i) => l.folder_browse[i],
            Item::FolderDel(i) => l.folder_del[i],
            Item::FolderAdd => l.folder_add,
            Item::FolderBack => l.lib_back,
            Item::Save => l.save,
            Item::Cancel => l.cancel,
            Item::OpenJson | Item::WheelReset => l.open_json,
            Item::Close => l.close,
            Item::Sector(i) => l.sectors[i],
            Item::Flick => l.flick,
            Item::SubFlick => l.sub_flick,
            Item::Tab(Page::Wheel) => l.tabs[3],
            Item::Tab(Page::General | Page::Folders) => l.tabs[0],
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
            gdi::rect(x, ty, x + self.px(3.0), ty + th),
            self.px(3.0),
            Some(theme::FG_MUTED),
            theme::FG_MUTED,
            1,
        );
    }

    fn paint_tabs(&self, dc: HDC) {
        let vi = self.vi();
        let items = [
            ("\u{E713}", tr(vi, "Chung", "General")),
            ("\u{E77B}", "Profiles"),
            (
                theme::slot_icon(Slot::History),
                tr(vi, "Lịch sử", "History"),
            ),
            ("\u{E9D2}", tr(vi, "Bố cục", "Wheel")),
        ];
        let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
        let selected = match self.page {
            Page::Library => Page::Profiles,
            Page::Folders => Page::General,
            p => p,
        };
        let accent = theme::highlight();
        for ((page, r), (icon, label)) in TABS.into_iter().zip(self.lay.tabs).zip(items) {
            let on = selected == page;
            let hot = self.hover == Some(Item::Tab(page));
            if on || hot {
                let fill = if on { BAR.mix(accent, 0.16) } else { theme::BG };
                gdi::fill(dc, r, fill);
            }
            if on {
                gdi::fill(
                    dc,
                    gdi::rect(r.left, r.bottom - self.px(3.0), r.right, r.bottom),
                    accent,
                );
            }
            let measure = gdi::measure(dc, label, r, self.font_bold, flags);
            let x = (r.left + r.right - (measure.right - measure.left) - self.px(26.0)) / 2;
            let glyph = gdi::rect(x, r.top, x + self.px(18.0), r.bottom);
            let name = gdi::rect(x + self.px(26.0), r.top, r.right, r.bottom);
            gdi::text(
                dc,
                icon,
                glyph,
                self.font_icon,
                if on { accent } else { theme::FG_MUTED },
                flags | DT_CENTER,
            );
            gdi::text(
                dc,
                label,
                name,
                self.font_bold,
                if on || hot { TEXT } else { theme::FG_MUTED },
                flags,
            );
        }
    }

    fn paint_wheel(&self, dc: HDC) {
        let l = &self.lay;
        let vi = self.vi();
        let flags = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let heading = gdi::union(l.sections[0].0, l.sections[1].0);
        let selected = self.dragging_sector().or(self.wheel_selected);
        let title = if let Some(i) = selected {
            let name = theme::slot_label(Slot::ALL[self.cfg.wheel_order[i]], vi);
            format!(
                "{} · {}",
                name,
                tr(vi, "Chọn cánh đổi chỗ", "Choose a sector to swap")
            )
        } else {
            tr(
                vi,
                "Kéo thả hoặc chọn hai cánh để đổi chỗ",
                "Drag or select two sectors to swap",
            )
            .into()
        };
        gdi::text(
            dc,
            &title,
            heading,
            self.font_bold,
            if selected.is_some() {
                theme::highlight()
            } else {
                TEXT
            },
            flags | DT_CENTER,
        );
        for (i, &index) in self.cfg.wheel_order.iter().enumerate() {
            let slot = Slot::ALL[index];
            let tone = theme::slot_color(slot);
            let r = l.sectors[i];
            let on = selected == Some(i);
            let hot = self.hover == Some(Item::Sector(i));
            let fill = CANVAS.mix(
                tone,
                if on {
                    0.32
                } else if hot {
                    0.22
                } else {
                    0.1
                },
            );
            let edge = if on || hot { tone } else { fill.mix(tone, 0.3) };
            gdi::round_rect(
                dc,
                r,
                self.px(14.0),
                Some(fill),
                edge,
                if on { self.px(2.0) } else { 1 },
            );
            let number = gdi::rect(
                r.left + self.px(6.0),
                r.top,
                r.left + self.px(24.0),
                r.bottom,
            );
            let icon = gdi::rect(number.right, r.top, number.right + self.px(24.0), r.bottom);
            let label = gdi::rect(
                icon.right + self.px(4.0),
                r.top,
                r.right - self.px(4.0),
                r.bottom,
            );
            gdi::text(
                dc,
                &(i + 1).to_string(),
                number,
                self.font_bold,
                tone,
                flags | DT_CENTER,
            );
            gdi::text(
                dc,
                theme::slot_icon(slot),
                icon,
                self.font_icon,
                tone,
                flags | DT_CENTER,
            );
            gdi::text(
                dc,
                theme::slot_label(slot, vi),
                label,
                self.font_small,
                TEXT,
                flags | DT_END_ELLIPSIS,
            );
        }
        let center_y = (l.sectors[2].top + l.sectors[2].bottom) / 2;
        let x = self.px(W / 2.0);
        for (position, &slot_index) in self.cfg.wheel_order.iter().enumerate() {
            let slot = Slot::ALL[position];
            let (dx, dy) = geometry::polar(0.0, 0.0, 45.0, slot.angle());
            let cx = x + self.px(dx);
            let cy = center_y + self.px(dy);
            let size = self.px(
                if self.hover == Some(Item::Sector(position)) || selected == Some(position) {
                    10.0
                } else {
                    6.0
                },
            );
            let dot = gdi::rect(cx - size, cy - size, cx + size, cy + size);
            let tone = theme::slot_color(Slot::ALL[slot_index]);
            gdi::round_rect(dc, dot, size * 2, Some(tone), tone, 1);
        }
        let center = gdi::rect(
            x - self.px(22.0),
            center_y - self.px(22.0),
            x + self.px(22.0),
            center_y + self.px(22.0),
        );
        gdi::text(
            dc,
            theme::CANCEL_ICON,
            center,
            self.font_icon,
            theme::FG_MUTED,
            flags | DT_CENTER,
        );
        self.switch(
            dc,
            l.flick,
            tr(vi, "Vẩy chuột phải", "Right-button flick"),
            self.cfg.right_flick,
            self.hover == Some(Item::Flick),
        );
        self.switch(
            dc,
            l.sub_flick,
            tr(vi, "Vẩy mở vòng phụ", "Flick sub-ring"),
            self.cfg.sub_flick,
            self.hover == Some(Item::SubFlick),
        );
    }

    pub(super) fn paint(&self, dc: HDC, client: RECT) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        gdi::fill(dc, client, CANVAS);
        let header = gdi::rect(0, 0, client.right, l.tabs[0].bottom);
        gdi::fill(dc, header, BAR);
        gdi::fill(
            dc,
            gdi::rect(0, l.separator.top, client.right, client.bottom),
            BAR,
        );

        // Tiêu đề + phiên bản.
        let mark = gdi::rect(
            self.px(PAD),
            l.title.top,
            l.title.left - self.px(10.0),
            l.title.bottom,
        );
        gdi::text(
            dc,
            "\u{E9D2}",
            mark,
            self.font_icon,
            theme::highlight(),
            flags | DT_CENTER,
        );
        gdi::text(dc, "PieWheel Studio", l.title, self.font_title, TEXT, flags);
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

        self.paint_tabs(dc);
        let divider = match self.page {
            Page::General => Some(self.px(W / 2.0)),
            Page::Profiles | Page::Library => Some((l.prof_rows[0].right + l.pname_label.left) / 2),
            _ => None,
        };
        if let Some(x) = divider {
            gdi::fill(
                dc,
                gdi::rect(
                    x,
                    l.sections[0].0.top,
                    x + 1,
                    l.separator.top - self.px(8.0),
                ),
                theme::BORDER,
            );
        }
        match self.page {
            Page::Wheel => self.paint_wheel(dc),
            Page::History => self.paint_history(dc),
            Page::General => self.paint_general(dc),
            Page::Folders => self.paint_folders(dc),
            Page::Profiles => {
                self.paint_profile_list(dc);
                self.paint_profiles(dc);
            }
            Page::Library => {
                self.paint_library(dc);
            }
        }

        // Chân trang.
        gdi::fill(dc, l.separator, theme::BORDER);
        match self.page {
            Page::Wheel => self.link(
                dc,
                l.open_json,
                tr(vi, "Đặt lại thứ tự", "Reset order"),
                Item::WheelReset,
            ),
            Page::General => self.link(
                dc,
                l.open_json,
                tr(vi, "Mở config.json…", "Open config.json…"),
                Item::OpenJson,
            ),
            Page::Folders => self.link(
                dc,
                l.lib_back,
                tr(vi, "← Quay lại (Esc)", "← Back (Esc)"),
                Item::FolderBack,
            ),
            Page::Profiles => {
                self.link(dc, l.import, tr(vi, "Nhập…", "Import…"), Item::Import);
                self.link(dc, l.export, tr(vi, "Xuất…", "Export…"), Item::Export);
            }
            Page::History => self.link(
                dc,
                l.open_json,
                tr(vi, "Mở file nhật ký…", "Open log file…"),
                Item::HistLog,
            ),
            Page::Library => self.link(
                dc,
                l.lib_back,
                tr(vi, "← Quay lại (Esc)", "← Back (Esc)"),
                Item::LibBack,
            ),
        }
        let hover_hint = self
            .hover
            .and_then(|it| item_hint(it, vi))
            .or_else(|| self.kf.and_then(|it| item_hint(it, vi)));
        let (msg, fg) = if !self.status.is_empty() {
            let c = if self.status_ok {
                theme::highlight()
            } else {
                theme::DANGER.mix(TEXT, 0.3)
            };
            (self.status.as_str(), c)
        } else {
            (hover_hint.unwrap_or(self.hint), theme::FG_MUTED)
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

        // Viền focus bàn phím (chỉ khi Studio đang giữ focus, không phải ô nhập).
        if let Some(r) = self.kf.and_then(|it| self.item_rect(it)) {
            if unsafe { GetFocus() } == self.hwnd {
                gdi::round_rect(
                    dc,
                    gdi::inflate(r, self.px(2.0)),
                    self.px(10.0),
                    None,
                    theme::highlight(),
                    self.px(2.0).max(2),
                );
            }
        }
    }

    fn switch(&self, dc: HDC, r: RECT, label: &str, on: bool, hot: bool) {
        if hot {
            gdi::round_rect(dc, r, self.px(10.0), Some(theme::CARD), theme::CARD, 1);
        }
        let (sw, sh, pad) = (self.px(38.0), self.px(20.0), self.px(3.0));
        let sx = r.right - self.px(10.0) - sw;
        let sy = r.top + (r.bottom - r.top - sh) / 2;
        let text = gdi::rect(r.left + self.px(10.0), r.top, sx - self.px(8.0), r.bottom);
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        gdi::text(dc, label, text, self.font, TEXT, flags);
        let pill = gdi::rect(sx, sy, sx + sw, sy + sh);
        let (fill, border, knob) = if on {
            (theme::highlight(), theme::highlight(), BAR)
        } else {
            (theme::CARD, theme::FG_MUTED, theme::FG_MUTED)
        };
        gdi::round_rect(dc, pill, sh, Some(fill), border, 1);
        let d = sh - 2 * pad;
        let x = if on { sx + sw - pad - d } else { sx + pad };
        let dot = gdi::rect(x, sy + pad, x + d, sy + pad + d);
        gdi::round_rect(dc, dot, d, Some(knob), knob, 1);
    }

    fn paint_general(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        for ((r, v, e), icon) in l.sections.iter().zip(["\u{E898}", "\u{E765}", "\u{E713}"]) {
            let mut glyph = *r;
            glyph.right = r.left + self.px(20.0);
            let mut title = *r;
            title.left += self.px(28.0);
            gdi::text(
                dc,
                icon,
                glyph,
                self.font_icon,
                theme::highlight(),
                flags | DT_CENTER,
            );
            gdi::text(dc, tr(vi, v, e), title, self.font_bold, TEXT, flags);
        }

        // Ô nhập (EDIT con nằm bên trong, viền vẽ ở đây).
        let names = [
            tr(vi, "MSSV", "Student ID"),
            tr(vi, "Họ tên", "Full name"),
            tr(vi, "Mẫu tên file", "File name template"),
        ];
        for i in 0..3 {
            let mut lr = l.field_labels[i];
            if i == 2 {
                lr.right = l.folder_rules_btn.left - self.px(6.0);
            }
            gdi::text(dc, names[i], lr, self.font_small, theme::FG, flags);
            self.field(dc, l.fields[i], ID_EDIT[i]);
        }
        // Nút mở trình chỉnh sửa `folder_templates` ngay trên hàng nhãn "Mẫu tên file".
        let n_rules = folders::active_count(&self.folders);
        let fbtn_label = if vi {
            format!("Theo thư mục ({n_rules}) ›")
        } else {
            format!("By folder ({n_rules}) ›")
        };
        let fhot = self.hover == Some(Item::FolderRules);
        gdi::round_rect(
            dc,
            l.folder_rules_btn,
            self.px(6.0),
            Some(if fhot {
                CANVAS.mix(theme::highlight(), 0.24)
            } else {
                theme::CARD
            }),
            if fhot || n_rules > 0 {
                theme::highlight()
            } else {
                theme::BORDER
            },
            1,
        );
        gdi::text(
            dc,
            &fbtn_label,
            l.folder_rules_btn,
            self.font_small,
            if fhot || n_rules > 0 {
                theme::highlight()
            } else {
                theme::FG_MUTED
            },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );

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
            theme::highlight(),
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
            self.switch(dc, *r, tog_label(*t, vi), self.toggle_value(*t), hot);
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
        self.paint_accents(dc);
    }

    /// Trang con chỉnh sửa `folder_templates` (mẫu tên riêng theo từng thư mục môn học).
    fn paint_folders(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        gdi::text(
            dc,
            tr(
                vi,
                "Mẫu tên nộp bài theo thư mục môn học",
                "Per-folder submission templates",
            ),
            l.folder_title,
            self.font_bold,
            TEXT,
            flags,
        );
        gdi::text(
            dc,
            tr(
                vi,
                "Khớp thư mục cha gần nhất · Biến hỗ trợ: {MSSV} {HoTen} {HoTenCoDau} {ThuMuc} {N}",
                "Matches nearest parent folder · Tokens: {MSSV} {HoTen} {HoTenCoDau} {ThuMuc} {N}",
            ),
            l.folder_sub,
            self.font_small,
            theme::FG_MUTED,
            flags,
        );
        gdi::text(
            dc,
            tr(vi, "Thư mục môn học (vd: D:\\Hoc\\DSA)", "Course folder (e.g. D:\\Hoc\\DSA)"),
            l.folder_head[0],
            self.font_bold,
            theme::FG_MUTED,
            flags,
        );
        gdi::text(
            dc,
            tr(vi, "Mẫu tên (vd: {MSSV}_Lab{N})", "Template (e.g. {MSSV}_Lab{N})"),
            l.folder_head[1],
            self.font_bold,
            theme::FG_MUTED,
            flags,
        );

        let visible = self.folders.len().saturating_sub(self.folder_top).min(FOLDER_ROWS);
        for i in 0..visible {
            self.field(dc, l.folder_dir[i], ID_FDIR + i);
            self.field(dc, l.folder_tmpl[i], ID_FTMPL + i);
            self.chip(
                dc,
                l.folder_browse[i],
                "…",
                self.hover == Some(Item::FolderBrowse(i)),
            );
            self.chip(
                dc,
                l.folder_del[i],
                "✕",
                self.hover == Some(Item::FolderDel(i)),
            );
        }
        self.scrollbar(
            dc,
            l.folder_del[0],
            l.folder_del[FOLDER_ROWS - 1],
            self.folders.len(),
            FOLDER_ROWS,
            self.folder_top,
        );
        self.button_ex(
            dc,
            l.folder_add,
            tr(vi, "+ Thêm thư mục", "+ Add folder"),
            self.hover == Some(Item::FolderAdd),
            self.folders.len() < MAX_FOLDER_RULES,
        );
        // Xem trước tên file cho dòng đang chọn / dòng đầu tiên có mẫu.
        let focus_row = self.focused.and_then(|id| {
            if (ID_FDIR..ID_FDIR + FOLDER_ROWS).contains(&id) {
                Some(self.folder_top + (id - ID_FDIR))
            } else if (ID_FTMPL..ID_FTMPL + FOLDER_ROWS).contains(&id) {
                Some(self.folder_top + (id - ID_FTMPL))
            } else {
                None
            }
        });
        let preview_rule = focus_row
            .and_then(|i| self.folders.get(i))
            .filter(|r| !r.template.trim().is_empty())
            .or_else(|| self.folders.iter().find(|r| !r.template.trim().is_empty()));
        let preview_msg = match preview_rule
            .and_then(|r| folders::preview_rule(r, &self.cfg.mssv, &self.cfg.ho_ten))
        {
            Some(name) => format!("→ {name}"),
            None => tr(
                vi,
                "→ Nhập thư mục và mẫu tên rồi bấm Lưu",
                "→ Enter a folder and template, then press Save",
            )
            .to_string(),
        };
        gdi::text(
            dc,
            &preview_msg,
            l.folder_preview,
            self.font_small,
            theme::highlight(),
            flags,
        );
    }

    /// Hàng chấm màu nhấn: "A" (Tự động theo Island) + 8 màu như Dynamic Island.
    fn paint_accents(&self, dc: HDC) {
        let l = &self.lay;
        let vi = self.vi();
        gdi::text(
            dc,
            tr(vi, "Màu nhấn", "Accent color"),
            l.accent_label,
            self.font_small,
            theme::FG,
            DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_LEFT,
        );
        let cur = accent_index(&self.cfg.accent_color);
        for (i, &r) in l.accents.iter().enumerate() {
            let on = i == cur;
            let hot = self.hover == Some(Item::Accent(i));
            let shrink = self.px(if on || hot { 1.0 } else { 3.0 });
            let dot = gdi::inflate(r, -shrink);
            let d = dot.right - dot.left;
            if i == 0 {
                let ring = if on {
                    Rgba::hex(0xffffff, 0.95)
                } else {
                    theme::FG_MUTED
                };
                gdi::round_rect(
                    dc,
                    dot,
                    d,
                    Some(theme::CARD),
                    ring,
                    self.px(if on { 2.0 } else { 1.0 }),
                );
                gdi::text(
                    dc,
                    "A",
                    dot,
                    self.font_bold,
                    theme::FG,
                    DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_CENTER,
                );
            } else {
                let c = Rgba::hex(theme::ACCENT_PALETTE[i - 1], 1.0);
                if on {
                    gdi::round_rect(dc, dot, d, Some(c), Rgba::hex(0xffffff, 0.95), self.px(2.0));
                } else {
                    gdi::round_rect(dc, dot, d, Some(c), c, 1);
                }
            }
        }
    }

    /// Ô nhập: khung bo góc (EDIT con nằm bên trong), viền accent khi có focus.
    fn field(&self, dc: HDC, r: RECT, id: usize) {
        let focused = self.focused == Some(id);
        let border = if focused {
            theme::highlight()
        } else {
            theme::BORDER
        };
        gdi::round_rect(
            dc,
            r,
            self.px(10.0),
            Some(theme::CARD),
            border,
            if focused { self.px(2.0) } else { 1 },
        );
    }

    /// Chip bấm để đổi giá trị (cánh / loại / chọn thư viện).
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

    /// Nút ★ (hàng thay cánh chính): bật = nền accent, tắt = ☆ mờ.
    fn star(&self, dc: HDC, r: RECT, on: bool, hot: bool) {
        let (fill, border, fg, glyph) = if on {
            (theme::highlight(), theme::highlight(), BAR, "★")
        } else if hot {
            (theme::BORDER, theme::BORDER, theme::FG, "☆")
        } else {
            (theme::CARD, theme::BORDER, theme::FG_MUTED, "☆")
        };
        gdi::round_rect(dc, r, self.px(8.0), Some(fill), border, 1);
        gdi::text(
            dc,
            glyph,
            r,
            self.font_small,
            fg,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    /// Cột trái: danh sách profile (★ = mặc định khi app không khớp profile nào) + nút.
    fn paint_profile_list(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        for (row, r) in l.prof_rows.iter().enumerate() {
            let i = self.list_top + row;
            let Some(p) = self.prof.get(i) else {
                break;
            };
            if i == self.sel {
                gdi::round_rect(
                    dc,
                    *r,
                    self.px(8.0),
                    Some(CANVAS.mix(theme::highlight(), 0.18)),
                    theme::highlight(),
                    1,
                );
            } else if self.hover == Some(Item::ProfSel(i)) {
                gdi::round_rect(dc, *r, self.px(8.0), Some(theme::CARD), theme::CARD, 1);
            }
            let name = if p.name.trim().is_empty() {
                tr(vi, "(chưa đặt tên)", "(no name)")
            } else {
                p.name.trim()
            };
            let mut t = *r;
            t.left += self.px(10.0);
            t.right -= self.px(10.0);
            if i == self.active {
                gdi::text(
                    dc,
                    "★",
                    t,
                    self.font_small,
                    theme::highlight(),
                    flags | DT_RIGHT,
                );
                t.right -= self.px(18.0);
            }
            gdi::text(dc, name, t, self.font_small, theme::FG, flags);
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
        let hot = |it: Item| self.hover == Some(it);
        self.button_ex(
            dc,
            l.prof_add,
            tr(vi, "+ Thêm", "+ Add"),
            hot(Item::ProfAdd),
            n < super::layout::MAX_PROFILES,
        );
        self.button_ex(
            dc,
            l.prof_del,
            tr(vi, "Xóa", "Delete"),
            hot(Item::ProfDel),
            n > 1,
        );
        self.button_ex(dc, l.prof_up, "▲", hot(Item::ProfUp), self.sel > 0);
        self.button_ex(dc, l.prof_down, "▼", hot(Item::ProfDown), self.sel + 1 < n);
        let is_default = self.sel == self.active;
        self.button_ex(
            dc,
            l.prof_default,
            if is_default {
                tr(vi, "★ Đang mặc định", "★ Default")
            } else {
                tr(vi, "Đặt làm mặc định", "Set as default")
            },
            hot(Item::ProfDefault),
            !is_default,
        );
    }

    fn paint_profiles(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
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
            "★",
        ];
        for (c, h) in heads.iter().enumerate() {
            let f = if (1..=4).contains(&c) && c != 3 {
                DT_CENTER
            } else {
                DT_LEFT
            };
            gdi::text(
                dc,
                h,
                l.row_head[c],
                self.font_bold,
                theme::FG_MUTED,
                flags | f,
            );
        }
        let Some(p) = self.prof.get(self.sel) else {
            return;
        };
        if p.actions.len() > ROWS {
            let more = format!(
                "+{} {}",
                p.actions.len() - ROWS,
                tr(vi, "hàng trong config", "more in config")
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
            let r = l.row_slot[i];
            let hot = self.hover == Some(Item::RowSlot(i));
            if let Some(pos) = slot_position(&self.cfg.wheel_order, &a.slot) {
                let slot = Slot::ALL[self.cfg.wheel_order[pos]];
                let tone = theme::slot_color(slot);
                let fill = CANVAS.mix(tone, if hot { 0.22 } else { 0.10 });
                gdi::round_rect(
                    dc,
                    r,
                    self.px(8.0),
                    Some(fill),
                    if hot { tone } else { fill.mix(tone, 0.35) },
                    1,
                );
                let mid = (r.left + r.right) / 2;
                gdi::text(
                    dc,
                    theme::slot_icon(slot),
                    RECT {
                        right: mid + self.px(5.0),
                        ..r
                    },
                    self.font_icon,
                    tone,
                    flags | DT_CENTER,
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
                    TEXT,
                    flags | DT_CENTER,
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
            self.star(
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
                self.font_icon,
                theme::highlight(),
                flags | DT_CENTER,
            );
        }
    }

    /// Tab Lịch sử: mỗi dòng = tên đã nộp + giờ, dòng dưới = file gốc.
    fn paint_history(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        if self.hist.is_empty() {
            let mut r = l.hist_rows[0];
            r.bottom = l.hist_rows[2].bottom;
            gdi::text(
                dc,
                tr(
                    vi,
                    "Chưa nộp bài nào — chọn file trong Explorer rồi chọn cánh theo ứng dụng.",
                    "No submissions yet — select a file in Explorer, then select the app action.",
                ),
                r,
                self.font_small,
                theme::FG_MUTED,
                flags | DT_CENTER,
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
            if self.hover == Some(Item::HistRow(i)) || self.kf == Some(Item::HistRow(i)) {
                gdi::round_rect(dc, *r, self.px(8.0), Some(theme::CARD), theme::BORDER, 1);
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
                theme::FG_MUTED,
                flags | DT_RIGHT,
            );
            top.right -= self.px(130.0);
            gdi::text(dc, &name(&e.to), top, self.font_small, theme::FG, flags);
            let from: Vec<String> = e.from.iter().map(|f| name(f)).collect();
            let mut detail = format!("← {}", from.join(", "));
            if e.archived.is_some() {
                detail.push_str(tr(
                    vi,
                    " · đã cất bản cũ vào _DaNop",
                    " · old copy kept in _DaNop",
                ));
            }
            gdi::text(dc, &detail, bot, self.font_small, theme::FG_MUTED, flags);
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

    fn paint_library(&self, dc: HDC) {
        let vi = self.vi();
        let l = &self.lay;
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
        let profile = &self.prof[self.sel];
        let action = &profile.actions[self.lib_row];
        let row = format!("{} {}", tr(vi, "Hàng", "Row"), self.lib_row + 1);
        let count = format!("{} {}", self.lib_items.len(), tr(vi, "kết quả", "results"));
        for (index, text, font, color) in [
            (0, tr(vi, "Thư viện", "Library"), self.font_bold, TEXT),
            (1, count.as_str(), self.font_small, theme::highlight()),
            (3, "Profile", self.font_small, theme::FG_MUTED),
            (4, profile.name.as_str(), self.font_bold, TEXT),
            (5, row.as_str(), self.font_small, theme::FG_MUTED),
            (6, action.label.as_str(), self.font_bold, TEXT),
        ] {
            gdi::text(dc, text, l.prof_rows[index], font, color, flags);
        }
        gdi::text(
            dc,
            tr(vi, "Tìm", "Find"),
            l.search_label,
            self.font_small,
            theme::FG,
            flags,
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
            if j == self.lib_cat {
                gdi::round_rect(
                    dc,
                    *r,
                    self.px(7.0),
                    Some(CANVAS.mix(theme::highlight(), 0.18)),
                    theme::highlight(),
                    1,
                );
            } else if self.hover == Some(Item::LibCat(j)) {
                gdi::round_rect(dc, *r, self.px(7.0), Some(theme::CARD), theme::CARD, 1);
            }
            let mut t = *r;
            t.left += self.px(10.0);
            gdi::text(dc, name, t, self.font_small, theme::FG, flags);
        }
        if self.lib_items.is_empty() {
            gdi::text(
                dc,
                tr(
                    vi,
                    "Không tìm thấy — thử từ khác",
                    "No match — try another word",
                ),
                l.lib_items[0],
                self.font_small,
                theme::FG_MUTED,
                flags | DT_CENTER,
            );
        }
        for (row, r) in l.lib_items.iter().enumerate() {
            let i = self.lib_top + row;
            let Some(&pi) = self.lib_items.get(i) else {
                break;
            };
            let pr = &PRESETS[pi];
            if i == self.lib_hi {
                gdi::round_rect(
                    dc,
                    *r,
                    self.px(7.0),
                    Some(CANVAS.mix(theme::highlight(), 0.18)),
                    theme::highlight(),
                    1,
                );
            } else if self.hover == Some(Item::LibEntry(i)) {
                gdi::round_rect(dc, *r, self.px(7.0), Some(theme::CARD), theme::CARD, 1);
            }
            let mut t = *r;
            t.left += self.px(10.0);
            t.right -= self.px(10.0);
            let split = t.left + (t.right - t.left) * 45 / 100;
            let mut left = t;
            left.right = split;
            gdi::text(dc, pr.label(vi), left, self.font_small, theme::FG, flags);
            let mut right = t;
            right.left = split + self.px(6.0);
            let detail = format!("{} · {}", kind_label(pr.kind, vi), pr.detail());
            gdi::text(
                dc,
                &detail,
                right,
                self.font_small,
                theme::FG_MUTED,
                flags | DT_RIGHT,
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
}
