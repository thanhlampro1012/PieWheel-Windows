//! Renderer Direct2D vẽ lên swap chain DirectComposition (cửa sổ trong suốt, không viền).
//! Khởi tạo D3D11 → D2D → DXGI swap chain → DComp theo pattern đã kiểm chứng của Dynamic-Island-Windows.

use crate::geometry::{self, Slot, CHIP_H, CHIP_W, DEAD_ZONE, INNER_R, OUTER_R, SUB_R, WINDOW_DIP};
use crate::theme::{self, Rgba};
use windows::core::{w, Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry1,
    ID2D1RadialGradientBrush, ID2D1SolidColorBrush, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT,
    D2D1_COLOR_SPACE_SRGB, D2D1_CREATION_PROPERTIES, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_THREADING_MODE_SINGLE_THREADED,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

/// Trạng thái cần vẽ cho 1 khung hình (renderer không giữ logic).
/// Chip của vòng phụ.
pub struct Chip<'a> {
    pub label: &'a str,
    /// Góc đồng hồ (độ).
    pub angle: f32,
    pub hover: f32,
}

pub struct WheelView<'a> {
    pub reduced_motion: bool,
    pub order: [usize; 8],
    /// Hệ số phóng to tổng thể (lò xo mở).
    pub scale: f32,
    /// Độ đậm tổng thể 0..1.
    pub opacity: f32,
    /// Mức highlight từng cánh 0..1 (theo thứ tự `Slot::ALL`).
    pub hover: [f32; 8],
    /// Mức highlight vùng tâm (Hủy) 0..1.
    pub center_hover: f32,
    /// Nhãn từng cánh.
    pub labels: [&'a str; 8],
    /// Icon từng cánh (Segoe MDL2 Assets).
    pub icons: [&'a str; 8],
    /// Vòng phụ đang mở (rỗng = không có).
    pub chips: &'a [Chip<'a>],
    /// Tiến độ bung vòng phụ 0..1 (lò xo).
    pub chips_open: f32,
    /// Tên profile hiện dưới nút Hủy ở tâm.
    pub center_label: Option<&'a str>,
    /// Dòng phụ dưới nhãn (vd "75%", "Sắp có").
    pub sublabels: [Option<&'a str>; 8],
    /// Cánh 12h đang ở trạng thái đã ghim (vẽ viền accent).
    pub pinned: bool,
    /// Cánh nào đang dùng được trong ngữ cảnh hiện tại.
    pub available: [bool; 8],
    /// Gợi ý hướng dẫn lần đầu (dải trên cùng cửa sổ, không đè vòng phụ).
    pub hint: Option<&'a str>,
}

pub struct Renderer {
    _d3d: ID3D11Device,
    _factory: ID2D1Factory1,
    dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    _dcomp: (
        IDCompositionDevice,
        IDCompositionTarget,
        IDCompositionVisual,
    ),
    brush: ID2D1SolidColorBrush,
    shadow: ID2D1RadialGradientBrush,
    backdrop: Option<windows::Win32::Graphics::Direct2D::ID2D1BitmapBrush1>,
    sectors: Vec<ID2D1PathGeometry1>,
    fmt_icon: IDWriteTextFormat,
    fmt_label: IDWriteTextFormat,
    fmt_sub: IDWriteTextFormat,
    pub phys: u32,
    pub dpi: f32,
    pub device_lost: bool,
}

fn color(c: Rgba) -> D2D1_COLOR_F {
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

/// Font `family` (UTF-16, có `\0` cuối) có trong hệ thống không.
fn font_installed(dw: &IDWriteFactory, family: &[u16]) -> bool {
    unsafe {
        let mut coll = None;
        if dw.GetSystemFontCollection(&mut coll, false).is_err() {
            return false;
        }
        let Some(coll) = coll else { return false };
        let (mut idx, mut exists) = (0u32, windows::Win32::Foundation::BOOL(0));
        coll.FindFamilyName(PCWSTR(family.as_ptr()), &mut idx, &mut exists)
            .is_ok()
            && exists.as_bool()
    }
}

fn text_format(
    dw: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: i32,
) -> Result<IDWriteTextFormat, String> {
    unsafe {
        let f = dw
            .CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("vi-VN"),
            )
            .map_err(|e| format!("CreateTextFormat: {e}"))?;
        let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        // Chữ dài quá ô → cắt bằng dấu "…".
        if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&f) {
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

/// Dựng hình quạt vành khuyên cho 1 cánh quanh gốc (0, 0), đơn vị DIP.
fn build_sector(factory: &ID2D1Factory1, slot: Slot) -> Result<ID2D1PathGeometry1, String> {
    const GAP_DEG: f32 = 1.4;
    let (a0, a1) = slot.span();
    // Khe hở hẹp dần về phía tâm trông tự nhiên hơn: bù góc lớn hơn ở vòng trong.
    let (o0, o1) = (a0 + GAP_DEG, a1 - GAP_DEG);
    let inner_gap = GAP_DEG * OUTER_R / INNER_R;
    let (i0, i1) = (a0 + inner_gap, a1 - inner_gap);
    unsafe {
        let geo = factory
            .CreatePathGeometry()
            .map_err(|e| format!("CreatePathGeometry: {e}"))?;
        let sink = geo.Open().map_err(|e| format!("Geometry Open: {e}"))?;
        sink.BeginFigure(
            pt(geometry::polar(0.0, 0.0, OUTER_R, o0)),
            D2D1_FIGURE_BEGIN_FILLED,
        );
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt(geometry::polar(0.0, 0.0, OUTER_R, o1)),
            size: D2D_SIZE_F {
                width: OUTER_R,
                height: OUTER_R,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(pt(geometry::polar(0.0, 0.0, INNER_R, i1)));
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: pt(geometry::polar(0.0, 0.0, INNER_R, i0)),
            size: D2D_SIZE_F {
                width: INNER_R,
                height: INNER_R,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().map_err(|e| format!("Sink Close: {e}"))?;
        Ok(geo)
    }
}

impl Renderer {
    pub fn new(hwnd: HWND, phys: u32, dpi: f32) -> Result<Self, String> {
        unsafe {
            // GPU trước; không có (Remote Desktop, driver lỗi, máy ảo CI) → WARP (render bằng CPU).
            let mut d3d = None;
            let mut last_err = String::new();
            for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                match D3D11CreateDevice(
                    None,
                    driver,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                ) {
                    Ok(()) => break,
                    Err(e) => last_err = format!("D3D11CreateDevice: {e}"),
                }
            }
            if d3d.is_none() {
                return Err(last_err);
            }
            let d3d = d3d.ok_or("Không có D3D11 device")?;
            let dxgi: IDXGIDevice = d3d.cast().map_err(|e| format!("IDXGIDevice: {e}"))?;

            let d2d = D2D1CreateDevice(
                &dxgi,
                Some(&D2D1_CREATION_PROPERTIES {
                    threadingMode: D2D1_THREADING_MODE_SINGLE_THREADED,
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                    options: D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
                }),
            )
            .map_err(|e| format!("D2D1CreateDevice: {e}"))?;
            let factory: ID2D1Factory1 = d2d
                .GetFactory()
                .map_err(|e| format!("GetFactory: {e}"))?
                .cast()
                .map_err(|e| format!("ID2D1Factory1: {e}"))?;
            let dc = d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext: {e}"))?;

            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| format!("CreateDXGIFactory2: {e}"))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: phys.max(64),
                Height: phys.max(64),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&d3d, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition: {e}"))?;

            let dcomp: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi).map_err(|e| format!("DComp device: {e}"))?;
            let target = dcomp
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
            let visual = dcomp
                .CreateVisual()
                .map_err(|e| format!("CreateVisual: {e}"))?;
            visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("SetContent: {e}"))?;
            target
                .SetRoot(&visual)
                .map_err(|e| format!("SetRoot: {e}"))?;
            dcomp.Commit().map_err(|e| format!("DComp Commit: {e}"))?;

            let brush = dc
                .CreateSolidColorBrush(&color(theme::FG), None)
                .map_err(|e| format!("SolidBrush: {e}"))?;
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.78,
                    color: color(Rgba::hex(0x000000, 0.42)),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: color(Rgba::hex(0x000000, 0.0)),
                },
            ];
            let stop_col = dc
                .CreateGradientStopCollection(
                    &stops,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT,
                )
                .map_err(|e| format!("GradientStops: {e}"))?;
            let shadow_r = OUTER_R + 22.0;
            let shadow = dc
                .CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: pt((0.0, 4.0)),
                        gradientOriginOffset: pt((0.0, 0.0)),
                        radiusX: shadow_r,
                        radiusY: shadow_r,
                    },
                    None,
                    &stop_col,
                )
                .map_err(|e| format!("RadialBrush: {e}"))?;

            let sectors = Slot::ALL
                .iter()
                .map(|s| build_sector(&factory, *s))
                .collect::<Result<Vec<_>, _>>()?;

            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let fmt_icon = text_format(&dw, w!("Segoe MDL2 Assets"), 21.0, 400)?;
            // Font theo Dynamic Island (mặc định Segoe UI Variable Text); chưa cài → Segoe UI.
            let font = crate::theme::ui_font();
            let mut family: Vec<u16> = font.family.encode_utf16().chain([0]).collect();
            if !font_installed(&dw, &family) {
                family = "Segoe UI\0".encode_utf16().collect();
            }
            let fam = PCWSTR(family.as_ptr());
            let fmt_label = text_format(&dw, fam, 12.5 * font.scale, font.label_weight())
                .or_else(|_| text_format(&dw, w!("Segoe UI"), 12.5, 600))?;
            let fmt_sub = text_format(&dw, fam, 10.0 * font.scale, font.sub_weight())
                .or_else(|_| text_format(&dw, w!("Segoe UI"), 10.0, 400))?;

            let mut r = Self {
                _d3d: d3d,
                _factory: factory,
                dc,
                swap_chain,
                _dcomp: (dcomp, target, visual),
                brush,
                shadow,
                backdrop: None,
                sectors,
                fmt_icon,
                fmt_label,
                fmt_sub,
                phys: phys.max(64),
                dpi,
                device_lost: false,
            };
            r.bind_target()?;
            Ok(r)
        }
    }

    fn bind_target(&mut self) -> Result<(), String> {
        unsafe {
            let surface: IDXGISurface = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer: {e}"))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target: ID2D1Bitmap1 = self
                .dc
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface: {e}"))?;
            self.dc.SetTarget(&target);
            self.dc.SetDpi(self.dpi, self.dpi);
            Ok(())
        }
    }

    /// Đổi kích thước swap chain khi DPI màn hình thay đổi.
    pub fn resize(&mut self, phys: u32, dpi: f32) {
        let phys = phys.max(64);
        if phys == self.phys && (dpi - self.dpi).abs() < 0.1 {
            return;
        }
        self.phys = phys;
        self.dpi = dpi;
        unsafe {
            self.dc.SetTarget(None);
            if self
                .swap_chain
                .ResizeBuffers(
                    2,
                    phys,
                    phys,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    Default::default(),
                )
                .is_ok()
            {
                if self.bind_target().is_err() {
                    self.device_lost = true;
                }
            } else {
                self.device_lost = true;
            }
        }
    }

    fn set(&self, c: Rgba) {
        unsafe { self.brush.SetColor(&color(c)) };
    }

    pub fn set_backdrop(&mut self, image: Option<crate::capture::Image>) {
        self.backdrop = image.and_then(|image| unsafe {
            use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let pixels = self
                .dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: image.w as u32,
                        height: image.h as u32,
                    },
                    Some(image.bgra.as_ptr().cast()),
                    image.w as u32 * 4,
                    &props,
                )
                .ok()?;
            let brush = self.dc.CreateBitmapBrush(&pixels, None, None).ok()?;
            let zoom = WINDOW_DIP / image.w as f32;
            brush.SetTransform(&Matrix3x2 {
                M11: zoom,
                M12: 0.0,
                M21: 0.0,
                M22: zoom,
                M31: -WINDOW_DIP / 2.0,
                M32: -WINDOW_DIP / 2.0,
            });
            Some(brush)
        });
    }
    fn set_transform(&self, s: f32, tx: f32, ty: f32) {
        let m = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: tx,
            M32: ty,
        };
        unsafe { self.dc.SetTransform(&m) };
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
            self.dc.DrawText(
                &wide,
                fmt,
                &rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Vẽ trọn 1 khung hình vòng tròn và present.
    pub fn draw(&mut self, v: &WheelView) {
        let c = WINDOW_DIP / 2.0;
        let op = v.opacity.clamp(0.0, 1.0);
        let s = v.scale.max(0.01);
        unsafe {
            self.dc.BeginDraw();
            self.dc
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.dc.Clear(Some(&color(Rgba::hex(0, 0.0))));

            // Bóng đổ mềm.
            self.set_transform(s, c, c);
            self.shadow.SetOpacity(op);
            let sr = OUTER_R + 22.0;
            self.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt((0.0, 4.0)),
                    radiusX: sr,
                    radiusY: sr,
                },
                &self.shadow,
            );

            let accent = theme::highlight();
            let (glass, corner) = theme::wheel_glass();
            let white = Rgba::hex(0xffffff, 1.0);
            let ink = Rgba::hex(0x10151c, 1.0);
            // Số theo vị trí phím, màu theo lệnh sau khi sắp xếp.
            for (position, slot) in Slot::ALL.iter().enumerate() {
                let i = v.order[position];
                let h = v.hover[i].clamp(0.0, 1.2);
                let active = h.min(1.0);
                let motion = if v.reduced_motion { 0.0 } else { h };
                let push = 5.0 * motion;
                let (dx, dy) = geometry::polar(0.0, 0.0, push, slot.angle());
                self.set_transform(s * (1.0 + 0.04 * motion.min(1.0)), c + dx * s, c + dy * s);
                let geo = &self.sectors[position];
                let avail = v.available[i];
                let tone = if avail {
                    theme::slot_color(Slot::ALL[i])
                } else {
                    theme::FG_MUTED
                };
                let tint = if let Some(brush) = &self.backdrop {
                    brush.SetOpacity(op);
                    self.dc.FillGeometry(geo, brush, None);
                    glass.a * 0.89
                } else {
                    glass.a
                };
                let base = glass
                    .mix(ink, 0.5)
                    .mix(tone, if avail { 0.10 } else { 0.0 });
                let fill = base
                    .with_alpha(tint * op)
                    .mix(ink.mix(accent, 0.30).with_alpha(op), active);
                self.set(fill);
                self.dc.FillGeometry(geo, &self.brush, None);

                let pinned_ring = Slot::ALL[i] == Slot::Pin && v.pinned;
                let stroke = if pinned_ring {
                    accent.with_alpha(op)
                } else {
                    base.mix(tone, 0.32).mix(accent, active).with_alpha(op)
                };
                self.set(stroke);
                let sw = if pinned_ring { 1.8 } else { 1.0 + 1.2 * active };
                self.dc.DrawGeometry(geo, &self.brush, sw, None);

                let (nx, ny) = geometry::polar(0.0, 0.0, INNER_R + 13.0, slot.angle());
                let badge = D2D1_ELLIPSE {
                    point: pt((nx, ny)),
                    radiusX: 9.0,
                    radiusY: 9.0,
                };
                self.set(ink.mix(accent, active).with_alpha(op));
                self.dc.FillEllipse(&badge, &self.brush);
                self.text(
                    ["1", "2", "3", "4", "5", "6", "7", "8"][position],
                    &self.fmt_sub,
                    nx,
                    ny,
                    16.0,
                    16.0,
                    tone.mix(ink, active).with_alpha(op),
                );

                // Chừa khoảng trống cho số ở mép trong và dòng phụ trên các cánh chéo.
                let mid_r = match position {
                    0 | 4 => 116.0,
                    1 | 7 => 114.0,
                    _ => 110.0,
                };
                let (ix, iy) = geometry::polar(0.0, 0.0, mid_r, slot.angle());
                let fg = if avail {
                    Rgba::hex(0xeff4fa, 1.0)
                } else {
                    theme::FG_MUTED
                };
                let sub = v.sublabels[i].filter(|s| !s.is_empty());
                let lift = if sub.is_some() { 6.0 } else { 0.0 };
                self.text(
                    v.icons[i],
                    &self.fmt_icon,
                    ix,
                    iy - 10.0 - lift,
                    30.0,
                    24.0,
                    tone.mix(white, active * 0.8).with_alpha(op),
                );
                self.text(
                    v.labels[i],
                    &self.fmt_label,
                    ix,
                    iy + 13.0 - lift,
                    if position == 0 { 70.0 } else { 76.0 },
                    20.0,
                    fg.mix(white, active).with_alpha(op),
                );
                if let Some(sub) = sub {
                    self.text(
                        sub,
                        &self.fmt_sub,
                        ix,
                        iy + 24.0,
                        match position {
                            1 | 7 => 66.0,
                            4 => 90.0,
                            _ => 62.0,
                        },
                        16.0,
                        theme::FG.mix(white, active).with_alpha(op),
                    );
                }
            }

            // Vòng phụ: các chip bo tròn bung ra từ vành cánh.
            let co = v.chips_open.clamp(0.0, 1.2);
            for chip in v.chips {
                let r = OUTER_R + (SUB_R - OUTER_R) * co;
                let (x, y) = geometry::polar(0.0, 0.0, r, chip.angle);
                self.set_transform(s, c + x * s, c + y * s);
                let h = chip.hover.clamp(0.0, 1.0);
                let a = op * co.min(1.0);
                let grow = if v.reduced_motion {
                    1.0
                } else {
                    1.0 + 0.08 * h
                };
                let rect = D2D_RECT_F {
                    left: -CHIP_W / 2.0 * grow,
                    top: -CHIP_H / 2.0 * grow,
                    right: CHIP_W / 2.0 * grow,
                    bottom: CHIP_H / 2.0 * grow,
                };
                let rr = D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: corner.min(CHIP_H / 2.0),
                    radiusY: corner.min(CHIP_H / 2.0),
                };
                self.set(theme::BG.mix(ink.mix(accent, 0.30), h).with_alpha(0.97 * a));
                self.dc.FillRoundedRectangle(&rr, &self.brush);
                self.set(theme::BORDER.mix(accent, h).with_alpha(a));
                self.dc
                    .DrawRoundedRectangle(&rr, &self.brush, 1.0 + 0.5 * h, None);
                let fg = theme::FG.mix(Rgba::hex(0xffffff, 1.0), h * 0.6);
                self.text(
                    chip.label,
                    &self.fmt_label,
                    0.0,
                    0.0,
                    CHIP_W - 10.0,
                    CHIP_H,
                    fg.with_alpha(a),
                );
            }

            // Nút tâm (Hủy).
            self.set_transform(s, c, c);
            let ch = v.center_hover.clamp(0.0, 1.0);
            let cr = DEAD_ZONE;
            let ell = D2D1_ELLIPSE {
                point: pt((0.0, 0.0)),
                radiusX: cr,
                radiusY: cr,
            };
            self.set(ink.mix(Rgba::hex(0x49252e, 1.0), ch).with_alpha(0.97 * op));
            self.dc.FillEllipse(&ell, &self.brush);
            self.set(accent.mix(theme::DANGER, ch).with_alpha(op));
            self.dc.DrawEllipse(&ell, &self.brush, 1.6, None);
            self.text(
                theme::CANCEL_ICON,
                &self.fmt_icon,
                0.0,
                if v.center_label.is_some() { -7.0 } else { 0.0 },
                30.0,
                30.0,
                theme::FG.mix(Rgba::hex(0xffa4a4, 1.0), ch).with_alpha(op),
            );
            if let Some(name) = v.center_label {
                self.text(
                    name,
                    &self.fmt_sub,
                    0.0,
                    13.0,
                    DEAD_ZONE * 2.0 - 16.0,
                    16.0,
                    theme::FG.with_alpha(op),
                );
            }

            // Dải gợi ý ở mép trên cửa sổ, trên chip 12h.
            if let Some(hint) = v.hint {
                self.set_transform(1.0, c, 18.0);
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: -205.0,
                        top: -13.0,
                        right: 205.0,
                        bottom: 13.0,
                    },
                    radiusX: 13.0,
                    radiusY: 13.0,
                };
                self.set(theme::accent_tint(0.98 * op));
                self.dc.FillRoundedRectangle(&rr, &self.brush);
                self.set(theme::accent().with_alpha(op));
                self.dc.DrawRoundedRectangle(&rr, &self.brush, 1.0, None);
                self.text(
                    hint,
                    &self.fmt_label,
                    0.0,
                    0.0,
                    396.0,
                    24.0,
                    Rgba::hex(0xffffff, op),
                );
            }

            self.set_transform(1.0, 0.0, 0.0);
            if self.dc.EndDraw(None, None).is_err() {
                self.device_lost = true;
                return;
            }
            let hr = self.swap_chain.Present(1, DXGI_PRESENT(0));
            if hr.is_err() {
                self.device_lost = true;
            }
        }
    }

    /// Xoá trắng swap chain (trong suốt) trước khi ẩn, tránh nháy khung cũ ở lần hiện sau.
    pub fn clear(&mut self) {
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&color(Rgba::hex(0, 0.0))));
            let _ = self.dc.EndDraw(None, None);
            let _ = self.swap_chain.Present(0, DXGI_PRESENT(0));
        }
    }
}
