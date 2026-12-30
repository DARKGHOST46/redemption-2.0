//! D3D11 + Direct2D device wrapper with Hardware/WARP selection, device-loss recovery, and idle trimming.

use crate::scene::GlassScene;
use crate::win::d2d_path::{paint_solid_azure_bar, paint_squircle_layer};
use crate::win::text::{TextEngine, paint_card_content, paint_panel_content};
use crate::{GlassBackendKind, GlassBoxLayer, GlassError, GlassRenderer};
use velvet_core::color::GlassPalette;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_MAP_OPTIONS_READ, D2D1CreateFactory, ID2D1Device, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGIDevice3};
use windows_core::Interface;
use windows_numerics::Matrix3x2;

fn create_d3d_device(prefer_warp: bool) -> Result<(ID3D11Device, GlassBackendKind), GlassError> {
    let order = if prefer_warp {
        [
            (D3D_DRIVER_TYPE_WARP, GlassBackendKind::DirectCompositionWarp),
            (
                D3D_DRIVER_TYPE_HARDWARE,
                GlassBackendKind::DirectCompositionHardware,
            ),
        ]
    } else {
        [
            (
                D3D_DRIVER_TYPE_HARDWARE,
                GlassBackendKind::DirectCompositionHardware,
            ),
            (D3D_DRIVER_TYPE_WARP, GlassBackendKind::DirectCompositionWarp),
        ]
    };

    let mut last_err = String::new();
    for (driver, kind) in order {
        let mut dev = None;
        let res = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                None,
            )
        };
        match res {
            Ok(()) => {
                if let Some(d3d) = dev {
                    return Ok((d3d, kind));
                }
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(GlassError::BackendUnavailable(format!(
        "D3D11CreateDevice failed: {last_err}"
    )))
}

/// Manages D3D11 + Direct2D rendering resources with automatic fallback and device-loss recovery.
pub struct GlassDevice {
    factory: ID2D1Factory1,
    d3d: ID3D11Device,
    d2d_device: ID2D1Device,
    backend: GlassBackendKind,
    prefer_warp: bool,
    pending_layers: Vec<GlassBoxLayer>,
}

impl GlassDevice {
    pub fn new(prefer_warp: bool) -> Result<Self, GlassError> {
        let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| GlassError::BackendUnavailable(format!("D2D1CreateFactory: {e}")))?;
        let (d3d, backend) = create_d3d_device(prefer_warp)?;
        let dxgi: IDXGIDevice = d3d
            .cast()
            .map_err(|e| GlassError::BackendUnavailable(format!("cast IDXGIDevice: {e}")))?;
        let d2d_device = unsafe { factory.CreateDevice(&dxgi) }
            .map_err(|e| GlassError::BackendUnavailable(format!("ID2D1Factory1::CreateDevice: {e}")))?;
        Ok(Self {
            factory,
            d3d,
            d2d_device,
            backend,
            prefer_warp,
            pending_layers: Vec::new(),
        })
    }

    pub fn factory(&self) -> &ID2D1Factory1 {
        &self.factory
    }

    pub fn d2d_device(&self) -> &ID2D1Device {
        &self.d2d_device
    }

    pub fn backend_kind(&self) -> GlassBackendKind {
        self.backend
    }

    /// Rebuilds D3D11 + Direct2D devices if the GPU driver reset or device was removed.
    pub fn recover_if_lost(&mut self) -> Result<bool, GlassError> {
        if unsafe { self.d3d.GetDeviceRemovedReason() }.is_ok() {
            return Ok(false);
        }
        let (d3d, backend) = create_d3d_device(self.prefer_warp)?;
        let dxgi: IDXGIDevice = d3d
            .cast()
            .map_err(|e| GlassError::BackendUnavailable(format!("cast IDXGIDevice: {e}")))?;
        let d2d_device = unsafe { self.factory.CreateDevice(&dxgi) }
            .map_err(|e| GlassError::BackendUnavailable(format!("ID2D1Factory1::CreateDevice: {e}")))?;
        self.d3d = d3d;
        self.d2d_device = d2d_device;
        self.backend = backend;
        Ok(true)
    }

    /// Releases cached GPU/Direct2D memory when panels close or go idle.
    pub fn trim_idle_resources(&self) {
        unsafe {
            self.d2d_device.ClearResources(0);
            if let Ok(dxgi3) = self.d3d.cast::<IDXGIDevice3>() {
                dxgi3.Trim();
            }
        }
    }

    /// Renders `layers` offscreen into tightly packed premultiplied BGRA8 pixels.
    pub fn render_offscreen_bgra(
        &self,
        width: u32,
        height: u32,
        scale: f32,
        layers: &[GlassBoxLayer],
    ) -> Result<Vec<u8>, GlassError> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let dc = unsafe {
            self.d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateDeviceContext: {e}")))?;

        let pixel_format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        let target_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let read_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let size = D2D_SIZE_U { width, height };
        let target = unsafe { dc.CreateBitmap(size, None, 0, &target_props) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(target): {e}")))?;
        let staging = unsafe { dc.CreateBitmap(size, None, 0, &read_props) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(staging): {e}")))?;

        unsafe {
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let s = scale.max(0.25);
            dc.SetTransform(&Matrix3x2 {
                M11: s,
                M12: 0.0,
                M21: 0.0,
                M22: s,
                M31: 0.0,
                M32: 0.0,
            });
        }

        let mut draw_err = None;
        for layer in layers {
            if let Err(err) = paint_squircle_layer(&dc, &self.factory, layer) {
                draw_err = Some(err);
                break;
            }
        }

        let end_res = unsafe { dc.EndDraw(None, None) };
        if let Some(err) = draw_err {
            return Err(err);
        }
        end_res.map_err(|_| GlassError::DeviceLost)?;

        unsafe {
            staging
                .CopyFromBitmap(None, &target, None)
                .map_err(|e| GlassError::BackendUnavailable(format!("CopyFromBitmap: {e}")))?;
            let mapped = staging
                .Map(D2D1_MAP_OPTIONS_READ)
                .map_err(|e| GlassError::BackendUnavailable(format!("Map: {e}")))?;
            let mut out = Vec::with_capacity((width * height * 4) as usize);
            let row_bytes = (width * 4) as usize;
            for y in 0..height as usize {
                let row = std::slice::from_raw_parts(mapped.bits.add(y * mapped.pitch as usize), row_bytes);
                out.extend_from_slice(row);
            }
            let _ = staging.Unmap();
            Ok(out)
        }
    }

    /// Renders a complete `GlassScene` (cards, DirectWrite text, chips, and optional floating panel)
    /// offscreen into tightly packed premultiplied BGRA8 pixels.
    pub fn render_scene_offscreen_bgra(
        &self,
        width: u32,
        height: u32,
        scale: f32,
        scene: &GlassScene,
        palette: &GlassPalette,
    ) -> Result<Vec<u8>, GlassError> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let text = TextEngine::new()?;
        let dc = unsafe {
            self.d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }
        .map_err(|e| GlassError::BackendUnavailable(format!("CreateDeviceContext: {e}")))?;

        let pixel_format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        };
        let target_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let read_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: pixel_format,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let size = D2D_SIZE_U { width, height };
        let target = unsafe { dc.CreateBitmap(size, None, 0, &target_props) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(target): {e}")))?;
        let staging = unsafe { dc.CreateBitmap(size, None, 0, &read_props) }
            .map_err(|e| GlassError::BackendUnavailable(format!("CreateBitmap(staging): {e}")))?;

        unsafe {
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let s = scale.max(0.25);
            dc.SetTransform(&Matrix3x2 {
                M11: s,
                M12: 0.0,
                M21: 0.0,
                M22: s,
                M31: 0.0,
                M32: 0.0,
            });
        }

        let mut draw_err = None;
        if scene.visible {
            if let Some(shell_spec) = scene.bar_shell {
                let focus_ratio = scene
                    .cards
                    .iter()
                    .find(|c| c.docked && (c.hovered || c.active))
                    .map(|c| {
                        ((c.spec.rect.center().x - shell_spec.rect.x) / shell_spec.rect.w.max(1.0))
                            .clamp(0.14, 0.86)
                    });
                if let Err(err) = paint_solid_azure_bar(&dc, &self.factory, shell_spec, palette, focus_ratio)
                {
                    draw_err = Some(err);
                }
            }
            if draw_err.is_none() {
                for card in &scene.cards {
                    if let Err(err) = paint_card_content(&dc, &self.factory, &text, card, palette) {
                        draw_err = Some(err);
                        break;
                    }
                }
            }
            if draw_err.is_none()
                && let Some(panel) = &scene.panel
                && let Err(err) = paint_panel_content(&dc, &self.factory, &text, panel, palette)
            {
                draw_err = Some(err);
            }
        }

        let end_res = unsafe { dc.EndDraw(None, None) };
        if let Some(err) = draw_err {
            return Err(err);
        }
        end_res.map_err(|_| GlassError::DeviceLost)?;

        unsafe {
            staging
                .CopyFromBitmap(None, &target, None)
                .map_err(|e| GlassError::BackendUnavailable(format!("CopyFromBitmap: {e}")))?;
            let mapped = staging
                .Map(D2D1_MAP_OPTIONS_READ)
                .map_err(|e| GlassError::BackendUnavailable(format!("Map: {e}")))?;
            let mut out = Vec::with_capacity((width * height * 4) as usize);
            let row_bytes = (width * 4) as usize;
            for y in 0..height as usize {
                let row = std::slice::from_raw_parts(mapped.bits.add(y * mapped.pitch as usize), row_bytes);
                out.extend_from_slice(row);
            }
            let _ = staging.Unmap();
            Ok(out)
        }
    }
}

impl GlassRenderer for GlassDevice {
    fn backend_kind(&self) -> GlassBackendKind {
        self.backend
    }

    fn begin_frame(&mut self) -> Result<(), GlassError> {
        let _ = self.recover_if_lost()?;
        self.pending_layers.clear();
        Ok(())
    }

    fn draw_glass_box(&mut self, layer: &GlassBoxLayer) -> Result<(), GlassError> {
        self.pending_layers.push(layer.clone());
        Ok(())
    }

    fn commit_frame(&mut self) -> Result<(), GlassError> {
        self.pending_layers.clear();
        Ok(())
    }

    fn trim_idle_resources(&mut self) {
        GlassDevice::trim_idle_resources(self);
    }
}
