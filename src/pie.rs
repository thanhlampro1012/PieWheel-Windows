//! Vẽ cái bánh bằng Direct2D. Dùng chung cho vòng chọn (`renderer`), trang Xếp bánh trong
//! Studio và ảnh xuất ra khi kiểm tra: nơi nào có `ID2D1RenderTarget` là vẽ được.
//!
//! Mọi toạ độ lấy tâm đĩa làm gốc, đơn vị DIP, góc theo kiểu đồng hồ (0° = 12h).

use crate::capture::Dib;
use crate::geometry::{
    self, polar, Slot, CHIP_H, CHIP_W, DEAD_ZONE, INNER_R, OUTER_R, SUB_R, WINDOW_DIP,
};
use crate::theme::{self, Rgba};
use windows::core::{w, Interface, HSTRING};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1PathGeometry,
    ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteInMemoryFontFileLoader, IDWriteTextFormat, DWRITE_FACTORY_TYPE_ISOLATED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

/// Bán kính miệng đĩa.
pub const DISH_R: f32 = 172.0;
/// Mép ngoài phần nhân.
const JAM_R: f32 = 139.0;
/// Đáy các nếp gấp của vỏ bánh; mỗi nếp phồng ra tới khoảng `OUTER_R`.
const FOLD_R: f32 = 152.0;
const FOLDS: usize = 6;
/// Nửa khe dao cắt giữa hai miếng.
const CUT: f32 = 2.0;

const CRUST: Rgba = Rgba::hex(0xe3a552, 1.0);
const CRUST_DARK: Rgba = Rgba::hex(0xa9682a, 1.0);
const CRUST_LIGHT: Rgba = Rgba::hex(0xf8d697, 1.0);
const WHITE: Rgba = Rgba::hex(0xffffff, 1.0);
const PLATE: Rgba = Rgba::hex(0xf7faff, 1.0);
const PLATE_SHADE: Rgba = Rgba::hex(0xcfd9e8, 1.0);
const NAVY: Rgba = Rgba::hex(0x14213d, 1.0);

/// Chip của vòng phụ.
pub struct Chip<'a> {
    pub label: &'a str,
    /// Góc đồng hồ (độ).
    pub angle: f32,
    pub hover: f32,
}

/// Trạng thái cần vẽ cho 1 khung hình (phần vẽ không giữ logic).
pub struct WheelView<'a> {
    pub reduced_motion: bool,
    /// Vị trí i đang đặt miếng `Slot::ALL[order[i]]`.
    pub order: [usize; 8],
    /// Hệ số phóng to tổng thể.
    pub scale: f32,
    /// Góc xoay của cả đĩa (độ), chỉ khác 0 lúc đĩa vừa được đặt xuống.
    pub turn: f32,
    /// Độ đậm tổng thể 0..1.
    pub opacity: f32,
    /// Mức nhô ra của từng miếng 0..1 (theo thứ tự `Slot::ALL`).
    pub hover: [f32; 8],
    /// Mức sáng của vùng tâm (Hủy) 0..1.
    pub center_hover: f32,
    pub labels: [&'a str; 8],
    /// Icon từng miếng (Segoe MDL2 Assets).
    pub icons: [&'a str; 8],
    /// Vòng phụ đang mở (rỗng = không có) và miếng sở hữu nó.
    pub chips: &'a [Chip<'a>],
    pub chips_of: Option<Slot>,
    /// Tiến độ bung vòng phụ 0..1.
    pub chips_open: f32,
    /// Tên thực đơn hiện dưới dấu Hủy ở tâm.
    pub center_label: Option<&'a str>,
    /// Dòng phụ dưới nhãn.
    pub sublabels: [Option<&'a str>; 8],
    /// Cửa sổ đích đang được ghim: miếng Ghim cắm một lá cờ nhỏ.
    pub pinned: bool,
    /// Miếng nào dùng được trong ngữ cảnh hiện tại.
    pub available: [bool; 8],
    /// Dòng gợi ý ở mép trên.
    pub hint: Option<&'a str>,
    /// Miếng đang được kéo đi: lệch bao nhiêu DIP so với chỗ của nó.
    pub carry: Option<(Slot, (f32, f32))>,
    /// Hình minh họa trong cài đặt: không có nút Hủy ở tâm, chỉ thấy đáy đĩa.
    pub preview: bool,
    /// Miếng vừa được chọn và tiến độ lấy ra khỏi đĩa 0..1.
    pub served: Option<(Slot, f32)>,
}

impl Default for WheelView<'_> {
    fn default() -> Self {
        Self {
            reduced_motion: false,
            order: std::array::from_fn(|i| i),
            scale: 1.0,
            turn: 0.0,
            opacity: 1.0,
            hover: [0.0; 8],
            center_hover: 0.0,
            labels: [""; 8],
            icons: [""; 8],
            chips: &[],
            chips_of: None,
            chips_open: 0.0,
            center_label: None,
            sublabels: [None; 8],
            pinned: false,
            available: [true; 8],
            hint: None,
            carry: None,
            preview: false,
            served: None,
        }
    }
}

pub fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn pt(p: (f32, f32)) -> D2D_POINT_2F {
    D2D_POINT_2F { x: p.0, y: p.1 }
}

// ── Ma trận (điểm viết theo hàng: p' = p · M) ──

pub fn mat(scale: f32, turn_deg: f32, tx: f32, ty: f32) -> Matrix3x2 {
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    Matrix3x2 {
        M11: scale * cos,
        M12: scale * sin,
        M21: -scale * sin,
        M22: scale * cos,
        M31: tx,
        M32: ty,
    }
}

/// Áp dụng `a` trước rồi tới `b`.
fn then(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

// ── Font đi kèm ──

const SIGNIKA: &[u8] = include_bytes!("../assets/fonts/Signika-Regular.ttf");
const SIGNIKA_BOLD: &[u8] = include_bytes!("../assets/fonts/Signika-Bold.ttf");
const DISPLAY: &[u8] = include_bytes!("../assets/fonts/BanhDisplay-Regular.ttf");

/// Cho GDI thấy font đi kèm (chỉ trong tiến trình này, không cài vào Windows).
pub fn register_gdi_fonts() {
    use std::sync::Once;
    use windows::Win32::Graphics::Gdi::AddFontMemResourceEx;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for data in [SIGNIKA, SIGNIKA_BOLD, DISPLAY] {
            let n = 0u32;
            unsafe {
                AddFontMemResourceEx(data.as_ptr().cast(), data.len() as u32, None, &n);
            }
        }
    });
}

/// DirectWrite kèm bộ sưu tập font riêng. Windows quá cũ thì `own` rỗng, chữ dùng Segoe UI.
struct Fonts {
    dw: IDWriteFactory,
    own: Option<IDWriteFontCollection>,
    loader: Option<(IDWriteFactory5, IDWriteInMemoryFontFileLoader)>,
}

impl Fonts {
    fn load() -> Result<Self, String> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let mut f = Self {
                dw,
                own: None,
                loader: None,
            };
            if let Err(e) = f.embed() {
                crate::log_line(&format!("Font đi kèm: {e}"));
            }
            Ok(f)
        }
    }

    unsafe fn embed(&mut self) -> windows::core::Result<()> {
        let f5: IDWriteFactory5 = self.dw.cast()?;
        let loader = f5.CreateInMemoryFontFileLoader()?;
        f5.RegisterFontFileLoader(&loader)?;
        self.loader = Some((f5.clone(), loader.clone()));
        let set = f5.CreateFontSetBuilder()?;
        for data in [SIGNIKA, SIGNIKA_BOLD, DISPLAY] {
            let file = loader.CreateInMemoryFontFileReference(
                &f5,
                data.as_ptr().cast(),
                data.len() as u32,
                None,
            )?;
            set.AddFontFile(&file)?;
        }
        let coll = f5.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
        self.own = Some(coll.cast()?);
        Ok(())
    }

    fn format(&self, family: &str, size: f32, weight: i32) -> Result<IDWriteTextFormat, String> {
        unsafe {
            let ours = family == theme::OWN_FONT || family == theme::DISPLAY_FONT;
            let mut name = HSTRING::from(family);
            let coll = self.own.as_ref().filter(|_| ours);
            if coll.is_none() && !self.installed(&name) {
                name = HSTRING::from("Segoe UI");
            }
            let make = |coll: Option<&IDWriteFontCollection>, name: &HSTRING| {
                self.dw.CreateTextFormat(
                    name,
                    coll,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("vi-VN"),
                )
            };
            let f = make(coll, &name)
                .or_else(|_| make(None, &HSTRING::from("Segoe UI")))
                .map_err(|e| format!("CreateTextFormat: {e}"))?;
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            // Chữ dài quá ô → cắt bằng dấu "…".
            if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = f.SetTrimming(&trim, &sign);
            }
            Ok(f)
        }
    }

    fn installed(&self, family: &HSTRING) -> bool {
        unsafe {
            let mut coll = None;
            if self.dw.GetSystemFontCollection(&mut coll, false).is_err() {
                return false;
            }
            let Some(coll) = coll else { return false };
            let (mut i, mut exists) = (0u32, windows::Win32::Foundation::BOOL(0));
            coll.FindFamilyName(family, &mut i, &mut exists).is_ok() && exists.as_bool()
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        self.own = None;
        if let Some((f, l)) = self.loader.take() {
            unsafe {
                let _ = f.UnregisterFontFileLoader(&l);
            }
        }
    }
}

// ── Hình khối ──

fn arc(to: (f32, f32), r: f32, clockwise: bool) -> D2D1_ARC_SEGMENT {
    D2D1_ARC_SEGMENT {
        point: pt(to),
        size: D2D_SIZE_F {
            width: r,
            height: r,
        },
        rotationAngle: 0.0,
        sweepDirection: if clockwise {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        },
        arcSize: D2D1_ARC_SIZE_SMALL,
    }
}

/// Góc bù để cạnh cắt chạy song song với đường dao, cách nó `gap`, ở bán kính `r`.
fn inset(gap: f32, r: f32) -> f32 {
    (gap / r).asin().to_degrees()
}

struct Slice {
    /// Đế và mép vỏ bánh có nếp gấp.
    crust: ID2D1PathGeometry,
    jam: ID2D1PathGeometry,
    /// Vệt sáng trên mặt nhân.
    gloss: ID2D1PathGeometry,
    /// Bóng của vỏ bánh đổ lên nhân.
    lip: ID2D1PathGeometry,
    /// Ranh giới giữa các nếp gấp.
    folds: Vec<f32>,
}

fn path(
    factory: &ID2D1Factory,
    draw: impl FnOnce(&windows::Win32::Graphics::Direct2D::ID2D1GeometrySink),
) -> Result<ID2D1PathGeometry, String> {
    unsafe {
        let g = factory
            .CreatePathGeometry()
            .map_err(|e| format!("CreatePathGeometry: {e}"))?;
        let sink = g.Open().map_err(|e| format!("Geometry Open: {e}"))?;
        draw(&sink);
        sink.Close().map_err(|e| format!("Sink Close: {e}"))?;
        Ok(g)
    }
}

fn slice(factory: &ID2D1Factory, slot: Slot) -> Result<Slice, String> {
    let (a0, a1) = slot.span();
    let at = |r: f32, a: f32| polar(0.0, 0.0, r, a);
    let (f0, f1) = (a0 + inset(CUT, FOLD_R), a1 - inset(CUT, FOLD_R));
    let (i0, i1) = (a0 + inset(CUT, INNER_R), a1 - inset(CUT, INNER_R));
    let folds: Vec<f32> = (0..=FOLDS)
        .map(|k| f0 + (f1 - f0) * k as f32 / FOLDS as f32)
        .collect();
    let chord = 2.0 * FOLD_R * ((f1 - f0) / FOLDS as f32 / 2.0).to_radians().sin();
    let crust = path(factory, |s| unsafe {
        s.BeginFigure(pt(at(INNER_R, i0)), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(pt(at(FOLD_R, f0)));
        for a in &folds[1..] {
            s.AddArc(&arc(at(FOLD_R, *a), chord * 0.6, true));
        }
        s.AddLine(pt(at(INNER_R, i1)));
        s.AddArc(&arc(at(INNER_R, i0), INNER_R, false));
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
    })?;
    // Nhân thụt vào so với đế, bốn góc bo nhẹ.
    let gap = CUT + 2.6;
    let (j0, j1) = (a0 + inset(gap, JAM_R), a1 - inset(gap, JAM_R));
    let r_in = INNER_R + 3.0;
    let (k0, k1) = (a0 + inset(gap, r_in), a1 - inset(gap, r_in));
    let round = 7.0;
    let turn = (round / JAM_R).to_degrees();
    let (s0, s1) = (
        a0 + inset(gap, JAM_R - round),
        a1 - inset(gap, JAM_R - round),
    );
    let jam = path(factory, |s| unsafe {
        s.BeginFigure(pt(at(r_in, k0)), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(pt(at(JAM_R - round, s0)));
        s.AddArc(&arc(at(JAM_R, j0 + turn), round, true));
        s.AddArc(&arc(at(JAM_R, j1 - turn), JAM_R, true));
        s.AddArc(&arc(at(JAM_R - round, s1), round, true));
        s.AddLine(pt(at(r_in, k1)));
        s.AddArc(&arc(at(r_in, k0), r_in, false));
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
    })?;
    let line = |r: f32, from: f32, to: f32| {
        path(factory, |s| unsafe {
            s.BeginFigure(pt(at(r, from)), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&arc(at(r, to), r, true));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        })
    };
    let mid = slot.angle();
    // Ánh sáng tới từ góc trên bên trái nên vệt sáng nằm về phía đó của mỗi miếng.
    let gloss = if (90.0..270.0).contains(&mid) {
        line(JAM_R - 7.5, a1 - 20.0, a1 - 10.5)?
    } else {
        line(JAM_R - 7.5, a0 + 10.5, a0 + 20.0)?
    };
    let lip = line(JAM_R - 1.2, j0 + turn, j1 - turn)?;
    Ok(Slice {
        crust,
        jam,
        gloss,
        lip,
        folds,
    })
}

/// Bộ đồ vẽ bánh, gắn với một render target.
pub struct Art {
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    shadow: ID2D1RadialGradientBrush,
    soft: ID2D1StrokeStyle,
    slices: Vec<Slice>,
    fmt_icon: IDWriteTextFormat,
    fmt_label: IDWriteTextFormat,
    fmt_sub: IDWriteTextFormat,
    fmt_number: IDWriteTextFormat,
    _fonts: Fonts,
}

impl Art {
    pub fn new(rt: &ID2D1RenderTarget) -> Result<Self, String> {
        unsafe {
            let factory = rt.GetFactory().map_err(|e| format!("GetFactory: {e}"))?;
            let brush = rt
                .CreateSolidColorBrush(&color(WHITE), None)
                .map_err(|e| format!("SolidBrush: {e}"))?;
            let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP {
                position,
                color: color(NAVY.with_alpha(a)),
            };
            let stops = rt
                .CreateGradientStopCollection(
                    &[stop(0.80, 0.50), stop(0.90, 0.20), stop(1.0, 0.0)],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )
                .map_err(|e| format!("GradientStops: {e}"))?;
            let r = DISH_R + 26.0;
            let shadow = rt
                .CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: pt((0.0, 7.0)),
                        gradientOriginOffset: pt((0.0, 0.0)),
                        radiusX: r,
                        radiusY: r,
                    },
                    None,
                    &stops,
                )
                .map_err(|e| format!("RadialBrush: {e}"))?;
            let soft = factory
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        dashCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        miterLimit: 10.0,
                        ..Default::default()
                    },
                    None,
                )
                .map_err(|e| format!("StrokeStyle: {e}"))?;
            let slices = Slot::ALL
                .iter()
                .map(|s| slice(&factory, *s))
                .collect::<Result<Vec<_>, _>>()?;
            let fonts = Fonts::load()?;
            let ui = theme::ui_font();
            Ok(Self {
                rt: rt.clone(),
                brush,
                shadow,
                soft,
                slices,
                fmt_icon: fonts.format("Segoe MDL2 Assets", 20.0, 400)?,
                fmt_label: fonts.format(&ui.family, 13.5 * ui.scale, 700)?,
                fmt_sub: fonts.format(&ui.family, 11.0 * ui.scale, 400)?,
                fmt_number: fonts.format(theme::DISPLAY_FONT, 12.0, 400)?,
                _fonts: fonts,
            })
        }
    }

    fn set(&self, c: Rgba) {
        unsafe { self.brush.SetColor(&color(c)) };
    }

    fn at(&self, m: &Matrix3x2) {
        unsafe { self.rt.SetTransform(m) };
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&self, s: &str, fmt: &IDWriteTextFormat, cx: f32, cy: f32, w: f32, h: f32, c: Rgba) {
        if s.is_empty() || c.a <= 0.002 {
            return;
        }
        let wide: Vec<u16> = s.encode_utf16().collect();
        self.set(c);
        let rect = D2D_RECT_F {
            left: cx - w / 2.0,
            top: cy - h / 2.0,
            right: cx + w / 2.0,
            bottom: cy + h / 2.0,
        };
        unsafe {
            self.rt.DrawText(
                &wide,
                fmt,
                &rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn disc(&self, x: f32, y: f32, r: f32, c: Rgba) {
        self.oval(x, y, r, r, c);
    }

    fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, c: Rgba) {
        self.set(c);
        unsafe {
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt((x, y)),
                    radiusX: rx,
                    radiusY: ry,
                },
                &self.brush,
            );
        }
    }

    fn ring(&self, r: f32, width: f32, c: Rgba) {
        self.set(c);
        unsafe {
            self.rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt((0.0, 0.0)),
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                width,
                None,
            );
        }
    }

    fn stroke(&self, a: (f32, f32), b: (f32, f32), width: f32, c: Rgba) {
        self.set(c);
        unsafe {
            self.rt
                .DrawLine(pt(a), pt(b), &self.brush, width, &self.soft);
        }
    }

    /// Thẻ men nhỏ: nền, viền, chữ.
    #[allow(clippy::too_many_arguments)]
    fn tag(&self, w: f32, h: f32, fill: Rgba, edge: Rgba, width: f32, text: &str, ink: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: -w / 2.0,
                top: -h / 2.0,
                right: w / 2.0,
                bottom: h / 2.0,
            },
            radiusX: 10.0,
            radiusY: 10.0,
        };
        unsafe {
            self.set(fill);
            self.rt.FillRoundedRectangle(&rr, &self.brush);
            self.set(edge);
            self.rt.DrawRoundedRectangle(&rr, &self.brush, width, None);
        }
        self.text(text, &self.fmt_label, 0.0, 0.0, w - 10.0, h, ink);
    }

    /// Đĩa men: thân trắng, miệng đĩa màu men, vệt sáng ở góc trên bên trái.
    fn dish(&self, base: &Matrix3x2, op: f32, shade: f32) {
        self.at(base);
        let r = DISH_R + 26.0;
        unsafe {
            self.shadow.SetOpacity(op * shade);
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt((0.0, 7.0)),
                    radiusX: r,
                    radiusY: r,
                },
                &self.shadow,
            );
        }
        let rim = theme::enamel();
        self.disc(0.0, 0.0, DISH_R, rim.with_alpha(op));
        self.disc(0.0, 0.0, DISH_R - 6.0, PLATE_SHADE.with_alpha(op));
        self.disc(0.0, 0.8, DISH_R - 7.6, PLATE.with_alpha(op));
        // Vết sáng trên miệng đĩa.
        let a = polar(0.0, 0.0, DISH_R - 3.0, 306.0);
        let b = polar(0.0, 0.0, DISH_R - 3.0, 334.0);
        if let Ok(g) = unsafe { self.rt.GetFactory() }
            .map_err(|e| e.to_string())
            .and_then(|f| {
                path(&f, |s| unsafe {
                    s.BeginFigure(pt(a), D2D1_FIGURE_BEGIN_HOLLOW);
                    s.AddArc(&arc(b, DISH_R - 3.0, true));
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                })
            })
        {
            self.set(WHITE.with_alpha(0.6 * op));
            unsafe { self.rt.DrawGeometry(&g, &self.brush, 2.0, &self.soft) };
        }
    }

    /// Vài mẩu trái cây ở hai góc ngoài của miếng bánh.
    fn topping(&self, slot: Slot, position: usize, op: f32) {
        let mid = Slot::ALL[position].angle();
        let spot = |r: f32, d: f32| polar(0.0, 0.0, r, mid + d);
        let berry = |p: (f32, f32), r: f32, c: u32, light: u32| {
            self.disc(p.0, p.1, r, Rgba::hex(c, op));
            self.disc(
                p.0 - r * 0.32,
                p.1 - r * 0.36,
                r * 0.3,
                Rgba::hex(light, 0.85 * op),
            );
        };
        match slot {
            Slot::Pin => {
                for (r, d, s) in [(130.0, -16.8, 4.6), (130.0, 16.8, 4.6), (120.5, 17.6, 3.6)] {
                    berry(spot(r, d), s, 0xe8455a, 0xffd9de);
                }
            }
            Slot::SnapLens => {
                for (r, d) in [(130.5, -17.0), (130.5, 17.0)] {
                    let p = spot(r, d);
                    self.disc(p.0, p.1, 5.0, Rgba::hex(0x5f8a1d, op));
                    self.disc(p.0, p.1, 3.9, Rgba::hex(0xeaf5bd, op));
                    for k in 0..3 {
                        let a = polar(p.0, p.1, 3.6, k as f32 * 60.0);
                        let b = polar(p.0, p.1, 3.6, k as f32 * 60.0 + 180.0);
                        self.stroke(a, b, 0.7, Rgba::hex(0x8fb23a, op));
                    }
                }
            }
            Slot::SnapLeft | Slot::SnapRight => {
                for (r, d, s) in [(131.0, -17.0, 4.4), (131.0, 17.0, 4.4), (121.5, -17.6, 3.6)] {
                    let p = spot(r, d);
                    berry(p, s, 0x7c89e6, 0xe3e7ff);
                    self.disc(p.0 + 0.6, p.1 + 0.6, s * 0.34, Rgba::hex(0x2c3585, op));
                }
            }
            Slot::Smart => {
                for (r, d, tilt) in [
                    (131.0, -17.0, 30.0),
                    (131.0, 17.0, -35.0),
                    (121.0, 18.0, 60.0),
                ] {
                    let p = spot(r, d);
                    let a = polar(p.0, p.1, 2.6, mid + tilt);
                    let b = polar(p.0, p.1, 2.6, mid + tilt + 180.0);
                    self.stroke(a, b, 4.4, Rgba::hex(0xfff0cf, op));
                }
            }
            Slot::Island => {
                for (r, d, tilt) in [
                    (131.0, -17.4, 20.0),
                    (127.0, -15.0, 80.0),
                    (131.0, 17.0, -40.0),
                    (126.0, 17.8, 35.0),
                    (121.0, -18.0, -30.0),
                ] {
                    let p = spot(r, d);
                    let a = polar(p.0, p.1, 2.6, mid + tilt);
                    let b = polar(p.0, p.1, 2.6, mid + tilt + 180.0);
                    self.stroke(a, b, 1.7, Rgba::hex(0xf2fff2, 0.95 * op));
                }
            }
            Slot::History => {
                for (r, d) in [(130.5, -16.8), (130.5, 16.8)] {
                    berry(spot(r, d), 5.0, 0xb75fa6, 0xffe2f8);
                }
            }
            Slot::TextTools => {
                for (r, d, s) in [
                    (131.5, -17.0, 3.0),
                    (124.0, -18.0, 2.0),
                    (131.5, 17.0, 2.4),
                    (125.0, 17.0, 3.0),
                ] {
                    let p = spot(r, d);
                    self.disc(p.0, p.1, s, Rgba::hex(0xb9701c, 0.85 * op));
                }
            }
        }
    }

    fn piece(&self, v: &WheelView, position: usize, base: &Matrix3x2, op: f32) {
        let i = v.order[position];
        let slot = Slot::ALL[i];
        let angle = Slot::ALL[position].angle();
        let art = &self.slices[position];
        let hover = v.hover[i].clamp(0.0, 1.2);
        let mut drop_by = 0.55;
        let (mut push, mut grow, mut op) = (hover * 10.0, 1.0 + 0.03 * hover.min(1.0), op);
        if v.reduced_motion {
            (push, grow) = (hover.round() * 6.0, 1.0);
        }
        if let Some((_, t)) = v.served.filter(|(s, _)| *s == slot) {
            let ease = 1.0 - (1.0 - t).powi(3);
            push += 46.0 * ease;
            grow += 0.10 * ease;
            op = 1.0 - ((t - 0.35) / 0.65).clamp(0.0, 1.0);
        }
        let (mut dx, mut dy) = polar(0.0, 0.0, push, angle);
        if let Some((_, by)) = v.carry.filter(|(s, _)| *s == slot) {
            (dx, dy) = by;
            drop_by = 1.0;
            push = 10.0;
            grow = 1.05;
        }
        let here = then(&mat(grow, 0.0, dx, dy), base);
        let filling = if v.available[i] {
            theme::filling(slot)
        } else {
            theme::PLAIN
        };
        unsafe {
            // Bóng miếng bánh khi nhấc lên.
            if push > 0.5 {
                let drop = then(
                    &mat(grow, 0.0, dx * drop_by, dy * drop_by + 4.0 * drop_by / 0.55),
                    base,
                );
                self.at(&drop);
                self.set(NAVY.with_alpha(0.22 * op * (push / 10.0).min(1.0)));
                self.rt.FillGeometry(&art.crust, &self.brush, None);
            }
            self.at(&here);
            self.set(CRUST_DARK.with_alpha(op));
            self.rt
                .DrawGeometry(&art.crust, &self.brush, 2.0, &self.soft);
            self.set(CRUST.with_alpha(op));
            self.rt.FillGeometry(&art.crust, &self.brush, None);
            // Nếp gấp: rãnh tối giữa hai nếp, chấm sáng trên lưng mỗi nếp.
            for pair in art.folds.windows(2) {
                let a = polar(0.0, 0.0, 144.5, pair[1]);
                let b = polar(0.0, 0.0, 151.0, pair[1]);
                if pair[1] < art.folds[FOLDS] - 0.1 {
                    self.stroke(a, b, 1.6, CRUST_DARK.with_alpha(0.75 * op));
                }
                let m = (pair[0] + pair[1]) / 2.0;
                let a = polar(0.0, 0.0, 152.5, m - 1.3);
                let b = polar(0.0, 0.0, 152.5, m + 1.3);
                self.stroke(a, b, 2.4, CRUST_LIGHT.with_alpha(0.9 * op));
            }
            self.set(filling.jam.with_alpha(op));
            self.rt.FillGeometry(&art.jam, &self.brush, None);
            self.set(filling.jam.mix(NAVY, 0.45).with_alpha(0.55 * op));
            self.rt.DrawGeometry(&art.lip, &self.brush, 2.4, &self.soft);
            self.set(WHITE.with_alpha(0.38 * op));
            self.rt
                .DrawGeometry(&art.gloss, &self.brush, 2.6, &self.soft);
        }
        if v.available[i] {
            self.topping(slot, position, op);
        }

        let on = filling.on.with_alpha(op);
        let (nx, ny) = polar(0.0, 0.0, INNER_R + 13.5, angle);
        self.text(
            ["1", "2", "3", "4", "5", "6", "7", "8"][position],
            &self.fmt_number,
            nx,
            ny,
            18.0,
            18.0,
            on,
        );
        let mid_r = match position {
            0 => 106.0,
            4 => 104.0,
            1 | 7 | 3 | 5 => 103.0,
            _ => 101.0,
        };
        let (ix, iy) = polar(0.0, 0.0, mid_r, angle);
        let sub = v.sublabels[i].filter(|s| !s.is_empty());
        let lift = if sub.is_some() { 6.0 } else { 0.0 };
        self.text(
            v.icons[i],
            &self.fmt_icon,
            ix,
            iy - 10.0 - lift,
            30.0,
            24.0,
            on,
        );
        let wide = if position == 0 { 70.0 } else { 74.0 };
        self.text(
            v.labels[i],
            &self.fmt_label,
            ix,
            iy + 12.0 - lift,
            wide,
            20.0,
            on,
        );
        if let Some(sub) = sub {
            let w = match position {
                1 | 7 => 64.0,
                0 => 60.0,
                4 => 88.0,
                _ => 66.0,
            };
            self.text(sub, &self.fmt_sub, ix, iy + 21.0, w, 16.0, on);
        }
        if slot == Slot::Pin && v.pinned && v.available[i] {
            self.flag(angle, op);
        }
    }

    /// Lá cờ giấy trên que tăm: cửa sổ này đang được ghim.
    fn flag(&self, angle: f32, op: f32) {
        let foot = polar(0.0, 0.0, 118.0, angle + 12.5);
        let top = (foot.0 + 2.0, foot.1 - 34.0);
        self.stroke(foot, top, 2.2, Rgba::hex(0xffe9c4, op));
        let Ok(factory) = (unsafe { self.rt.GetFactory() }) else {
            return;
        };
        if let Ok(g) = path(&factory, |s| unsafe {
            s.BeginFigure(pt(top), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(pt((top.0 + 18.0, top.1 + 5.5)));
            s.AddLine(pt((top.0 - 0.6, top.1 + 12.0)));
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        }) {
            unsafe {
                self.set(theme::enamel().with_alpha(op));
                self.rt.FillGeometry(&g, &self.brush, None);
                self.set(WHITE.with_alpha(op));
                self.rt.DrawGeometry(&g, &self.brush, 1.2, &self.soft);
            }
        }
    }

    /// Đáy đĩa lộ ra ở giữa: thả ở đây là hủy.
    fn center(&self, v: &WheelView, base: &Matrix3x2, op: f32) {
        self.at(base);
        let h = v.center_hover.clamp(0.0, 1.0);
        let rim = theme::enamel();
        self.disc(0.0, 0.0, DEAD_ZONE, PLATE.mix(rim, h).with_alpha(op));
        self.ring(DEAD_ZONE, 2.4, rim.with_alpha(op));
        let ink = NAVY.mix(WHITE, h).with_alpha(op);
        let y = if v.center_label.is_some() { -8.0 } else { 0.0 };
        let d = 5.6;
        self.stroke((-d, y - d), (d, y + d), 2.6, ink);
        self.stroke((d, y - d), (-d, y + d), 2.6, ink);
        if let Some(name) = v.center_label {
            let w = DEAD_ZONE * 2.0 - 12.0;
            self.text(name, &self.fmt_sub, 0.0, 11.0, w, 16.0, ink);
        }
    }

    /// Vẽ trọn cái bánh. `base` đưa tâm đĩa tới đúng chỗ trên render target.
    pub fn draw(&self, v: &WheelView, base: &Matrix3x2) {
        let op = v.opacity.clamp(0.0, 1.0);
        let base = then(&mat(v.scale.max(0.01), v.turn, 0.0, 0.0), base);
        unsafe {
            self.rt
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        self.dish(&base, op, if v.preview { 0.45 } else { 1.0 });
        // Miếng đang nhô ra vẽ sau cùng để không bị miếng bên cạnh che.
        let mut turn: [usize; 8] = std::array::from_fn(|i| i);
        let height = |p: usize| {
            let i = v.order[p];
            let served = v.served.is_some_and(|(s, _)| s == Slot::ALL[i]);
            let carried = v.carry.is_some_and(|(s, _)| s == Slot::ALL[i]);
            v.hover[i] + if served || carried { 9.0 } else { 0.0 }
        };
        turn.sort_by(|a, b| height(*a).total_cmp(&height(*b)));
        for position in turn {
            self.piece(v, position, &base, op);
        }
        if !v.preview {
            self.center(v, &base, op);
        }

        // Vòng phụ: thẻ men bung ra từ miếng đang chọn, viền cùng màu nhân.
        let co = v.chips_open.clamp(0.0, 1.2);
        let filling = v.chips_of.map_or(theme::PLAIN, theme::filling);
        for chip in v.chips {
            let r = OUTER_R + (SUB_R - OUTER_R) * co;
            let (x, y) = polar(0.0, 0.0, r, chip.angle);
            let h = chip.hover.clamp(0.0, 1.0);
            let a = op * co.min(1.0);
            let grow = if v.reduced_motion {
                1.0
            } else {
                1.0 + 0.07 * h
            };
            self.at(&then(&mat(1.0, 0.0, x, y + 2.5), &base));
            self.tag(
                CHIP_W + 1.0,
                CHIP_H + 1.0,
                NAVY.with_alpha(0.25 * a),
                NAVY.with_alpha(0.0),
                1.0,
                "",
                NAVY,
            );
            self.at(&then(&mat(grow, 0.0, x, y), &base));
            self.tag(
                CHIP_W,
                CHIP_H,
                PLATE.mix(filling.jam, h).with_alpha(a),
                filling.jam.with_alpha(a),
                2.2,
                chip.label,
                NAVY.mix(filling.on, h).with_alpha(a),
            );
        }
    }

    /// Dải gợi ý ở mép trên cửa sổ, `center` là tâm dải.
    pub fn hint(&self, text: &str, center: (f32, f32), k: f32, op: f32) {
        self.at(&mat(k, 0.0, center.0, center.1));
        self.tag(
            410.0,
            28.0,
            theme::enamel().with_alpha(op),
            WHITE.with_alpha(op),
            2.0,
            text,
            theme::ON_ENAMEL.with_alpha(op),
        );
    }
}

/// Bộ vẽ lên một DC của GDI (Studio, ảnh xuất ra file).
pub struct DcArt {
    dc: ID2D1DCRenderTarget,
    art: Art,
}

impl DcArt {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| format!("D2D1CreateFactory: {e}"))?;
            let dc = factory
                .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                })
                .map_err(|e| format!("CreateDCRenderTarget: {e}"))?;
            let rt: &ID2D1RenderTarget = &dc;
            let art = Art::new(rt)?;
            Ok(Self { dc, art })
        }
    }

    /// Vẽ bánh lên `dib`: tâm đĩa ở `(cx, cy)` pixel, mỗi DIP dài `k` pixel.
    pub fn draw(&self, dib: &Dib, cx: f32, cy: f32, k: f32, v: &WheelView) -> Result<(), String> {
        unsafe {
            let all = crate::gdi::rect(0, 0, dib.w, dib.h);
            self.dc
                .BindDC(dib.dc(), &all)
                .map_err(|e| format!("BindDC: {e}"))?;
            self.dc.BeginDraw();
            self.art.draw(v, &mat(k, 0.0, cx, cy));
            if let Some(h) = v.hint {
                self.art
                    .hint(h, (cx, cy - (WINDOW_DIP / 2.0 - 18.0) * k), k, 1.0);
            }
            self.dc
                .EndDraw(None, None)
                .map_err(|e| format!("EndDraw: {e}"))
        }
    }
}

/// Con trỏ ở `(dx, dy)` DIP so với tâm đang nằm trên vị trí nào của bánh (chỉ trong đĩa).
pub fn position_at(dx: f32, dy: f32) -> Option<usize> {
    if dx.hypot(dy) > DISH_R {
        return None;
    }
    geometry::hit_test(dx, dy).map(Slot::index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> [&'static str; 8] {
        std::array::from_fn(|i| theme::slot_label(Slot::ALL[i], true))
    }

    #[test]
    fn draws_every_slice_with_its_own_filling() {
        let d = Dib::new(580, 580).unwrap();
        let art = DcArt::new().expect("D2D");
        let v = WheelView {
            labels: labels(),
            ..Default::default()
        };
        art.draw(&d, 290.0, 290.0, 1.0, &v).expect("vẽ");
        for (i, slot) in Slot::ALL.iter().enumerate() {
            // Điểm ở cạnh miếng, tránh chữ và trái cây.
            let (x, y) = polar(290.0, 290.0, 88.0, Slot::ALL[i].angle() + 15.0);
            let (r, g, b) = d.pixel(x as i32, y as i32).unwrap();
            let want = theme::filling(*slot).jam;
            let near = |a: u8, b: f32| (a as f32 - b * 255.0).abs() <= 3.0;
            assert!(
                near(r, want.r) && near(g, want.g) && near(b, want.b),
                "{slot:?}: {r} {g} {b}"
            );
        }
    }

    #[test]
    fn slices_can_be_picked_only_inside_the_dish() {
        assert_eq!(position_at(0.0, -100.0), Some(0));
        assert_eq!(position_at(100.0, 0.0), Some(2));
        assert_eq!(position_at(0.0, 0.0), None);
        assert_eq!(position_at(0.0, -DISH_R - 1.0), None);
    }

    #[test]
    fn matrices_compose_in_order() {
        let m = then(&mat(2.0, 0.0, 1.0, 0.0), &mat(1.0, 0.0, 10.0, 5.0));
        assert_eq!((m.M11, m.M31, m.M32), (2.0, 11.0, 5.0));
        // Xoay 90° theo chiều kim đồng hồ: điểm bên phải chạy xuống dưới.
        let r = mat(1.0, 90.0, 0.0, 0.0);
        assert!((r.M11).abs() < 1e-6 && (r.M12 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn own_fonts_load() {
        let f = Fonts::load().unwrap();
        let coll = f.own.as_ref().expect("bộ font đi kèm");
        for name in [theme::OWN_FONT, theme::DISPLAY_FONT] {
            let (mut i, mut ok) = (0u32, windows::Win32::Foundation::BOOL(0));
            unsafe {
                coll.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok)
                    .unwrap();
            }
            assert!(ok.as_bool(), "{name}");
        }
    }
}

/// Ảnh kiểm tra bằng mắt: `PIE_SHOTS=<thư mục> cargo test --  --ignored pie_shots`.
#[cfg(test)]
pub mod shots {
    use super::*;
    use crate::context::AppKind;

    pub fn save(d: &Dib, path: &std::path::Path) {
        let img = d.crop(crate::gdi::rect(0, 0, d.w, d.h)).unwrap();
        let (w, h) = (img.w as u32, img.h as i32);
        let mut out = b"BM".to_vec();
        for v in [54 + w * h as u32 * 4, 0, 54, 40, w] {
            out.extend(v.to_le_bytes());
        }
        out.extend((-h).to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend([0u8; 24]);
        out.extend(&img.bgra);
        std::fs::write(path, out).unwrap();
    }

    #[test]
    #[ignore]
    fn pie_shots() {
        let dir = std::path::PathBuf::from(std::env::var("PIE_SHOTS").expect("PIE_SHOTS"));
        let vi = std::env::var("PIE_EN").is_err();
        let k = 1.5;
        let side = (WINDOW_DIP * k) as i32;
        let art = DcArt::new().unwrap();
        let kind = AppKind::Explorer;
        let mut labels: [&str; 8] = std::array::from_fn(|i| theme::slot_label(Slot::ALL[i], vi));
        let mut icons: [&str; 8] = std::array::from_fn(|i| theme::slot_icon(Slot::ALL[i]));
        labels[Slot::Smart.index()] = theme::smart_label(kind, vi);
        icons[Slot::Smart.index()] = theme::smart_icon(kind);
        let mut subs = [None; 8];
        subs[Slot::Pin.index()] = Some("100%");
        subs[Slot::SnapLens.index()] = Some(if vi { "hoặc mã QR" } else { "or a QR code" });
        subs[Slot::Smart.index()] = Some("22123456");
        subs[Slot::TextTools.index()] = Some(crate::textops::TextMode::ALL[0].label(vi));
        let base = || WheelView {
            labels,
            icons,
            sublabels: subs,
            center_label: Some(if vi { "Học tập" } else { "Study" }),
            ..Default::default()
        };
        let items = crate::subs::items_for(Slot::SnapRight, kind, vi);
        let chips: Vec<Chip> = geometry::chip_angles(Slot::SnapRight.angle(), items.len())
            .into_iter()
            .zip(&items)
            .enumerate()
            .map(|(i, (angle, it))| Chip {
                label: &it.label,
                angle,
                hover: (i == 1) as u8 as f32,
            })
            .collect();
        let one = |s: Slot| {
            let mut h = [0.0; 8];
            h[s.index()] = 1.0;
            h
        };
        let views = [
            (
                "1_mo",
                WheelView {
                    center_hover: 1.0,
                    ..base()
                },
            ),
            (
                "2_vong_phu",
                WheelView {
                    hover: one(Slot::SnapRight),
                    chips: &chips,
                    chips_of: Some(Slot::SnapRight),
                    chips_open: 1.0,
                    hint: Some(if vi {
                        "Thả ra để chọn Nửa phải"
                    } else {
                        "Let go to choose Snap right"
                    }),
                    ..base()
                },
            ),
            (
                "3_ghim",
                WheelView {
                    hover: one(Slot::TextTools),
                    pinned: true,
                    available: std::array::from_fn(|i| Slot::ALL[i] != Slot::SnapLeft),
                    ..base()
                },
            ),
            (
                "4_lay_banh",
                WheelView {
                    opacity: 0.6,
                    hover: one(Slot::SnapLens),
                    served: Some((Slot::SnapLens, 0.45)),
                    ..base()
                },
            ),
        ];
        for (name, v) in views {
            let d = Dib::new(side, side).unwrap();
            crate::gdi::fill(
                d.dc(),
                crate::gdi::rect(0, 0, side, side),
                Rgba::hex(0x6d7f8f, 1.0),
            );
            let c = side as f32 / 2.0;
            art.draw(&d, c, c, k, &v).unwrap();
            save(&d, &dir.join(format!("{name}.bmp")));
        }
    }

    /// Phim ngắn cho README: `PIE_SHOTS=<thư mục> cargo test -- --ignored pie_film`.
    /// Mỗi khung là một ảnh, `film.txt` ghi vị trí con trỏ (DIP so với tâm).
    #[test]
    #[ignore]
    fn pie_film() {
        let dir = std::path::PathBuf::from(std::env::var("PIE_SHOTS").expect("PIE_SHOTS"));
        let k = 1.0;
        let side = (WINDOW_DIP * k) as i32;
        let art = DcArt::new().unwrap();
        let kind = AppKind::Explorer;
        let mut labels: [&str; 8] = std::array::from_fn(|i| theme::slot_label(Slot::ALL[i], true));
        let mut icons: [&str; 8] = std::array::from_fn(|i| theme::slot_icon(Slot::ALL[i]));
        labels[Slot::Smart.index()] = theme::smart_label(kind, true);
        icons[Slot::Smart.index()] = theme::smart_icon(kind);
        let mut subs = [None; 8];
        subs[Slot::SnapLens.index()] = Some("hoặc mã QR");
        let items = crate::subs::items_for(Slot::SnapRight, kind, true);
        let angles = geometry::chip_angles(Slot::SnapRight.angle(), items.len());
        let ease = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            1.0 - (1.0 - t).powi(3)
        };
        // Con trỏ: (giây, x, y). Miếng nửa phải trước, rồi hất lên miếng soi chữ và thả.
        let right = (105.0, 0.0);
        let up = geometry::polar(0.0, 0.0, 118.0, Slot::SnapLens.angle());
        let keys = [
            (0.0, 0.0, 0.0),
            (0.7, 0.0, 0.0),
            (1.0, right.0, right.1),
            (2.3, right.0, right.1),
            (2.7, up.0, up.1),
            (3.3, up.0, up.1),
            (4.4, up.0, up.1),
        ];
        let let_go = 3.2;
        let mut hover = [0.0f32; 8];
        let mut open = 0.0f32;
        let mut film = String::new();
        for n in 0..110 {
            let t = n as f32 / 25.0;
            let i = keys.iter().rposition(|p| p.0 <= t).unwrap();
            let (a, b) = (keys[i], keys[(i + 1).min(keys.len() - 1)]);
            let f = if b.0 > a.0 {
                ease((t - a.0) / (b.0 - a.0))
            } else {
                1.0
            };
            let (x, y) = (a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f);
            let far = x.hypot(y) > 48.0;
            for (i, s) in Slot::ALL.iter().enumerate() {
                let near = geometry::polar(0.0, 0.0, 105.0, s.angle());
                let on = far && (near.0 - x).hypot(near.1 - y) < 42.0;
                hover[i] += (on as u8 as f32 - hover[i]) * 0.38;
            }
            let chips_on = (1.35..2.4).contains(&t);
            open += (chips_on as u8 as f32 - open) * 0.34;
            let chips: Vec<Chip> = angles
                .iter()
                .zip(&items)
                .map(|(angle, it)| Chip {
                    label: &it.label,
                    angle: *angle,
                    hover: 0.0,
                })
                .collect();
            let shown = ease((t - 0.25) / 0.2);
            let gone = ((t - let_go - 0.12) / 0.16).clamp(0.0, 1.0);
            let v = WheelView {
                labels,
                icons,
                sublabels: subs,
                center_label: Some("Học tập"),
                scale: 0.86 + 0.14 * shown,
                turn: -14.0 * (1.0 - shown),
                opacity: shown * (1.0 - gone),
                hover,
                center_hover: if far { 0.0 } else { 1.0 },
                chips: if open > 0.02 { &chips } else { &[] },
                chips_of: Some(Slot::SnapRight),
                chips_open: open,
                served: (t > let_go).then(|| (Slot::SnapLens, ((t - let_go) / 0.28).min(1.0))),
                ..Default::default()
            };
            let d = Dib::new(side, side).unwrap();
            let back = crate::gdi::rect(0, 0, side, side);
            crate::gdi::fill(d.dc(), back, Rgba::hex(0xe9eef6, 1.0));
            let c = side as f32 / 2.0;
            if v.opacity > 0.01 {
                art.draw(&d, c, c, k, &v).unwrap();
            }
            save(&d, &dir.join(format!("f{n:03}.bmp")));
            let held = t > 0.12 && t < let_go;
            film.push_str(&format!("{x} {y} {}\n", held as u8));
        }
        std::fs::write(dir.join("film.txt"), film).unwrap();
    }
}
