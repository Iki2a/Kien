// Direct2D/DirectWrite/DirectComposition render the live app. GDI+ is retained
// only for decoding shell/artwork images, PNG export and an explicit fallback.
use crate::native::*;
use std::{ffi::c_void, ptr::null_mut};
type P = *mut c_void;
#[repr(C)]
struct Startup {
    version: u32,
    callback: P,
    background: i32,
    codecs: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct R {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    scan: P,
    reserved: usize,
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdipBitmapLockBits(
        bitmap: P,
        rect: *const crate::native::Rect,
        flags: u32,
        format: i32,
        data: *mut BitmapData,
    ) -> i32;
    fn GdipBitmapUnlockBits(bitmap: P, data: *mut BitmapData) -> i32;
    fn GdipBitmapGetPixel(bitmap: P, x: i32, y: i32, color: *mut u32) -> i32;
    fn GdipCreateLineBrushFromRect(
        rect: *const R,
        color: u32,
        color2: u32,
        mode: i32,
        wrap: i32,
        brush: *mut P,
    ) -> i32;
    fn GdipMeasureString(
        g: P,
        text: *const u16,
        len: i32,
        font: P,
        layout: *const R,
        format: P,
        bounds: *mut R,
        fitted: *mut i32,
        lines: *mut i32,
    ) -> i32;
    fn GdipSetClipRect(g: P, x: f32, y: f32, w: f32, h: f32, mode: i32) -> i32;
    fn GdipResetClip(g: P) -> i32;
    fn GdiplusStartup(token: *mut usize, input: *const Startup, output: P) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromScan0(
        w: i32,
        h: i32,
        stride: i32,
        format: i32,
        scan: P,
        image: *mut P,
    ) -> i32;
    fn GdipGetImageGraphicsContext(image: P, g: *mut P) -> i32;
    fn GdipDeleteGraphics(g: P) -> i32;
    fn GdipDisposeImage(image: P) -> i32;
    fn GdipGraphicsClear(g: P, color: u32) -> i32;
    fn GdipSetSmoothingMode(g: P, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(g: P, hint: i32) -> i32;
    fn GdipScaleWorldTransform(g: P, x: f32, y: f32, order: i32) -> i32;
    fn GdipTranslateWorldTransform(g: P, x: f32, y: f32, order: i32) -> i32;
    fn GdipSaveGraphics(g: P, state: *mut u32) -> i32;
    fn GdipRestoreGraphics(g: P, state: u32) -> i32;
    fn GdipCreateSolidFill(color: u32, b: *mut P) -> i32;
    fn GdipDeleteBrush(b: P) -> i32;
    fn GdipFillEllipse(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillRectangle(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreatePath(mode: i32, path: *mut P) -> i32;
    fn GdipAddPathArc(path: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: P) -> i32;
    fn GdipDrawPath(g: P, pen: P, path: P) -> i32;
    fn GdipFillPath(g: P, b: P, path: P) -> i32;
    fn GdipDeletePath(path: P) -> i32;
    fn GdipAddPathBezier(
        path: P,
        x: f32,
        y: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> i32;
    fn GdipAddPathLine(path: P, x: f32, y: f32, x2: f32, y2: f32) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut P) -> i32;
    fn GdipDeletePen(p: P) -> i32;
    fn GdipDrawLine(g: P, p: P, x: f32, y: f32, x2: f32, y2: f32) -> i32;
    fn GdipDrawArc(g: P, p: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, collection: P, f: *mut P) -> i32;
    fn GdipDeleteFontFamily(f: P) -> i32;
    fn GdipCreateFont(f: P, size: f32, style: i32, unit: i32, font: *mut P) -> i32;
    fn GdipDeleteFont(f: P) -> i32;
    fn GdipCreateStringFormat(flags: i32, lang: u16, f: *mut P) -> i32;
    fn GdipDeleteStringFormat(f: P) -> i32;
    fn GdipSetStringFormatAlign(f: P, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(f: P, align: i32) -> i32;
    fn GdipSetStringFormatTrimming(f: P, trim: i32) -> i32;
    fn GdipDrawString(
        g: P,
        text: *const u16,
        len: i32,
        font: P,
        rect: *const R,
        format: P,
        b: P,
    ) -> i32;
    fn GdipLoadImageFromStream(stream: P, image: *mut P) -> i32;
    fn GdipGetImageWidth(image: P, w: *mut u32) -> i32;
    fn GdipGetImageHeight(image: P, h: *mut u32) -> i32;
    fn GdipDrawImageRect(g: P, image: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreateBitmapFromHBITMAP(bitmap: Handle, palette: Handle, image: *mut P) -> i32;
    fn GdipGetImageThumbnail(
        image: P,
        width: u32,
        height: u32,
        thumb: *mut P,
        callback: P,
        data: P,
    ) -> i32;
    fn GdipSaveImageToFile(image: P, path: *const u16, clsid: *const [u8; 16], params: P) -> i32;
}
// The artwork worker needs the decoder lifetime without allocating a canvas.
pub(crate) struct Decoder(usize);
impl Decoder {
    pub(crate) unsafe fn new() -> Result<Self, String> {
        let mut token = 0;
        if GdiplusStartup(
            &mut token,
            &Startup {
                version: 1,
                callback: null_mut(),
                background: 0,
                codecs: 0,
            },
            null_mut(),
        ) != 0
        {
            return Err("GDI+ startup failed".into());
        }

        Ok(Self(token))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}
pub struct Canvas {
    gpu: Option<crate::gpu::Gpu>,
    host_bounds: std::cell::Cell<(i32, i32, i32, i32)>,
    floating: std::cell::Cell<bool>,
    glass_active: std::cell::Cell<bool>,
    content_transform_state: std::cell::Cell<Option<u32>>,
    input_origin: std::cell::Cell<f32>,
    _decoder: Decoder,
    dc: Handle,
    bitmap: Handle,
    old: Handle,
    image: P,
    g: P,
    family: P,
    format: P,
    pub width: i32,
    pub height: i32,
    art: P,
    mascot: P,
    art_key: String,
    art_source: Option<std::sync::Arc<Vec<u8>>>,
    accent: u32,
    icons: Vec<(String, P)>,
    pngs: std::cell::RefCell<std::collections::HashMap<&'static str, P>>,
    fonts: std::cell::RefCell<std::collections::HashMap<(u32, u8), P>>,
}
impl Canvas {
    pub unsafe fn shelf_light(
        &self,
        left: f32,
        w: f32,
        h: f32,
        hover: f32,
        fraction: f32,
        drop_time: Option<f32>,
    ) {
        if let Some(g) = &self.gpu {
            g.shelf_light(left, w, h, hover, fraction, drop_time);
            return;
        }
        let (base, pool, _) = crate::visual_effects::light_levels(hover, drop_time);
        for i in 0..16 {
            let t = i as f32 / 16.;
            let alpha = ((base + pool * 0.3) * t * t * 255.).clamp(0., 255.) as u32;
            self.rect(left, h * t, w, h / 16. + 1., 0., alpha << 24 | 0x3468ec);
        }
    }
    pub unsafe fn begin_page(&self, opacity: f32, dx: f32, dy: f32, scale: f32, cx: f32, cy: f32) {
        if let Some(g) = &self.gpu {
            g.begin_page(opacity, dx, dy, scale, cx, cy);
        }
    }
    pub unsafe fn end_page(&self) {
        if let Some(g) = &self.gpu {
            g.end_page();
        }
    }
    pub unsafe fn begin_lyrics(&self, x: f32, y: f32, w: f32, h: f32) {
        if let Some(g) = &self.gpu {
            g.begin_lyrics(x, y, w, h);
        } else {
            GdipSetClipRect(self.g, x, y, w, h, 1);
        }
    }
    pub unsafe fn end_lyrics(&self) {
        if let Some(g) = &self.gpu {
            g.end_lyrics();
        } else {
            GdipResetClip(self.g);
        }
    }
    pub unsafe fn measure_text(&self, text: &str, size: f32, bold: bool) -> f32 {
        if let Some(g) = &self.gpu {
            g.measure_text(text, size, bold)
        } else {
            self.measure(text, size)
        }
    }
    pub unsafe fn wrapped_line_count(&self, text: &str, w: f32, size: f32) -> u32 {
        if let Some(g) = &self.gpu {
            g.wrapped_line_count(text, w, size)
        } else {
            (self.measure_text(text, size, true) / w).ceil() as u32
        }
    }
    pub unsafe fn word_lyrics(
        &self,
        lines: &[crate::lyrics::Line],
        roman: bool,
        pos: f64,
        playing: bool,
        lens: bool,
        lx: f32,
        cy: f32,
        width: f32,
    ) {
        let current = lines.partition_point(|l| l.at <= pos).saturating_sub(1);
        let height = 135_f32.min(width / 1.6);
        self.begin_lyrics(lx, cy - 57.5, width, 115.);
        let paint = |time, alpha: f32| {
            crate::word_motion::frame(lines, roman, time, lens, |mut p| {
                p.opacity *= alpha;
                self.staged_word(p, lx + width / 2., cy, height, lens);
            })
        };
        // Short trailing exposures only while words are moving.
        let moving = !lens
            && playing
            && lines[current.saturating_sub(1)..(current + 2).min(lines.len())]
                .iter()
                .flat_map(|l| l.display(roman).1)
                .any(|w| (-0.045..0.23).contains(&(pos - w.at)));
        if moving {
            paint(pos - 0.042, 0.12);
            paint(pos - 0.028, 0.18);
            paint(pos - 0.014, 0.28);
        }
        paint(pos, if moving { 0.87 } else { 1. });
        self.end_lyrics();
    }

    unsafe fn staged_word(
        &self,
        p: crate::word_motion::Pose<'_>,
        cx: f32,
        cy: f32,
        height: f32,
        lens: bool,
    ) {
        if let Some(g) = &self.gpu {
            g.staged_word(p, cx, cy, height, lens, 0xffffffff);
        } else {
            let size = p.em * height;
            if p.panel > 0. {
                let width = self.measure_text(p.text, size, true) + 0.18 * size;
                self.rect(
                    cx + p.x * height - width * 0.5,
                    cy + p.y * height - size * 0.62,
                    width,
                    size * 1.18,
                    2.,
                    ((p.opacity * p.panel * 33.) as u32) << 24 | 0xffffff,
                );
            }
            self.text(
                p.text,
                cx + (p.x - 0.8) * height,
                cy + p.y * height - size * 0.7,
                height * 1.6,
                size * 1.4,
                size,
                true,
                ((p.opacity * 255.) as u32) << 24 | 0xffffff,
                true,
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
        color: u32,
    ) {
        if let Some(g) = &self.gpu {
            g.lyric_text(text, words, position, x, y, w, h, size, color);
        } else if words.is_empty() {
            self.text(text, x, y, w, h, size, true, color, false);
        } else {
            self.karaoke(text, words, position, x, y, w, h, size);
        }
    }
    pub unsafe fn bezier(&self, p: [(f32, f32); 4], width: f32, c: u32) {
        if let Some(g) = &self.gpu {
            g.bezier(p, width, c);
            return;
        }
        let mut previous = p[0];
        for i in 1..=20 {
            let t = i as f32 / 20.;
            let u = 1. - t;
            let point = (
                u.powi(3) * p[0].0
                    + 3. * u * u * t * p[1].0
                    + 3. * u * t * t * p[2].0
                    + t.powi(3) * p[3].0,
                u.powi(3) * p[0].1
                    + 3. * u * u * t * p[1].1
                    + 3. * u * t * t * p[2].1
                    + t.powi(3) * p[3].1,
            );
            self.line(previous.0, previous.1, point.0, point.1, width, c);
            previous = point;
        }
    }
    pub unsafe fn glow_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        for (dx, dy, c) in crate::icons::glow_samples() {
            self.rect(x + dx, y + dy, w, h, r, c);
        }
    }
    pub(crate) fn desktop_gpu(&self) -> Option<&crate::gpu::Gpu> {
        self.gpu.as_ref()
    }
    pub unsafe fn attach_gpu(&mut self, hwnd: Hwnd, scale: f32) -> Result<(), String> {
        self.gpu = Some(
            crate::gpu::Gpu::new(hwnd, self.width as u32, self.height as u32, scale)
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    pub unsafe fn resize_gpu(&mut self, width: i32, height: i32, scale: f32) -> Result<(), String> {
        let gpu = self.gpu.as_mut().ok_or("GPU surface unavailable")?;
        gpu.resize(width as u32, height as u32, scale)
            .map_err(|error| error.to_string())?;
        self.width = width;
        self.height = height;
        Ok(())
    }
    pub unsafe fn detach_gpu(&mut self) {
        if let Some(gpu) = self.gpu.take() {
            gpu.detach();
            drop(gpu);
        }
    }
    pub unsafe fn attach_glass_gpu(&mut self, hwnd: Hwnd, scale: f32) -> Result<(), String> {
        self.gpu = Some(
            crate::gpu::Gpu::new_window(hwnd, self.width as u32, self.height as u32, scale, true)
                .map_err(|error| error.to_string())?,
        );
        Ok(())
    }
    pub fn renderer(&self) -> &str {
        if self.gpu.is_some() {
            "Direct2D + DirectWrite + DirectComposition"
        } else {
            "GDI+ fallback"
        }
    }
    pub fn render_error(&self) -> Option<String> {
        self.gpu.as_ref().and_then(|g| g.failure())
    }
    pub fn capture_next(&self, path: &std::path::Path) {
        if let Some(g) = &self.gpu {
            g.request_capture(path);
        }
    }
    pub unsafe fn begin_content(&self, opacity: f32) {
        if let Some(g) = &self.gpu {
            g.begin_content(opacity);
        }
    }
    pub unsafe fn end_content(&self) {
        if let Some(g) = &self.gpu {
            g.end_content();
        }
    }
    pub unsafe fn begin_content_scale(&self, scale: f32, cx: f32, cy: f32) {
        if scale >= 0.999 {
            return;
        }
        if let Some(g) = &self.gpu {
            g.begin_page(1., 0., 0., scale, cx, cy);
        } else {
            let mut state = 0;
            if GdipSaveGraphics(self.g, &mut state) == 0 {
                self.content_transform_state.set(Some(state));
                // Prepend the logical transform before the canvas DPI scale.
                GdipTranslateWorldTransform(self.g, cx, cy, 0);
                GdipScaleWorldTransform(self.g, scale, scale, 0);
                GdipTranslateWorldTransform(self.g, -cx, -cy, 0);
            }
        }
    }
    pub unsafe fn end_content_scale(&self, scale: f32) {
        if scale >= 0.999 {
            return;
        }
        if let Some(g) = &self.gpu {
            g.end_page();
        } else if let Some(state) = self.content_transform_state.take() {
            GdipRestoreGraphics(self.g, state);
        }
    }
    pub unsafe fn dashed_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        if let Some(g) = &self.gpu {
            g.dashed_rect(x, y, w, h, r, c);
            return;
        }
        for i in (0..w as i32).step_by(6) {
            self.line(x + i as f32, y, x + (i as f32 + 3.).min(w), y, 1., c);
            self.line(
                x + i as f32,
                y + h,
                x + (i as f32 + 3.).min(w),
                y + h,
                1.,
                c,
            );
        }
        for i in (0..h as i32).step_by(6) {
            self.line(x, y + i as f32, x, y + (i as f32 + 3.).min(h), 1., c);
            self.line(
                x + w,
                y + i as f32,
                x + w,
                y + (i as f32 + 3.).min(h),
                1.,
                c,
            );
        }
    }
    pub unsafe fn polygon(&self, points: &[(f32, f32)], color: u32) {
        if let Some(g) = &self.gpu {
            g.polygon(points, color);
            return;
        }
        if points.len() < 3 {
            return;
        }
        let mut p = null_mut();
        GdipCreatePath(0, &mut p);
        for edge in points.windows(2) {
            GdipAddPathLine(p, edge[0].0, edge[0].1, edge[1].0, edge[1].1);
        }
        GdipClosePathFigure(p);
        let mut b = null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipFillPath(self.g, b, p);
        GdipDeleteBrush(b);
        GdipDeletePath(p);
    }
    unsafe fn measure(&self, s: &str, size: f32) -> f32 {
        if let Some(g) = &self.gpu {
            return g.measure(s, size);
        }
        if s.is_empty() {
            return 0.;
        }
        let font = self.cached_font(size, 1);
        let text: Vec<u16> = s.encode_utf16().collect();
        let mut bounds = R {
            x: 0.,
            y: 0.,
            w: 0.,
            h: 0.,
        };
        GdipSetStringFormatAlign(self.format, 0);
        GdipMeasureString(
            self.g,
            text.as_ptr(),
            text.len() as i32,
            font,
            &R {
                x: 0.,
                y: 0.,
                w: 10000.,
                h: 100.,
            },
            self.format,
            &mut bounds,
            null_mut(),
            null_mut(),
        );
        (bounds.w - size / 3.).max(0.)
    }
    pub unsafe fn karaoke(
        &self,
        text: &str,
        words: &[crate::lyrics::Word],
        position: f64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
    ) {
        self.text(text, x, y, w, h, size, true, 0xff74747e, false);
        let mut prefix = String::new();
        let mut current = String::new();
        let mut fraction = 0.;
        for (i, word) in words.iter().enumerate() {
            if position < word.at {
                break;
            }
            if let Some(next) = words.get(i + 1) {
                if position < next.at {
                    current = word.text.clone();
                    fraction =
                        ((position - word.at) / (next.at - word.at).max(0.01)).clamp(0., 1.) as f32;
                    break;
                }
            }
            prefix.push_str(&word.text);
        }
        let width = self.measure(&prefix, size) + self.measure(&current, size) * fraction;
        if width > 0. {
            if let Some(g) = &self.gpu {
                g.clip(x, y, (width + size / 6.).min(w), h);
            } else {
                GdipSetClipRect(self.g, x, y, (width + size / 6.).min(w), h, 1);
            }
            self.text(text, x, y, w, h, size, true, 0xfff8f8fa, false);
            if let Some(g) = &self.gpu {
                g.unclip();
            } else {
                GdipResetClip(self.g);
            }
        }
    }
    pub unsafe fn new(width: i32, height: i32, scale: f32) -> Result<Self, String> {
        let mut c = Self {
            gpu: None,
            host_bounds: std::cell::Cell::new((-1, -1, -1, -1)),
            floating: std::cell::Cell::new(false),
            glass_active: std::cell::Cell::new(false),
            content_transform_state: std::cell::Cell::new(None),
            input_origin: std::cell::Cell::new(0.),
            _decoder: Decoder::new()?,
            dc: 0,
            bitmap: 0,
            old: 0,
            image: null_mut(),
            g: null_mut(),
            family: null_mut(),
            format: null_mut(),
            width,
            height,
            art: null_mut(),
            mascot: null_mut(),
            art_key: String::new(),
            art_source: None,
            accent: 0xff191920,
            icons: vec![],
            pngs: Default::default(),
            fonts: Default::default(),
        };
        c.dc = CreateCompatibleDC(0);
        let info = BitmapInfo {
            header: BitmapInfoHeader {
                size: 40,
                width,
                height: -height,
                planes: 1,
                bits: 32,
                ..Default::default()
            },
            colors: [0],
        };
        let mut bits = null_mut();
        c.bitmap = CreateDIBSection(c.dc, &info, 0, &mut bits, 0, 0);
        if c.bitmap == 0 {
            return Err("Unable to create native drawing surface".into());
        }
        c.old = SelectObject(c.dc, c.bitmap);
        GdipCreateBitmapFromScan0(width, height, width * 4, 0xe200b, bits, &mut c.image);
        GdipGetImageGraphicsContext(c.image, &mut c.g);
        GdipSetSmoothingMode(c.g, 4);
        GdipSetTextRenderingHint(c.g, 4);
        GdipScaleWorldTransform(c.g, scale, scale, 0);
        GdipCreateFontFamilyFromName(wide("Segoe UI").as_ptr(), null_mut(), &mut c.family);
        GdipCreateStringFormat(0x1000, 0, &mut c.format);
        GdipSetStringFormatLineAlign(c.format, 1);
        GdipSetStringFormatTrimming(c.format, 3);
        // Decode the embedded transparent head once. Animated eyes are drawn
        // separately so blinking never requires texture uploads or file I/O.
        let bytes = include_bytes!("../../Assets/Brand/kien-mascot-head.png");
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        if !stream.is_null() {
            let mut original = null_mut();
            GdipLoadImageFromStream(stream, &mut original);
            if !original.is_null() {
                let mut w = 0;
                let mut h = 0;
                GdipGetImageWidth(original, &mut w);
                GdipGetImageHeight(original, &mut h);
                let ratio = 256. / w.max(h).max(1) as f32;
                GdipGetImageThumbnail(
                    original,
                    (w as f32 * ratio).max(1.) as u32,
                    (h as f32 * ratio).max(1.) as u32,
                    &mut c.mascot,
                    null_mut(),
                    null_mut(),
                );
                GdipDisposeImage(original);
            }
            let v = *(stream as *mut *mut *mut c_void);
            let release: unsafe extern "system" fn(P) -> u32 = std::mem::transmute(*v.add(2));
            release(stream);
        }
        Ok(c)
    }
    pub unsafe fn mascot_head(&self, x: f32, y: f32, size: f32) {
        if self.mascot.is_null() {
            return;
        }
        if let Some(g) = &self.gpu {
            g.image(
                self.mascot as usize,
                || image_pixels(self.mascot),
                x,
                y,
                size,
                true,
                0.,
            );
        } else {
            let mut w = 0;
            let mut h = 0;
            GdipGetImageWidth(self.mascot, &mut w);
            GdipGetImageHeight(self.mascot, &mut h);
            let (dx, dy, width, height) =
                crate::visual_effects::contain_image(w as f32, h as f32, size);
            GdipDrawImageRect(self.g, self.mascot, x + dx, y + dy, width, height);
        }
    }
    pub unsafe fn clear(&self) {
        if let Some(g) = &self.gpu {
            g.clear();
            return;
        }
        GdipGraphicsClear(self.g, 0);
    }
    unsafe fn rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> P {
        let r = r.min(w / 2.).min(h / 2.);
        let mut p = null_mut();
        GdipCreatePath(0, &mut p);
        for (a, b, start) in [
            (x, y, 180.),
            (x + w - 2. * r, y, 270.),
            (x + w - 2. * r, y + h - 2. * r, 0.),
            (x, y + h - 2. * r, 90.),
        ] {
            GdipAddPathArc(p, a, b, 2. * r, 2. * r, start, 90.);
        }
        GdipClosePathFigure(p);
        p
    }
    pub unsafe fn stroke_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        width: f32,
        color: u32,
    ) {
        if let Some(g) = &self.gpu {
            g.stroke_rect(x, y, w, h, r, width, color);
            return;
        }
        let path = Self::rounded_path(x, y, w, h, r);
        let mut pen = null_mut();
        GdipCreatePen1(color, width, 2, &mut pen);
        GdipDrawPath(self.g, pen, path);
        GdipDeletePen(pen);
        GdipDeletePath(path);
    }
    pub unsafe fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        if let Some(g) = &self.gpu {
            g.rect(x, y, w, h, r, color);
            return;
        }
        if w <= 0. || h <= 0. {
            return;
        }
        let mut b = null_mut();
        GdipCreateSolidFill(color, &mut b);
        if r <= 0. {
            GdipFillRectangle(self.g, b, x, y, w, h);
        } else {
            let p = Self::rounded_path(x, y, w, h, r);
            GdipFillPath(self.g, b, p);
            GdipDeletePath(p);
        }
        GdipDeleteBrush(b);
    }
    pub unsafe fn gradient_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, from: u32, to: u32) {
        if let Some(g) = &self.gpu {
            g.gradient_rect(x, y, w, h, r, from, to);
            return;
        }
        if w <= 0. || h <= 0. {
            return;
        }
        let mut brush = null_mut();
        GdipCreateLineBrushFromRect(&R { x, y, w, h }, from, to, 0, 0, &mut brush);
        if brush.is_null() {
            self.rect(x, y, w, h, r, from);
            return;
        }
        if r <= 0. {
            GdipFillRectangle(self.g, brush, x, y, w, h);
        } else {
            let r = r.min(w / 2.).min(h / 2.);
            let mut path = null_mut();
            GdipCreatePath(0, &mut path);
            for (px, py, start) in [
                (x, y, 180.),
                (x + w - 2. * r, y, 270.),
                (x + w - 2. * r, y + h - 2. * r, 0.),
                (x, y + h - 2. * r, 90.),
            ] {
                GdipAddPathArc(path, px, py, 2. * r, 2. * r, start, 90.);
            }
            GdipClosePathFigure(path);
            GdipFillPath(self.g, brush, path);
            GdipDeletePath(path);
        }
        GdipDeleteBrush(brush);
    }
    pub unsafe fn prepare_glass(&mut self, requested: bool) -> bool {
        // DWM draws its system backdrop over the entire rectangular HWND,
        // ignoring the custom notch outline. Keep the translucent material
        // inside the GPU shape so Glass never paints over nearby app controls.
        self.glass_active.set(requested);
        requested
    }
    pub fn glass_active(&self) -> bool {
        self.glass_active.get()
    }
    pub unsafe fn notch(
        &self,
        left: f32,
        w: f32,
        h: f32,
        themed: bool,
        corner: f32,
        floating: bool,
        alpha: u8,
    ) {
        self.floating.set(floating);
        if let Some(g) = &self.gpu {
            g.notch(
                left,
                w,
                h,
                if themed { Some(self.accent) } else { None },
                corner,
                floating,
                alpha,
            );
            return;
        }
        let mut p = null_mut();
        GdipCreatePath(0, &mut p);
        if floating {
            let points = crate::visual_effects::notch_outline(w, h, true);
            for edge in points.windows(2) {
                GdipAddPathLine(p, edge[0].0, edge[0].1, edge[1].0, edge[1].1);
            }
        } else {
            let r = corner.min(h / 2.);
            let shoulder = crate::visual_effects::notch_shoulder(h);
            let right = left + w;
            GdipAddPathBezier(
                p,
                left - shoulder,
                0.,
                left - shoulder * 0.25,
                0.,
                left,
                shoulder * 0.25,
                left,
                shoulder,
            );
            let (sx, sy, bx, hx, hy, handle) = crate::visual_effects::notch_lower(h, r);
            GdipAddPathLine(p, left, shoulder, left + sx, sy);
            GdipAddPathBezier(
                p,
                left + sx,
                sy,
                left + sx + hx,
                sy + hy,
                left + bx - handle,
                h,
                left + bx,
                h,
            );
            GdipAddPathLine(p, left + bx, h, right - bx, h);
            GdipAddPathBezier(
                p,
                right - bx,
                h,
                right - bx + handle,
                h,
                right - sx - hx,
                sy + hy,
                right - sx,
                sy,
            );
            GdipAddPathLine(p, right - sx, sy, right, shoulder);
            GdipAddPathBezier(
                p,
                right,
                shoulder,
                right,
                shoulder * 0.25,
                right + shoulder * 0.25,
                0.,
                right + shoulder,
                0.,
            );
        }
        GdipClosePathFigure(p);
        let mut b = null_mut();
        if themed {
            GdipCreateLineBrushFromRect(
                &R {
                    x: left,
                    y: 0.,
                    w,
                    h,
                },
                (alpha as u32) << 24,
                ((alpha as u32) << 24) | self.accent & 0xffffff,
                1,
                0,
                &mut b,
            );
        } else {
            GdipCreateSolidFill((alpha as u32) << 24, &mut b);
        }
        GdipFillPath(self.g, b, p);
        GdipDeleteBrush(b);
        GdipDeletePath(p);
    }
    pub unsafe fn circle(&self, x: f32, y: f32, d: f32, color: u32) {
        if let Some(g) = &self.gpu {
            g.circle(x, y, d, color);
            return;
        }
        let mut b = null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipFillEllipse(self.g, b, x, y, d, d);
        GdipDeleteBrush(b);
    }
    pub unsafe fn line(&self, x: f32, y: f32, x2: f32, y2: f32, width: f32, color: u32) {
        if let Some(g) = &self.gpu {
            g.line(x, y, x2, y2, width, color);
            return;
        }
        let mut p = null_mut();
        GdipCreatePen1(color, width, 2, &mut p);
        GdipDrawLine(self.g, p, x, y, x2, y2);
        GdipDeletePen(p);
    }
    pub unsafe fn arc(
        &self,
        x: f32,
        y: f32,
        d: f32,
        start: f32,
        sweep: f32,
        width: f32,
        color: u32,
    ) {
        if let Some(g) = &self.gpu {
            g.arc(x, y, d, start, sweep, width, color);
            return;
        }
        let mut p = null_mut();
        GdipCreatePen1(color, width, 2, &mut p);
        GdipDrawArc(self.g, p, x, y, d, d, start, sweep);
        GdipDeletePen(p);
    }
    pub unsafe fn text(
        &self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        bold: bool,
        color: u32,
        center: bool,
    ) {
        self.text_weight(s, x, y, w, h, size, bold as u8, color, center);
    }
    unsafe fn cached_font(&self, size: f32, weight: u8) -> P {
        let size_key = (size * 4.).round().max(1.) as u32;
        let quantized_size = size_key as f32 / 4.;
        let mut fonts = self.fonts.borrow_mut();
        if let Some(&font) = fonts.get(&(size_key, weight)) {
            return font;
        }
        if fonts.len() >= 64 {
            for (_, old) in fonts.drain() {
                if !old.is_null() {
                    GdipDeleteFont(old);
                }
            }
        }
        let mut f = null_mut();
        let mut semibold = null_mut();
        if weight == 2 {
            GdipCreateFontFamilyFromName(
                wide("Segoe UI Semibold").as_ptr(),
                null_mut(),
                &mut semibold,
            );
        }
        let family = if semibold.is_null() {
            self.family
        } else {
            semibold
        };
        let style = if weight == 2 && !semibold.is_null() {
            0
        } else {
            (weight != 0) as i32
        };
        GdipCreateFont(family, quantized_size, style, 2, &mut f);
        if !semibold.is_null() {
            GdipDeleteFontFamily(semibold);
        }
        fonts.insert((size_key, weight), f);
        f
    }
    unsafe fn text_weight(
        &self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: u8,
        color: u32,
        center: bool,
    ) {
        if let Some(g) = &self.gpu {
            g.text(s, x, y, w, h, size, weight != 0, color, center);
            return;
        }
        let font = self.cached_font(size, weight);
        let mut brush = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        GdipSetStringFormatAlign(self.format, if center { 1 } else { 0 });
        let text: Vec<u16> = s.encode_utf16().collect();
        GdipDrawString(
            self.g,
            text.as_ptr(),
            text.len() as i32,
            font,
            &R { x, y, w, h },
            self.format,
            brush,
        );
        GdipDeleteBrush(brush);
    }
    pub unsafe fn art(
        &mut self,
        key: &str,
        bytes: Option<&std::sync::Arc<Vec<u8>>>,
        x: f32,
        y: f32,
        size: f32,
    ) {
        self.art_rounded(key, bytes, x, y, size, (size * 0.14).min(11.));
    }
    pub unsafe fn art_rounded(
        &mut self,
        key: &str,
        bytes: Option<&std::sync::Arc<Vec<u8>>>,
        x: f32,
        y: f32,
        size: f32,
        radius: f32,
    ) {
        let same_image = match (&self.art_source, bytes) {
            (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if key != self.art_key || !same_image {
            if !self.art.is_null() {
                if let Some(g) = &self.gpu {
                    g.remove_image(self.art as usize);
                }
                GdipDisposeImage(self.art);
                self.art = null_mut();
            }
            self.art_key = key.into();
            self.art_source = bytes.cloned();
            self.accent = 0xff191920;
            if let Some(bytes) = bytes {
                self.art = thumbnail(bytes, 256.);
                if !self.art.is_null() {
                    let mut sum = [0u32; 3];
                    let mut width = 0;
                    let mut height = 0;
                    GdipGetImageWidth(self.art, &mut width);
                    GdipGetImageHeight(self.art, &mut height);
                    for i in 1..=8 {
                        let mut color = 0;
                        GdipBitmapGetPixel(
                            self.art,
                            (width * i / 9) as i32,
                            (height * (9 - i) / 9) as i32,
                            &mut color,
                        );
                        sum[0] += (color >> 16) & 255;
                        sum[1] += (color >> 8) & 255;
                        sum[2] += color & 255;
                    }
                    self.accent =
                        0xff000000 | ((sum[0] / 16) << 16) | ((sum[1] / 16) << 8) | (sum[2] / 16);
                }
            }
        }
        if !self.art.is_null() {
            if let Some(g) = &self.gpu {
                g.image(
                    self.art as usize,
                    || image_pixels(self.art),
                    x,
                    y,
                    size,
                    false,
                    radius,
                );
            } else {
                GdipDrawImageRect(self.g, self.art, x, y, size, size);
            }
        } else {
            self.rect(x, y, size, size, radius.min(size / 2.), 0xff202027);
            self.text("♫", x, y, size, size, size * 0.45, false, 0xffb5b5c3, true);
        }
    }
    pub unsafe fn shelf_icon(&mut self, path: &str, x: f32, y: f32, size: f32) -> bool {
        use windows::{
            core::HSTRING,
            Win32::{
                Foundation::SIZE,
                UI::Shell::{
                    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                },
            },
        };
        if !self.icons.iter().any(|(p, _)| p == path) {
            if self.icons.len() >= 5 {
                for (_, image) in self.icons.drain(..) {
                    if !image.is_null() {
                        if let Some(g) = &self.gpu {
                            g.remove_image(image as usize);
                        }
                        GdipDisposeImage(image);
                    }
                }
            }
            let name = HSTRING::from(path);
            let mut image = null_mut();
            if let Ok(factory) =
                SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&name, None)
            {
                if let Ok(bitmap) = factory.GetImage(SIZE { cx: 112, cy: 112 }, SIIGBF_BIGGERSIZEOK)
                {
                    GdipCreateBitmapFromHBITMAP(bitmap.0 as isize, 0, &mut image);
                    DeleteObject(bitmap.0 as isize);
                }
            }
            self.icons.push((path.into(), image));
        }
        if let Some((_, image)) = self.icons.iter().find(|(p, _)| p == path) {
            if !image.is_null() {
                if let Some(g) = &self.gpu {
                    g.image(
                        *image as usize,
                        || image_pixels(*image),
                        x,
                        y,
                        size,
                        true,
                        (size * 0.14).min(11.),
                    );
                } else {
                    let mut width = 0;
                    let mut height = 0;
                    GdipGetImageWidth(*image, &mut width);
                    GdipGetImageHeight(*image, &mut height);
                    let (dx, dy, w, h) =
                        crate::visual_effects::contain_image(width as f32, height as f32, size);
                    GdipDrawImageRect(self.g, *image, x + dx, y + dy, w, h);
                }
                return true;
            }
        }
        false
    }
    pub unsafe fn png_icon(
        &self,
        key: &'static str,
        bytes: &[u8],
        x: f32,
        y: f32,
        size: f32,
    ) -> bool {
        let image = {
            let mut cache = self.pngs.borrow_mut();
            *cache.entry(key).or_insert_with(|| {
                let mut img = null_mut();
                let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
                if !stream.is_null() {
                    GdipLoadImageFromStream(stream, &mut img);
                    let v = *(stream as *mut *mut *mut c_void);
                    let release: unsafe extern "system" fn(P) -> u32 =
                        std::mem::transmute(*v.add(2));
                    release(stream);
                }
                img
            })
        };
        if image.is_null() {
            return false;
        }
        if let Some(g) = &self.gpu {
            g.image(image as usize, || image_pixels(image), x, y, size, true, 0.);
        } else {
            GdipDrawImageRect(self.g, image, x, y, size, size);
        }
        true
    }
    pub fn pointer_x(&self, x: f32) -> f32 {
        x + self.input_origin.get()
    }
    pub unsafe fn present(&self, hwnd: Hwnd, x: i32, y: i32, w: f32, h: f32, scale: f32) {
        if let Some(g) = &self.gpu {
            // A transparent DirectComposition client rectangle still intercepts
            // other processes' clicks. Keep the HWND itself as small as the notch;
            // the fixed render surface is translated, never cropped with HRGN.
            let shoulder = if self.floating.get() {
                0.
            } else {
                crate::visual_effects::notch_shoulder(h)
            };
            let origin = (((617. - w) / 2. - shoulder) * scale).floor() as i32;
            let width = ((w + 2. * shoulder) * scale).ceil() as i32 + 2;
            let height = (h * scale).ceil().max(1.) as i32;
            let bounds = (origin, width, height, y);
            if self.host_bounds.get() != bounds {
                self.input_origin.set(origin as f32 / scale);
                g.window_offset(-origin as f32);
                if SetWindowPos(hwnd, -1, x + origin, y, width, height, 0x10) != 0 {
                    self.host_bounds.set(bounds);
                }
            }
            g.present();
            return;
        }
        UpdateLayeredWindow(
            hwnd,
            0,
            &Point { x, y },
            &Size {
                cx: self.width,
                cy: self.height,
            },
            self.dc,
            &Point::default(),
            0,
            &BlendFunction {
                operation: 0,
                flags: 0,
                alpha: 255,
                format: 1,
            },
            2,
        );
    }
    pub unsafe fn save(&self, path: &std::path::Path) {
        if self.gpu.is_some() {
            return;
        }
        let png = [
            0x06, 0xf4, 0x7c, 0x55, 0x04, 0x1a, 0xd3, 0x11, 0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3,
            0x2e,
        ];
        GdipSaveImageToFile(
            self.image,
            wide(&path.to_string_lossy()).as_ptr(),
            &png,
            null_mut(),
        );
    }
    pub unsafe fn blit_to(&self, destination: Handle) {
        if let Some(gpu) = &self.gpu {
            gpu.present();
            return;
        }
        #[link(name = "gdi32")]
        extern "system" {
            fn BitBlt(
                dst: Handle,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                src: Handle,
                sx: i32,
                sy: i32,
                operation: u32,
            ) -> i32;
        }
        BitBlt(
            destination,
            0,
            0,
            self.width,
            self.height,
            self.dc,
            0,
            0,
            0x00cc0020,
        );
    }
}
unsafe fn with_art<T>(bytes: &[u8], read: impl FnOnce(P, u32, u32) -> T) -> Option<T> {
    let mut art = null_mut();
    let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
    if stream.is_null() {
        return None;
    }
    GdipLoadImageFromStream(stream, &mut art);
    let result = if art.is_null() {
        None
    } else {
        let mut width = 0;
        let mut height = 0;
        GdipGetImageWidth(art, &mut width);
        GdipGetImageHeight(art, &mut height);
        let value = read(art, width, height);
        GdipDisposeImage(art);
        Some(value)
    };
    let v = *(stream as *mut *mut *mut c_void);
    let release: unsafe extern "system" fn(P) -> u32 = std::mem::transmute(*v.add(2));
    release(stream);
    result
}

unsafe fn scaled_art(art: P, width: u32, height: u32, side: f32) -> P {
    let ratio = side / width.max(height).max(1) as f32;
    let mut thumbnail = null_mut();
    GdipGetImageThumbnail(
        art,
        (width as f32 * ratio).max(1.) as u32,
        (height as f32 * ratio).max(1.) as u32,
        &mut thumbnail,
        null_mut(),
        null_mut(),
    );
    thumbnail
}

unsafe fn thumbnail(bytes: &[u8], side: f32) -> P {
    with_art(bytes, |art, w, h| scaled_art(art, w, h, side)).unwrap_or(null_mut())
}

pub(crate) unsafe fn cover_size(bytes: &[u8]) -> Option<(u32, u32)> {
    with_art(bytes, |_, w, h| (w, h))
}

pub unsafe fn cover_pixels(bytes: &[u8], side: f32) -> Option<(u32, u32, Vec<u8>)> {
    with_art(bytes, |art, w, h| {
        // Decode the original while its stream is alive. Only downsample oversized
        // covers, avoiding embedded thumbnails and a redundant upscale.
        if w.max(h) as f32 <= side {
            return image_pixels(art);
        }
        let small = scaled_art(art, w, h, side);
        if small.is_null() {
            return None;
        }
        let data = image_pixels(small);
        GdipDisposeImage(small);
        data
    })?
}

unsafe fn image_pixels(image: P) -> Option<(u32, u32, Vec<u8>)> {
    let mut width = 0;
    let mut height = 0;
    GdipGetImageWidth(image, &mut width);
    GdipGetImageHeight(image, &mut height);
    let mut data = BitmapData {
        width: 0,
        height: 0,
        stride: 0,
        format: 0,
        scan: null_mut(),
        reserved: 0,
    };
    if GdipBitmapLockBits(
        image,
        &crate::native::Rect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        },
        1,
        0xe200b,
        &mut data,
    ) != 0
    {
        return None;
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for row in 0..height as usize {
        std::ptr::copy_nonoverlapping(
            (data.scan as *const u8).offset(row as isize * data.stride as isize),
            pixels.as_mut_ptr().add(row * width as usize * 4),
            width as usize * 4,
        );
    }
    GdipBitmapUnlockBits(image, &mut data);
    Some((width, height, pixels))
}
pub unsafe fn save_pixels(
    path: &std::path::Path,
    width: u32,
    height: u32,
    pitch: u32,
    pixels: P,
) -> i32 {
    let mut image = null_mut();
    let status = GdipCreateBitmapFromScan0(
        width as i32,
        height as i32,
        pitch as i32,
        0xe200b,
        pixels,
        &mut image,
    );
    if status != 0 {
        return status;
    }
    let png = [
        0x06, 0xf4, 0x7c, 0x55, 0x04, 0x1a, 0xd3, 0x11, 0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e,
    ];
    let status = GdipSaveImageToFile(
        image,
        wide(&path.to_string_lossy()).as_ptr(),
        &png,
        null_mut(),
    );
    GdipDisposeImage(image);
    status
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for (_, font) in self.fonts.get_mut().drain() {
                GdipDeleteFont(font);
            }
            for (_, image) in self.icons.drain(..) {
                if !image.is_null() {
                    GdipDisposeImage(image);
                }
            }
            for (_, image) in self.pngs.get_mut().drain() {
                if !image.is_null() {
                    GdipDisposeImage(image);
                }
            }
            if !self.art.is_null() {
                GdipDisposeImage(self.art);
            }
            if !self.mascot.is_null() {
                GdipDisposeImage(self.mascot);
            }
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
            }
            if !self.image.is_null() {
                GdipDisposeImage(self.image);
            }
            if !self.family.is_null() {
                GdipDeleteFontFamily(self.family);
            }
            if !self.format.is_null() {
                GdipDeleteStringFormat(self.format);
            }
            if self.old != 0 {
                SelectObject(self.dc, self.old);
            }
            if self.bitmap != 0 {
                DeleteObject(self.bitmap);
            }
            if self.dc != 0 {
                DeleteDC(self.dc);
            }
        }
    }
}

#[cfg(test)]
mod artwork_tests {
    use super::*;
    #[test]
    fn same_title_reloads_missing_or_replaced_artwork() {
        crate::platform::initialize();
        unsafe {
            let mut canvas = Canvas::new(80, 80, 1.).unwrap();
            canvas.art("same video", None, 0., 0., 32.);
            assert!(canvas.art.is_null());
            let red = std::sync::Arc::new(vec![
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0,
                1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248,
                207, 192, 240, 31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68,
                174, 66, 96, 130,
            ]);
            canvas.art("same video", Some(&red), 0., 0., 32.);
            assert!(!canvas.art.is_null());
            let red_accent = canvas.accent;
            let blue = std::sync::Arc::new(vec![
                137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0,
                1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96,
                96, 248, 255, 31, 0, 3, 2, 1, 255, 230, 119, 11, 174, 0, 0, 0, 0, 73, 69, 78, 68,
                174, 66, 96, 130,
            ]);
            canvas.art("same video", Some(&blue), 0., 0., 32.);
            assert!(!canvas.art.is_null());
            assert_ne!(canvas.accent, red_accent);
            canvas.art("next video", None, 0., 0., 32.);
            assert!(canvas.art.is_null());
            assert_eq!(canvas.accent, 0xff191920);
        }
    }
    #[test]
    fn font_cache_stays_bounded_under_dynamic_sizes() {
        crate::platform::initialize();
        unsafe {
            let canvas = Canvas::new(80, 80, 1.).unwrap();
            for i in 0..400 {
                let size = 6.0 + i as f32 * 0.13;
                canvas.text("z", 0., 0., 20., 20., size, true, 0xffffffff, true);
            }
            assert!(canvas.fonts.borrow().len() <= 64);
        }
    }
}
