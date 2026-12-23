//! Renderer Direct2D vẽ lên swap chain DirectComposition (cửa sổ trong suốt, không viền).
//! Khởi tạo D3D11 → D2D → DXGI swap chain → DComp theo pattern đã kiểm chứng của Dynamic-Island-Windows.

use crate::geometry::WINDOW_DIP;
use crate::pie::{color, mat, Art};
pub use crate::pie::{Chip, WheelView};
use crate::theme::Rgba;
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Bitmap1, ID2D1DeviceContext, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CREATION_PROPERTIES,
    D2D1_DEBUG_LEVEL_NONE, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_THREADING_MODE_SINGLE_THREADED,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

pub struct Renderer {
    _d3d: ID3D11Device,
    dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    _dcomp: (
        IDCompositionDevice,
        IDCompositionTarget,
        IDCompositionVisual,
    ),
    art: Art,
    pub phys: u32,
    pub dpi: f32,
    pub device_lost: bool,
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

            let art = Art::new(&dc)?;
            let mut r = Self {
                _d3d: d3d,
                dc,
                swap_chain,
                _dcomp: (dcomp, target, visual),
                art,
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

    /// Vẽ trọn 1 khung hình và present.
    pub fn draw(&mut self, v: &WheelView) {
        let c = WINDOW_DIP / 2.0;
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&color(Rgba::hex(0, 0.0))));
            self.art.draw(v, &mat(1.0, 0.0, c, c));
            if let Some(hint) = v.hint {
                self.art
                    .hint(hint, (c, 18.0), 1.0, v.opacity.clamp(0.0, 1.0));
            }
            self.dc.SetTransform(&mat(1.0, 0.0, 0.0, 0.0));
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
