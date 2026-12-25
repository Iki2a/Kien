//! Native GPU surface: D3D11 -> DXGI premultiplied swap chain -> DirectComposition.
//! Direct2D draws vectors and DirectWrite shapes the same Segoe UI font as WPF.
pub(crate) mod desktop;
mod lyric_icon;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use windows::{
    core::{w, Interface, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
};

fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn color(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: (c >> 24) as f32 / 255.,
    }
}
enum WindowVisual {
    Native(
        IDCompositionDevice,
        IDCompositionTarget,
        IDCompositionVisual,
    ),
    Glass(windows::UI::Composition::Desktop::DesktopWindowTarget),
}

struct PlayerGlass {
    visual: windows::UI::Composition::ContainerVisual,
    swap: IDXGISwapChain1,
    bitmap: ID2D1Bitmap1,
    pending: Cell<bool>,
}

// All Kien surfaces on a UI thread use one driver device. Contexts, targets
// and transforms stay independent. A weak cache releases it with the last window.
struct GraphicsDevice {
    device: ID3D11Device,
    factory: ID2D1Factory1,
    d2d: ID2D1Device,
}
impl GraphicsDevice {
    unsafe fn acquire() -> Result<std::rc::Rc<Self>> {
        use std::rc::{Rc, Weak};
        thread_local! {
            static OWNER: RefCell<Weak<GraphicsDevice>> = const { RefCell::new(Weak::new()) };
        }
        if let Some(shared) = OWNER.with(|slot| slot.borrow().upgrade()) {
            if shared.device.GetDeviceRemovedReason().is_ok() {
                return Ok(shared);
            }
        }
        let mut device = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        let device = device.unwrap();
        let dxgi: IDXGIDevice = device.cast()?;
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let d2d = factory.CreateDevice(&dxgi)?;
        let shared = Rc::new(Self {
            device,
            factory,
            d2d,
        });
        OWNER.with(|slot| *slot.borrow_mut() = Rc::downgrade(&shared));
        Ok(shared)
    }
}
pub struct Gpu {
    _device: std::rc::Rc<GraphicsDevice>,
    player_glass: Option<PlayerGlass>,
    pub(crate) desktop_font: bool,
    context: ID2D1DeviceContext,
    factory: ID2D1Factory1,
    write: IDWriteFactory,
    swap: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
    window: WindowVisual,
    brush: ID2D1SolidColorBrush,
    stroke: ID2D1StrokeStyle,
    formats: RefCell<HashMap<(u32, bool, bool, bool, bool), IDWriteTextFormat>>,
    layouts: RefCell<HashMap<(String, u32, bool, bool, u32, u32, bool), IDWriteTextLayout>>,
    lyric_paths: RefCell<HashMap<crate::word_motion::Icon, ID2D1PathGeometry>>,
    images: RefCell<HashMap<usize, ID2D1Bitmap1>>,
    glow_surface: RefCell<desktop::GlowSurface>,
    liquid: RefCell<desktop::Liquid>,
    lens_maps: RefCell<HashMap<(u32, u32), desktop::LensBuffers>>,
    frame_open: Cell<bool>,
    failure: RefCell<Option<String>>,
    capture: RefCell<Option<std::path::PathBuf>>,
    mask: RefCell<Option<ID2D1Geometry>>,
    width: u32,
    height: u32,
    page_transforms: RefCell<Vec<Matrix3x2>>,
    shelf_gradients: RefCell<Option<ShelfGradients>>,
    sleeve_mask: RefCell<Option<ID2D1LinearGradientBrush>>,
    lyric_mask: RefCell<Option<ID2D1LinearGradientBrush>>,
    accent_gradients: RefCell<HashMap<(u32, u32), ID2D1LinearGradientBrush>>,
}
struct ShelfGradients {
    key: (u32, u32, u32),
    mask: ID2D1LinearGradientBrush,
    wash: ID2D1LinearGradientBrush,
    pools: Vec<ID2D1RadialGradientBrush>,
}
impl Gpu {
    pub unsafe fn new(hwnd: isize, width: u32, height: u32, scale: f32) -> Result<Self> {
        Self::new_window(hwnd, width, height, scale, false)
    }

    pub unsafe fn new_window(
        hwnd: isize,
        width: u32,
        height: u32,
        scale: f32,
        glass: bool,
    ) -> Result<Self> {
        Self::create(hwnd, width, height, scale, glass, None)
    }
    pub(crate) unsafe fn new_player(
        hwnd: isize,
        width: u32,
        height: u32,
        scale: f32,
        panel: (f32, f32, f32),
    ) -> Result<Self> {
        Self::create(hwnd, width, height, scale, false, Some(panel))
    }
    unsafe fn create(
        hwnd: isize,
        width: u32,
        height: u32,
        scale: f32,
        glass: bool,
        panel: Option<(f32, f32, f32)>,
    ) -> Result<Self> {
        let shared = GraphicsDevice::acquire()?;
        let device = &shared.device;
        let dxgi: IDXGIDevice = device.cast()?;
        let adapter = dxgi.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;
        let swap = factory.CreateSwapChainForComposition(
            device,
            &DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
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
            },
            None,
        )?;
        let factory = shared.factory.clone();
        let context = shared
            .d2d
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let surface: IDXGISurface = swap.GetBuffer(0)?;
        let target = context.CreateBitmapFromDxgiSurface(
            &surface,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            }),
        )?;
        context.SetTarget(&target);
        context.SetTransform(&Matrix3x2 {
            M11: scale,
            M12: 0.,
            M21: 0.,
            M22: scale,
            M31: 0.,
            M32: 0.,
        });
        context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let mut player_glass = None;
        let window = if let Some((w, h, r)) = panel {
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let mut desc = swap.GetDesc1()?;
            desc.Width = (w * scale).ceil() as u32;
            desc.Height = (h * scale).ceil() as u32;
            let controls = factory.CreateSwapChainForComposition(device, &desc, None)?;
            let surface: IDXGISurface = controls.GetBuffer(0)?;
            let bitmap = context.CreateBitmapFromDxgiSurface(
                &surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: target.GetPixelFormat(),
                    dpiX: 96.,
                    dpiY: 96.,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    colorContext: std::mem::ManuallyDrop::new(None),
                }),
            )?;
            let (target, visual) =
                crate::settings_ui::compose_backdrop(hwnd, &controls, Some((&swap, r * scale)))?;
            player_glass = Some(PlayerGlass {
                visual,
                swap: controls,
                bitmap,
                pending: Cell::new(false),
            });
            WindowVisual::Glass(target)
        } else if glass {
            WindowVisual::Glass(crate::settings_ui::create_window_backdrop(hwnd, &swap)?)
        } else {
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = composition.CreateTargetForHwnd(HWND(hwnd as _), true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            WindowVisual::Native(composition, target, visual)
        };
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let brush = context.CreateSolidColorBrush(&color(0xffffffff), None)?;
        let base_factory: &ID2D1Factory = &factory;
        let stroke = base_factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.,
            },
            None,
        )?;
        Ok(Self {
            _device: shared,
            player_glass,
            desktop_font: false,
            context,
            factory,
            write,
            swap,
            target: Some(target),
            window,
            brush,
            stroke,
            formats: Default::default(),
            layouts: Default::default(),
            images: Default::default(),
            lyric_paths: Default::default(),
            glow_surface: Default::default(),
            liquid: Default::default(),
            lens_maps: Default::default(),
            frame_open: Cell::new(false),
            failure: Default::default(),
            capture: Default::default(),
            mask: Default::default(),
            width,
            height,
            page_transforms: Default::default(),
            shelf_gradients: Default::default(),
            sleeve_mask: Default::default(),
            lyric_mask: Default::default(),
            accent_gradients: Default::default(),
        })
    }
    pub fn failure(&self) -> Option<String> {
        self.failure.borrow().clone()
    }
    pub unsafe fn detach(&self) {
        // A HWND can own only one composition target for this layer. Remove
        // its visual tree before releasing the target and attaching a new one.
        match &self.window {
            WindowVisual::Native(device, target, _) => {
                let _ = target.SetRoot(None);
                if device.Commit().is_ok() {
                    let _ = device.WaitForCommitCompletion();
                }
            }
            WindowVisual::Glass(target) => {
                let _ = target.SetRoot(None);
            }
        }
    }
    pub unsafe fn resize(&mut self, width: u32, height: u32, scale: f32) -> Result<()> {
        if self.width == width && self.height == height {
            return Ok(());
        }
        if self.frame_open.replace(false) {
            self.context.EndDraw(None, None)?;
        }
        self.context.SetTarget(None);
        // Release every reference to the old back buffer before ResizeBuffers.
        self.target.take();
        self.swap.ResizeBuffers(
            0,
            width,
            height,
            DXGI_FORMAT_UNKNOWN,
            DXGI_SWAP_CHAIN_FLAG(0),
        )?;
        let surface: IDXGISurface = self.swap.GetBuffer(0)?;
        self.target = Some(self.context.CreateBitmapFromDxgiSurface(
            &surface,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            }),
        )?);
        self.context.SetTarget(self.target.as_ref().unwrap());
        self.context.SetTransform(&Matrix3x2 {
            M11: scale,
            M12: 0.,
            M21: 0.,
            M22: scale,
            M31: 0.,
            M32: 0.,
        });
        self.width = width;
        self.height = height;
        Ok(())
    }
    fn fail(&self, error: windows::core::Error) {
        if self.failure.borrow().is_none() {
            let message = format!("GPU rendering failed: {error}");
            let _ = std::fs::write(crate::model::data_dir().join("render-error.txt"), &message);
            *self.failure.borrow_mut() = Some(message);
        }
    }
    pub unsafe fn clear(&self) {
        if self.frame_open.replace(true) {
            let _ = self.context.EndDraw(None, None);
        }
        self.context.BeginDraw();
        self.context.Clear(Some(&color(0)));
    }
    pub(crate) fn commit_backdrop(&self) -> Option<windows::Foundation::IAsyncAction> {
        let WindowVisual::Glass(target) = &self.window else {
            return None;
        };
        target
            .Root()
            .ok()?
            .Compositor()
            .ok()?
            .RequestCommitAsync()
            .ok()
    }
    pub unsafe fn present(&self) {
        if !self.frame_open.replace(false) {
            return;
        }
        if let Err(e) = self.context.EndDraw(None, None) {
            self.fail(e);
            return;
        }
        self.release_unused_effects();
        if let Some(panel) = &self.player_glass {
            if panel.pending.replace(false) {
                if let Err(e) = panel.swap.Present(0, DXGI_PRESENT(0)).ok() {
                    self.fail(e);
                    return;
                }
            }
        }
        if let Some(path) = self.capture.borrow_mut().take() {
            if let Err(e) = self.save_frame(&path) {
                self.fail(e);
            }
        }
        if let Err(e) = self.swap.Present(0, DXGI_PRESENT(0)).ok() {
            self.fail(e);
        }
    }
    pub unsafe fn window_offset(&self, x: f32) {
        let WindowVisual::Native(device, _, visual) = &self.window else {
            return;
        };
        if let Err(e) = visual.SetOffsetX2(x) {
            self.fail(e);
        }
        if let Err(e) = device.Commit() {
            self.fail(e);
        }
    }
    pub fn request_capture(&self, path: &std::path::Path) {
        *self.capture.borrow_mut() = Some(path.to_owned());
    }
    unsafe fn save_frame(&self, path: &std::path::Path) -> Result<()> {
        let staging = self.context.CreateBitmap(
            D2D_SIZE_U {
                width: self.width,
                height: self.height,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            },
        )?;
        staging.CopyFromBitmap(None, self.target.as_ref().unwrap(), None)?;
        let mapped = staging.Map(D2D1_MAP_OPTIONS_READ)?;
        let saved = crate::render::save_pixels(
            path,
            self.width,
            self.height,
            mapped.pitch,
            mapped.bits as _,
        );
        staging.Unmap()?;
        if saved != 0 {
            return Err(windows::core::Error::from_win32());
        }
        Ok(())
    }
    pub unsafe fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        self.context
            .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    pub unsafe fn unclip(&self) {
        self.context.PopAxisAlignedClip();
    }
    unsafe fn layer(&self, mask: Option<ID2D1Geometry>, opacity: f32) {
        let mut parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rect(-10000., -10000., 20000., 20000.),
            geometricMask: std::mem::ManuallyDrop::new(mask),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2 {
                M11: 1.,
                M12: 0.,
                M21: 0.,
                M22: 1.,
                M31: 0.,
                M32: 0.,
            },
            opacity,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        self.context.PushLayer(&parameters, None);
        std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
    }
    pub unsafe fn begin_content(&self, opacity: f32) {
        self.layer(self.mask.borrow().clone(), opacity);
    }
    pub unsafe fn end_content(&self) {
        self.context.PopLayer();
    }
    pub unsafe fn begin_lyrics(&self, x: f32, y: f32, w: f32, h: f32) {
        self.vertical_mask(
            &self.lyric_mask,
            rect(x, y, w, h),
            y,
            y + h,
            [
                (0., 0x00ffffff),
                (0.08, 0x1affffff),
                (0.18, 0x80ffffff),
                (0.30, 0xe6ffffff),
                (0.38, 0xffffffff),
                (0.62, 0xffffffff),
                (0.70, 0xe6ffffff),
                (0.82, 0x80ffffff),
                (0.92, 0x1affffff),
                (1., 0x00ffffff),
            ],
        );
    }
    pub(crate) unsafe fn begin_sleeve_fade(&self, x: f32, y: f32, side: f32, amount: f32) {
        let pad = (1. - amount) * side * 0.1;
        self.vertical_mask(
            &self.sleeve_mask,
            rect(x, y, side, side),
            y - pad,
            y + side + pad,
            [(0., 0xffffffff), (0.85, 0xffffffff), (1., 0x00ffffff)],
        );
    }
    unsafe fn vertical_mask<const N: usize>(
        &self,
        cache: &RefCell<Option<ID2D1LinearGradientBrush>>,
        bounds: D2D_RECT_F,
        y: f32,
        end: f32,
        colors: [(f32, u32); N],
    ) {
        if cache.borrow().is_none() {
            let rt: &ID2D1RenderTarget = &self.context;
            let stops = colors.map(|(position, c)| D2D1_GRADIENT_STOP {
                position,
                color: color(c),
            });
            if let Ok(stops) =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                if let Ok(brush) = rt.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: pt(0., y),
                        endPoint: pt(0., end),
                    },
                    None,
                    &stops,
                ) {
                    *cache.borrow_mut() = Some(brush);
                }
            }
        }
        let cached = cache.borrow();
        if let Some(brush) = cached.as_ref() {
            brush.SetStartPoint(pt(0., y));
            brush.SetEndPoint(pt(0., end));
        }
        self.masked_layer(bounds, cached.as_ref());
    }
    unsafe fn masked_layer(&self, bounds: D2D_RECT_F, brush: Option<&ID2D1LinearGradientBrush>) {
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2 {
                M11: 1.,
                M12: 0.,
                M21: 0.,
                M22: 1.,
                M31: 0.,
                M32: 0.,
            },
            opacity: 1.,
            opacityBrush: std::mem::ManuallyDrop::new(brush.and_then(|b| b.cast().ok())),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        self.context.PushLayer(&layer, None);
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    pub unsafe fn end_lyrics(&self) {
        self.context.PopLayer();
    }
    unsafe fn shelf_brushes(&self, left: f32, w: f32, h: f32) -> Result<ShelfGradients> {
        let rt: &ID2D1RenderTarget = &self.context;
        let make_stops = |stops: &[D2D1_GRADIENT_STOP]| {
            rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        };
        let mask = rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: pt(left, h),
                endPoint: pt(left, 0.),
            },
            None,
            &make_stops(&[
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: color(0xffffffff),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.42,
                    color: color(0x8cffffff),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.78,
                    color: color(0x14ffffff),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(0x00ffffff),
                },
            ])?,
        )?;
        let palette = [0xff28aaf0u32, 0xff3468ec, 0xff684ede];
        let wash = rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: pt(left, 0.),
                endPoint: pt(left + w, 0.),
            },
            None,
            &make_stops(
                &palette
                    .iter()
                    .enumerate()
                    .map(|(i, c)| D2D1_GRADIENT_STOP {
                        position: i as f32 / 2.,
                        color: color(*c),
                    })
                    .collect::<Vec<_>>(),
            )?,
        )?;
        let mut pools = vec![];
        for c in palette {
            let bright = 0xff000000
                | ((((c >> 16) & 255) + 51).min(255) << 16)
                | ((((c >> 8) & 255) + 51).min(255) << 8)
                | ((c & 255) + 51).min(255);
            let stops = make_stops(&[
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: color(bright),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: color((c & 0xffffff) | 0x73000000),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(c & 0xffffff),
                },
            ])?;
            pools.push(rt.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: pt(left + w / 2., h),
                    gradientOriginOffset: pt(0., 0.),
                    radiusX: 170.,
                    radiusY: 170.,
                },
                None,
                &stops,
            )?);
        }
        Ok(ShelfGradients {
            key: (left.to_bits(), w.to_bits(), h.to_bits()),
            mask,
            wash,
            pools,
        })
    }
    pub unsafe fn shelf_light(
        &self,
        left: f32,
        w: f32,
        h: f32,
        hover: f32,
        fraction: f32,
        drop_time: Option<f32>,
    ) {
        let (base, pool, rise) = crate::visual_effects::light_levels(hover, drop_time);
        if base < 0.004 && pool < 0.004 && drop_time.is_none() {
            return;
        }
        let key = (left.to_bits(), w.to_bits(), h.to_bits());
        if self.shelf_gradients.borrow().as_ref().map(|b| b.key) != Some(key) {
            match self.shelf_brushes(left, w, h) {
                Ok(b) => *self.shelf_gradients.borrow_mut() = Some(b),
                Err(e) => {
                    self.fail(e);
                    return;
                }
            }
        }
        let cached = self.shelf_gradients.borrow();
        let b = cached.as_ref().unwrap();
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rect(left, 0., w, h),
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2 {
                M11: 1.,
                M12: 0.,
                M21: 0.,
                M22: 1.,
                M31: 0.,
                M32: 0.,
            },
            opacity: 1.,
            opacityBrush: std::mem::ManuallyDrop::new(b.mask.cast().ok()),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        self.context.PushLayer(&layer, None);
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
        let bounds = rect(left, 0., w, h);
        b.wash.SetOpacity(base);
        self.context.FillRectangle(&bounds, &b.wash);
        let f = fraction.clamp(0., 1.);
        let index = if f < 0.5 { 0 } else { 1 };
        let mix = if f < 0.5 { f * 2. } else { (f - 0.5) * 2. };
        let x = left + f * w;
        let radius = (170. + 60. * rise) * w / 420.;
        for (i, weight) in [(index, 1. - mix), (index + 1, mix)] {
            let brush = &b.pools[i];
            brush.SetCenter(pt(x, h + 18. * h / 140.));
            brush.SetRadiusX(radius);
            brush.SetRadiusY(radius);
            brush.SetOpacity(pool * weight);
            self.context.FillRectangle(&bounds, brush);
        }
        if let Some(t) = drop_time.filter(|t| *t < 1.4) {
            let q = 1. - (1. - t / 1.4).powi(3);
            let radius = (24. + 430. * q) * w / 420.;
            let band = 30. * w / 420.;
            let outer = radius + band;
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: ((radius - band) / outer).clamp(0., 1.),
                    color: color(0x00c8ecff),
                },
                D2D1_GRADIENT_STOP {
                    position: radius / outer,
                    color: color((((0.22 * (1. - q) * 255.).round() as u32) << 24) | 0xc8ecff),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(0x00c8ecff),
                },
            ];
            let rt: &ID2D1RenderTarget = &self.context;
            if let Ok(stops) =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                if let Ok(brush) = rt.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: pt(x, h - 14. * h / 140.),
                        gradientOriginOffset: pt(0., 0.),
                        radiusX: outer,
                        radiusY: outer,
                    },
                    None,
                    &stops,
                ) {
                    self.context.FillRectangle(&bounds, &brush);
                }
            }
        }
        self.context.PopLayer();
    }
    pub unsafe fn begin_panel(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let mask = self
            .factory
            .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                rect: rect(x, y, w, h),
                radiusX: r,
                radiusY: r,
            })
            .ok()
            .and_then(|shape| shape.cast().ok());
        self.layer(mask, 1.);
    }
    pub unsafe fn begin_page(&self, opacity: f32, dx: f32, dy: f32, scale: f32, cx: f32, cy: f32) {
        let mut base = Matrix3x2::default();
        self.context.GetTransform(&mut base);
        self.page_transforms.borrow_mut().push(base);
        self.layer(None, opacity);
        let tx = cx * (1. - scale) + dx;
        let ty = cy * (1. - scale) + dy;
        self.context.SetTransform(&Matrix3x2 {
            M11: base.M11 * scale,
            M12: base.M12 * scale,
            M21: base.M21 * scale,
            M22: base.M22 * scale,
            M31: base.M31 + tx * base.M11 + ty * base.M21,
            M32: base.M32 + tx * base.M12 + ty * base.M22,
        });
    }
    pub unsafe fn end_page(&self) {
        if let Some(base) = self.page_transforms.borrow_mut().pop() {
            self.context.SetTransform(&base);
            self.context.PopLayer();
        }
    }
    pub unsafe fn bezier(&self, p: [(f32, f32); 4], width: f32, c: u32) {
        let Ok(path) = self.factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = path.Open() else {
            return;
        };
        sink.BeginFigure(pt(p[0].0, p[0].1), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt(p[1].0, p[1].1),
            point2: pt(p[2].0, p[2].1),
            point3: pt(p[3].0, p[3].1),
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if sink.Close().is_ok() {
            self.brush.SetColor(&color(c));
            self.context
                .DrawGeometry(&path, &self.brush, width, &self.stroke);
        }
    }
    pub unsafe fn stroke_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: u32) {
        self.brush.SetColor(&color(c));
        let shape = D2D1_ROUNDED_RECT {
            rect: rect(x, y, w, h),
            radiusX: r,
            radiusY: r,
        };
        self.context
            .DrawRoundedRectangle(&shape, &self.brush, width, None);
    }
    pub unsafe fn dashed_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let factory: &ID2D1Factory = &self.factory;
        let style = factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_FLAT,
                endCap: D2D1_CAP_STYLE_FLAT,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.,
                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                dashOffset: 0.,
            },
            Some(&[3., 3.]),
        );
        if let Ok(style) = style {
            self.brush.SetColor(&color(c));
            self.context.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, w, h),
                    radiusX: r,
                    radiusY: r,
                },
                &self.brush,
                0.96,
                &style,
            );
        }
    }
    pub(crate) unsafe fn glass_rim(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        light: bool,
    ) {
        let shape = |inset: f32| D2D1_ROUNDED_RECT {
            rect: rect(x + inset, y + inset, w - 2. * inset, h - 2. * inset),
            radiusX: r - inset,
            radiusY: r - inset,
        };
        let circle = w <= 2.1 * r;
        let edge = shape(stroke * 0.55);
        // Keep the center clear. Two opposed highlights taper along the rim
        // and a wider reflection softens the transition into the glass.
        let base = if light { 0x37172130 } else { 0x34c9e6ff };
        self.brush.SetColor(&color(base));
        self.context
            .DrawRoundedRectangle(&edge, &self.brush, stroke * 0.85, None);
        if let Some(wash) = self.horizontal_gradient(
            x,
            y,
            w,
            if circle { 0x26c4dcff } else { 0x14b7d6ff },
            0x0affffff,
        ) {
            wash.SetEndPoint(pt(x + w, y + h));
            self.context.FillRoundedRectangle(&shape(0.), &wash);
        }
        for sign in [1., -1.] {
            let corner = r * 0.293;
            let sx = x + w * 0.5 - sign * (w * 0.5 - corner);
            let sy = y + h * 0.5 - sign * (h * 0.5 - corner);
            let reach = if circle { w * 0.35 } else { h * 0.225 };
            for (width, run, shine) in [(3.2, 1.7, 0x24c9e6ff), (1., 1., 0xf5ffffff)] {
                if let Some(brush) =
                    self.horizontal_gradient(sx, sy, reach, shine, shine & 0xffffff)
                {
                    brush.SetEndPoint(pt(sx + sign * reach * run, sy + sign * reach * run));
                    self.context.DrawRoundedRectangle(
                        &shape(width * stroke * 0.5),
                        &brush,
                        width * stroke,
                        None,
                    );
                }
            }
        }
    }
    pub unsafe fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        self.brush.SetColor(&color(c));
        self.context.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: rect(x, y, w, h),
                radiusX: r.min(w / 2.).min(h / 2.),
                radiusY: r.min(w / 2.).min(h / 2.),
            },
            &self.brush,
        );
    }
    unsafe fn horizontal_gradient(
        &self,
        x: f32,
        y: f32,
        w: f32,
        from: u32,
        to: u32,
    ) -> Option<ID2D1LinearGradientBrush> {
        if !self.accent_gradients.borrow().contains_key(&(from, to)) {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: color(from),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(to),
                },
            ];
            let rt: &ID2D1RenderTarget = &self.context;
            if let Ok(collection) =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                if let Ok(brush) = rt.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: pt(x, y),
                        endPoint: pt(x + w, y),
                    },
                    None,
                    &collection,
                ) {
                    let mut cache = self.accent_gradients.borrow_mut();
                    if cache.len() >= 64 {
                        cache.clear();
                    }
                    cache.insert((from, to), brush);
                }
            }
        }
        if let Some(brush) = self.accent_gradients.borrow().get(&(from, to)) {
            brush.SetStartPoint(pt(x, y));
            brush.SetEndPoint(pt(x + w, y));
            return Some(brush.clone());
        }
        None
    }
    pub(crate) unsafe fn side_shade(&self, width: f32, height: f32, top: f32) {
        if let Some(brush) = self.horizontal_gradient(0., top, width, 0x00000000, 0xb0000000) {
            brush.SetEndPoint(pt(0., height));
            self.context
                .FillRectangle(&rect(0., top, width, height - top), &brush);
        }
    }
    pub(crate) unsafe fn begin_cover_fade(&self, start: f32, end: f32, height: f32) {
        let brush = self.horizontal_gradient(start, 0., end - start, 0xffffffff, 0x00ffffff);
        self.masked_layer(rect(0., 0., end, height), brush.as_ref());
    }
    pub unsafe fn gradient_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, from: u32, to: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        if let Some(brush) = self.horizontal_gradient(x, y, w, from, to) {
            self.context.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect(x, y, w, h),
                    radiusX: r.min(w / 2.).min(h / 2.),
                    radiusY: r.min(w / 2.).min(h / 2.),
                },
                &brush,
            );
        } else {
            self.rect(x, y, w, h, r, from);
        }
    }
    pub unsafe fn circle(&self, x: f32, y: f32, d: f32, c: u32) {
        self.brush.SetColor(&color(c));
        self.context.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt(x + d / 2., y + d / 2.),
                radiusX: d / 2.,
                radiusY: d / 2.,
            },
            &self.brush,
        );
    }
    pub unsafe fn line(&self, x: f32, y: f32, x2: f32, y2: f32, width: f32, c: u32) {
        self.brush.SetColor(&color(c));
        self.context
            .DrawLine(pt(x, y), pt(x2, y2), &self.brush, width, &self.stroke);
    }
    pub unsafe fn polygon(&self, points: &[(f32, f32)], c: u32) {
        if points.len() < 3 {
            return;
        }
        if let Ok(path) = self.factory.CreatePathGeometry() {
            if let Ok(sink) = path.Open() {
                sink.BeginFigure(pt(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
                for &(x, y) in &points[1..] {
                    sink.AddLine(pt(x, y));
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok() {
                    self.brush.SetColor(&color(c));
                    self.context.FillGeometry(&path, &self.brush, None);
                }
            }
        }
    }
    pub unsafe fn arc(&self, x: f32, y: f32, d: f32, start: f32, sweep: f32, width: f32, c: u32) {
        if sweep.abs() >= 359.99 {
            self.brush.SetColor(&color(c));
            self.context.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt(x + d / 2., y + d / 2.),
                    radiusX: d / 2.,
                    radiusY: d / 2.,
                },
                &self.brush,
                width,
                &self.stroke,
            );
            return;
        }
        if sweep.abs() < 0.01 {
            return;
        }
        if let Ok(path) = self.factory.CreatePathGeometry() {
            if let Ok(sink) = path.Open() {
                let r = d / 2.;
                let a = start.to_radians();
                let b = (start + sweep).to_radians();
                sink.BeginFigure(
                    pt(x + r + r * a.cos(), y + r + r * a.sin()),
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt(x + r + r * b.cos(), y + r + r * b.sin()),
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.,
                    sweepDirection: if sweep > 0. {
                        D2D1_SWEEP_DIRECTION_CLOCKWISE
                    } else {
                        D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                    },
                    arcSize: if sweep.abs() > 180. {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    self.brush.SetColor(&color(c));
                    self.context
                        .DrawGeometry(&path, &self.brush, width, &self.stroke);
                }
            }
        }
    }
    pub unsafe fn notch(
        &self,
        left: f32,
        w: f32,
        h: f32,
        accent: Option<u32>,
        corner: f32,
        floating: bool,
        alpha: u8,
    ) {
        let Ok(path) = self.factory.CreatePathGeometry() else {
            return;
        };
        let Ok(s) = path.Open() else {
            return;
        };
        let r = corner.min(h / 2.);
        let sh = crate::visual_effects::notch_shoulder(h);
        let right = left + w;
        if floating {
            let points = crate::visual_effects::notch_outline(w, h, true);
            s.BeginFigure(pt(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for &(x, y) in &points[1..] {
                s.AddLine(pt(x, y));
            }
        } else {
            s.BeginFigure(pt(left - sh, 0.), D2D1_FIGURE_BEGIN_FILLED);
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(left - sh * 0.44771525, 0.),
                point2: pt(left, sh * 0.44771525),
                point3: pt(left, sh),
            });
            let (sx, sy, bx, hx, hy, handle) = crate::visual_effects::notch_lower(h, r);
            s.AddLine(pt(left + sx, sy));
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(left + sx + hx, sy + hy),
                point2: pt(left + bx - handle, h),
                point3: pt(left + bx, h),
            });
            s.AddLine(pt(right - bx, h));
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(right - bx + handle, h),
                point2: pt(right - sx - hx, sy + hy),
                point3: pt(right - sx, sy),
            });
            s.AddLine(pt(right, sh));
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(right, sh * 0.44771525),
                point2: pt(right + sh * 0.44771525, 0.),
                point3: pt(right + sh, 0.),
            });
        }
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
        if s.Close().is_err() {
            return;
        }
        *self.mask.borrow_mut() = path.cast().ok();
        let mut filled = false;
        if let Some(c) = accent {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: color((alpha as u32) << 24),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: color(((alpha as u32) << 24) | c & 0xffffff),
                },
            ];
            let rt: &ID2D1RenderTarget = &self.context;
            if let Ok(stops) =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                if let Ok(brush) = rt.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: pt(0., 0.),
                        endPoint: pt(0., h),
                    },
                    None,
                    &stops,
                ) {
                    self.context.FillGeometry(&path, &brush, None);
                    filled = true;
                }
            }
        }
        if !filled {
            self.brush.SetColor(&color((alpha as u32) << 24));
            self.context.FillGeometry(&path, &self.brush, None);
        }
    }
    unsafe fn layout(
        &self,
        text: &str,
        w: f32,
        h: f32,
        size: f32,
        bold: bool,
        center: bool,
        wrap: bool,
    ) -> Option<IDWriteTextLayout> {
        let size_key = (size * 4.).round().max(1.) as u32;
        let quantized_size = size_key as f32 / 4.;
        let key = (
            text.to_string(),
            size_key,
            bold,
            center,
            w.to_bits(),
            h.to_bits(),
            wrap,
        );
        if let Some(l) = self.layouts.borrow().get(&key) {
            return Some(l.clone());
        }
        let symbol = text.chars().all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c));
        let fk = (size_key, bold, center, symbol, wrap);
        if !self.formats.borrow().contains_key(&fk) {
            let f = self
                .write
                .CreateTextFormat(
                    if symbol {
                        w!("Segoe MDL2 Assets")
                    } else if self.desktop_font && bold {
                        w!("Segoe UI Variable Display")
                    } else {
                        w!("Segoe UI")
                    },
                    None,
                    if bold {
                        if quantized_size >= 17. {
                            DWRITE_FONT_WEIGHT_BOLD
                        } else {
                            DWRITE_FONT_WEIGHT_SEMI_BOLD
                        }
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    quantized_size,
                    w!("en-us"),
                )
                .ok()?;
            let _ = f.SetTextAlignment(if center {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else {
                DWRITE_TEXT_ALIGNMENT_LEADING
            });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if let Ok(sign) = self.write.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    },
                    &sign,
                );
            }
            let mut formats = self.formats.borrow_mut();
            if formats.len() >= 64 {
                formats.clear();
            }
            formats.insert(fk, f);
        }
        let f = self.formats.borrow().get(&fk)?.clone();
        let layout = self
            .write
            .CreateTextLayout(
                &text.encode_utf16().collect::<Vec<_>>(),
                &f,
                w.max(1.),
                h.max(1.),
            )
            .ok()?;
        let mut cache = self.layouts.borrow_mut();
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(key, layout.clone());
        Some(layout)
    }
    pub unsafe fn measure(&self, text: &str, size: f32) -> f32 {
        self.measure_text(text, size, true)
    }
    pub unsafe fn measure_text(&self, text: &str, size: f32, bold: bool) -> f32 {
        let Some(l) = self.layout(text, 10000., 100., size, bold, false, false) else {
            return 0.;
        };
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = l.GetMetrics(&mut m);
        m.widthIncludingTrailingWhitespace
    }
    pub unsafe fn text(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        bold: bool,
        c: u32,
        center: bool,
    ) {
        if text.is_empty() || w <= 0. || h <= 0. {
            return;
        }
        if let Some(l) = self.layout(text, w, h, size, bold, center, h >= 45. && size <= 18.) {
            self.brush.SetColor(&color(c));
            self.context
                .DrawTextLayout(pt(x, y), &l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    pub unsafe fn wrapped_line_count(&self, text: &str, w: f32, size: f32) -> u32 {
        let Some(layout) = self.layout(text, w, 1000., size, true, false, true) else {
            return 1;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let _ = layout.GetMetrics(&mut metrics);
        metrics.lineCount
    }
    pub unsafe fn staged_word(
        &self,
        p: crate::word_motion::Pose<'_>,
        cx: f32,
        cy: f32,
        height: f32,
        lens: bool,
        foreground: u32,
    ) {
        use crate::word_motion::bend;
        // A fixed em keeps DirectWrite layouts reusable throughout the slide.
        let Some(layout) = self.layout(p.text, 4096., 64., 40., true, true, false) else {
            return;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut metrics).is_err() {
            return;
        }
        let width = metrics.width / 40.;
        let mut origin = -32.;
        if self.desktop_font {
            let mut info = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            if layout.GetLineMetrics(Some(&mut info), &mut count).is_ok() {
                origin = 0.36 * 40. - info[0].baseline - (64. - info[0].height) * 0.5;
            }
        }
        let extra = if p.icon.is_some() { 0.66 } else { 0. };
        let em = p.em.min(1.30 / (width + extra).max(0.01));
        let limit = (0.76 - (width + extra) * em * 0.5).max(0.);
        let center = p.x.clamp(-limit, limit);
        let side = if p.after { 1. } else { -1. };
        let x = center - side * extra * em * 0.5;
        let px = em * height;
        let ink = |opacity: f32| {
            ((255. * opacity.clamp(0., 1.)).round() as u32) << 24 | (foreground & 0xffffff)
        };
        let mut base = Matrix3x2::default();
        self.context.GetTransform(&mut base);
        let half = em * (width * 0.5 + 0.24);
        let strips = if lens {
            // Keep strip boundaries attached to the same glyph positions during scaling.
            ((width * 5. + 3.).ceil() as usize).clamp(6, 56)
        } else {
            1
        };
        let project = |u: f32, v: f32| if lens { bend(u, v) } else { (u, v) };
        let edge = |i: usize| x + half * (2. * i as f32 / strips as f32 - 1.);
        for i in 0..strips {
            let l = edge(i);
            let r = edge(i + 1);
            let a = project(l, p.y);
            let b = project(r, p.y);
            let mid = (l + r) * 0.5;
            let top = project(mid, p.y - em * 0.46);
            let bottom = project(mid, p.y + em * 0.46);
            let sx = (b.0 - a.0) / (r - l);
            let sy = (bottom.1 - top.1) / (em * 0.92);
            let slope = (b.1 - a.1) / (r - l) + p.angle;
            let shear = -p.lean * sx - p.angle;
            let dx = cx + height * (a.0 + (x - l) * sx);
            let dy = cy + height * ((top.1 + bottom.1) * 0.5 + (x - mid) * slope);
            if lens {
                self.context.PushAxisAlignedClip(
                    &rect(
                        cx + a.0 * height,
                        cy - height * 0.5,
                        (b.0 - a.0) * height,
                        height,
                    ),
                    D2D1_ANTIALIAS_MODE_ALIASED,
                );
            }
            let transform = |skew: f32| Matrix3x2 {
                M11: (sx * base.M11 + slope * base.M21) * px / 40.,
                M12: (sx * base.M12 + slope * base.M22) * px / 40.,
                M21: (skew * base.M11 + sy * base.M21) * px / 40.,
                M22: (skew * base.M12 + sy * base.M22) * px / 40.,
                M31: base.M31 + dx * base.M11 + dy * base.M21,
                M32: base.M32 + dx * base.M12 + dy * base.M22,
            };
            if p.panel > 0. {
                self.context.SetTransform(&transform(-p.angle));
                self.rect(
                    -20. * width - 3.6,
                    -24.8,
                    40. * width + 7.2,
                    47.2,
                    2.,
                    ink(p.opacity * p.panel * 0.13),
                );
            }
            self.context.SetTransform(&transform(shear));
            self.brush.SetColor(&color(ink(p.opacity)));
            self.context.DrawTextLayout(
                pt(-2048., origin),
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
            );
            self.context.SetTransform(&base);
            if lens {
                self.unclip();
            }
        }
        if let Some(icon) = p.icon {
            let (u, v) = project(center + side * (width * 0.5 + 0.10) * em, p.y);
            let size = (px * 0.46 * 4.).round() / 4.;
            self.lyric_icon(
                icon,
                cx + height * u,
                cy + height * v,
                size,
                ink(p.opacity * 0.8),
            );
        }
    }
    pub unsafe fn lyric_text(
        &self,
        text: &str,
        words: &[crate::lyrics::Word],
        position: f64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        color_value: u32,
    ) {
        let Some(layout) = self.layout(text, w, h, size, true, false, true) else {
            return;
        };
        self.brush.SetColor(&color(if words.is_empty() {
            color_value
        } else {
            0xff74747e
        }));
        self.context
            .DrawTextLayout(pt(x, y), &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        if words.is_empty() {
            return;
        }
        let mut completed = 0_u32;
        let mut current = 0_u32;
        let mut fraction = 0_f32;
        for (i, word) in words.iter().enumerate() {
            if position < word.at {
                break;
            }
            if let Some(next) = words.get(i + 1).filter(|n| position < n.at) {
                current = word.text.encode_utf16().count() as u32;
                fraction =
                    ((position - word.at) / (next.at - word.at).max(0.01)).clamp(0., 1.) as f32;
                break;
            }
            completed += word.text.encode_utf16().count() as u32;
        }
        let length = text.encode_utf16().count() as u32;
        completed = completed.min(length);
        current = current.min(length - completed);
        for (start, len, part) in [(0, completed, 1.), (completed, current, fraction)] {
            if len == 0 || part <= 0. {
                continue;
            }
            let mut count = 0;
            let _ = layout.HitTestTextRange(start, len, x, y, None, &mut count);
            if count == 0 {
                continue;
            }
            let mut ranges = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            if layout
                .HitTestTextRange(start, len, x, y, Some(&mut ranges), &mut count)
                .is_err()
            {
                continue;
            }
            ranges.truncate(count as usize);
            let mut remaining = ranges.iter().map(|r| r.width).sum::<f32>() * part;
            for range in ranges {
                let width = remaining.min(range.width);
                if width <= 0. {
                    break;
                }
                self.clip(range.left, range.top, width, range.height);
                self.brush.SetColor(&color(color_value));
                self.context.DrawTextLayout(
                    pt(x, y),
                    &layout,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
                self.unclip();
                remaining -= width;
            }
        }
    }
    pub(crate) unsafe fn cache_image(
        &self,
        key: usize,
        pixels: impl FnOnce() -> Option<(u32, u32, Vec<u8>)>,
    ) {
        if !self.images.borrow().contains_key(&key) {
            if let Some((w, h, p)) = pixels() {
                if let Ok(b) = self.context.CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(p.as_ptr() as _),
                    w * 4,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.,
                        dpiY: 96.,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        colorContext: std::mem::ManuallyDrop::new(None),
                    },
                ) {
                    let mut cache = self.images.borrow_mut();
                    if cache.len() >= 8 {
                        cache.clear();
                    }
                    cache.insert(key, b);
                }
            }
        }
    }
    pub unsafe fn image(
        &self,
        key: usize,
        pixels: impl FnOnce() -> Option<(u32, u32, Vec<u8>)>,
        x: f32,
        y: f32,
        size: f32,
        contain: bool,
        radius: f32,
    ) {
        self.image_opacity(key, pixels, x, y, size, contain, radius, 1.);
    }
    pub(crate) unsafe fn image_opacity(
        &self,
        key: usize,
        pixels: impl FnOnce() -> Option<(u32, u32, Vec<u8>)>,
        x: f32,
        y: f32,
        size: f32,
        contain: bool,
        radius: f32,
        opacity: f32,
    ) {
        self.cache_image(key, pixels);
        if let Some(b) = self.images.borrow().get(&key) {
            let radius = radius.clamp(0., size / 2.);
            let clipped = if radius > 0.01 {
                let geometry = self
                    .factory
                    .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                        rect: rect(x, y, size, size),
                        radiusX: radius,
                        radiusY: radius,
                    })
                    .ok();
                if let Some(geometry) = geometry {
                    self.layer(geometry.cast().ok(), 1.);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            let dc: &ID2D1RenderTarget = &self.context;
            let dimensions = b.GetSize();
            let side = dimensions.width.min(dimensions.height);
            let source = rect(
                (dimensions.width - side) / 2.,
                (dimensions.height - side) / 2.,
                side,
                side,
            );
            let (destination, source) = if contain {
                let (dx, dy, w, h) =
                    crate::visual_effects::contain_image(dimensions.width, dimensions.height, size);
                (
                    rect(x + dx, y + dy, w, h),
                    rect(0., 0., dimensions.width, dimensions.height),
                )
            } else {
                (rect(x, y, size, size), source)
            };
            dc.DrawBitmap(
                b,
                Some(&destination),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&source),
            );
            if clipped {
                self.context.PopLayer();
            }
        }
    }
    pub(crate) fn move_image(&self, from: usize, to: usize) {
        let mut images = self.images.borrow_mut();
        images.remove(&to);
        if let Some(bitmap) = images.remove(&from) {
            images.insert(to, bitmap);
        }
    }
    pub fn remove_image(&self, key: usize) {
        self.images.borrow_mut().remove(&key);
    }
}
