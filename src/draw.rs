//! Small RAII wrappers around GDI+. Coordinates are device-independent pixels.
use crate::wide;
mod tilt;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{
        Gdi::{self, HDC},
        GdiPlus::*,
    },
};

pub type Color = u32;
pub fn alpha(c: Color, a: u32) -> Color {
    (c & 0xffffff) | (a << 24)
}
pub fn mix(a: Color, b: Color, x: f32) -> Color {
    let t = (x.clamp(0., 1.) * 256.) as u32;
    let ch = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    0xff000000 | ch(16) | ch(8) | ch(0)
}
#[derive(Clone, Copy, Debug, Default)]
pub struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn r(x: i32, y: i32, w: i32, h: i32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn grow(self, d: i32) -> R {
        r(self.x - d, self.y - d, self.w + d * 2, self.h + d * 2)
    }
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}
pub struct Engine(usize);
impl Engine {
    pub fn start() -> Self {
        let mut token = 0;
        let conf = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        assert_eq!(unsafe { GdiplusStartup(&mut token, &conf, null_mut()) }, 0);
        Self(token)
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}

pub struct Image(*mut GpImage, i32, i32);
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0);
        }
    }
}
impl Image {
    pub fn aspect(&self) -> f32 {
        self.1 as f32 / self.2 as f32
    }
    fn blank(w: i32, h: i32) -> Self {
        unsafe {
            let mut p = null_mut();
            assert_eq!(
                GdipCreateBitmapFromScan0(w, h, 0, 0xe200b, null(), &mut p),
                0
            );
            Self(p.cast(), w, h)
        }
    }
    pub fn pixels(w: i32, h: i32, mut data: Vec<u32>) -> Self {
        assert_eq!(data.len(), (w * h) as usize);
        let mut bitmap = null_mut();
        unsafe {
            assert_eq!(
                GdipCreateBitmapFromScan0(
                    w,
                    h,
                    4 * w,
                    0xe200b,
                    data.as_mut_ptr().cast(),
                    &mut bitmap
                ),
                0
            );
            let img = Self(bitmap.cast(), w, h);
            img.copy(w, h)
        }
    }
    fn copy(&self, w: i32, h: i32) -> Self {
        let img = Self::blank(w, h);
        unsafe {
            let mut g = null_mut();
            GdipGetImageGraphicsContext(img.0, &mut g);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
            GdipDrawImageRectI(g, self.0, 0, 0, w, h);
            GdipDeleteGraphics(g);
        }
        img
    }
    fn load(file: &Path, limit: i32) -> Option<Self> {
        let name = wide(&file.to_string_lossy());
        let mut bmp = null_mut();
        unsafe {
            if GdipCreateBitmapFromFile(name.as_ptr(), &mut bmp) != 0 {
                return None;
            }
            if bmp.is_null() {
                return None;
            }
            let mut w = 0;
            let mut h = 0;
            GdipGetImageWidth(bmp.cast(), &mut w);
            GdipGetImageHeight(bmp.cast(), &mut h);
            let img = Self(bmp.cast(), w as i32, h as i32);
            if w == 0 || h == 0 || w as u64 * h as u64 > 36_000_000 {
                return None;
            }
            let s = (limit as f32 / w.max(h) as f32).min(1.);
            // Copy even small images. The original decoder keeps the file locked.
            Some(img.copy((w as f32 * s).max(1.) as i32, (h as f32 * s).max(1.) as i32))
        }
    }
}
#[derive(Default)]
pub struct Cache {
    clock: u64,
    entries: HashMap<(PathBuf, i32), (u64, Option<Image>)>,
    pub scene: Option<Image>,
}
impl Cache {
    pub fn reset(&mut self) {
        self.entries.clear();
        self.scene = None
    }
    // A tiny downsample gives a soft backdrop at desktop size. Keep one
    // temporary preview per cached image and avoid decoding the file again.
    pub fn ambient(&mut self, path: &Path, limit: i32) -> Option<&Image> {
        let key = (path.to_path_buf(), 16);
        if !self.entries.contains_key(&key) {
            let src = self.get(Some(path), limit)?;
            let s = 16. / src.1.max(src.2) as f32;
            let tiny = src.copy(
                (src.1 as f32 * s).round().max(1.) as i32,
                (src.2 as f32 * s).round().max(1.) as i32,
            );
            self.make_room();
            self.entries.insert(key.clone(), (self.clock, Some(tiny)));
        }
        self.entries.get(&key)?.1.as_ref()
    }
    fn make_room(&mut self) {
        if self.entries.len() >= 80 {
            if let Some(k) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.0)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&k);
            }
        }
    }
    pub fn get(&mut self, path: Option<&Path>, limit: i32) -> Option<&Image> {
        let key = (path?.to_owned(), limit);
        self.clock += 1;
        if !self.entries.contains_key(&key) {
            // Keep one decoded hero. A broken banner must not evict the cover
            // we fall back to, or the next paint would reload both from disk.
            let image = Image::load(&key.0, limit);
            if limit > 500 && image.is_some() {
                self.entries
                    .retain(|(_, n), (_, img)| *n <= 500 || img.is_none());
            }
            self.make_room();
            self.entries.insert(key.clone(), (self.clock, image));
        }
        let item = self.entries.get_mut(&key)?;
        item.0 = self.clock;
        item.1.as_ref()
    }
}

struct Shape(*mut GpPath);
impl Drop for Shape {
    fn drop(&mut self) {
        unsafe {
            GdipDeletePath(self.0);
        }
    }
}
impl Shape {
    fn new(b: R, rad: i32) -> Self {
        let mut p = null_mut();
        unsafe {
            GdipCreatePath(FillModeWinding, &mut p);
            let d = (2 * rad).min(b.w).min(b.h);
            if d < 2 {
                GdipAddPathRectangleI(p, b.x, b.y, b.w, b.h);
            } else {
                for (x, y, a) in [
                    (0, 0, 180.),
                    (b.w - d, 0, 270.),
                    (b.w - d, b.h - d, 0.),
                    (0, b.h - d, 90.),
                ] {
                    GdipAddPathArcI(p, b.x + x, b.y + y, d, d, a, 90.);
                }
                GdipClosePathFigure(p);
            }
        }
        Self(p)
    }
}

// Keep the back buffer at the physical size of the client area. GDI+ draws
// the artwork into it and Windows lays out each line of text at screen DPI.
pub struct Canvas {
    g: *mut GpGraphics,
    dc: HDC,
    bitmap: Gdi::HBITMAP,
    previous: Gdi::HGDIOBJ,
    fonts: RefCell<HashMap<(i32, i32), Gdi::HFONT>>,
    bits: *mut u32,
    scale: f32,
    pixels: (i32, i32),
    pub w: i32,
    pub h: i32,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
            for font in self.fonts.get_mut().values() {
                Gdi::DeleteObject(*font);
            }
            Gdi::SelectObject(self.dc, self.previous);
            Gdi::DeleteObject(self.bitmap);
            Gdi::DeleteDC(self.dc);
        }
    }
}
impl Canvas {
    pub fn new(w: i32, h: i32, scale: f32) -> Self {
        let mut g = null_mut();
        unsafe {
            let dc = Gdi::CreateCompatibleDC(null_mut());
            let info = Gdi::BITMAPINFO {
                bmiHeader: Gdi::BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<Gdi::BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bitmap =
                Gdi::CreateDIBSection(dc, &info, Gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bitmap.is_null());
            let previous = Gdi::SelectObject(dc, bitmap);
            assert_eq!(GdipCreateFromHDC(dc, &mut g), 0);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetInterpolationMode(g, InterpolationModeBilinear);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipScaleWorldTransform(g, scale, scale, MatrixOrderPrepend);
            Self {
                g,
                bits: bits.cast(),
                dc,
                bitmap,
                previous,
                fonts: RefCell::default(),
                scale,
                pixels: (w, h),
                w: (w as f32 / scale) as i32,
                h: (h as f32 / scale) as i32,
            }
        }
    }
    pub fn present(&self, dc: HDC) {
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
            Gdi::BitBlt(
                dc,
                0,
                0,
                self.pixels.0,
                self.pixels.1,
                self.dc,
                0,
                0,
                Gdi::SRCCOPY,
            );
        }
    }
    #[cfg(test)]
    pub fn png(&self, path: &str) {
        self.save_fixture(path, 0x557cf406_1a04_11d3_9a73_0000f81ef32e)
    }
    #[cfg(test)]
    pub fn save_fixture(&self, path: &str, format: u128) {
        let guid = windows_sys::core::GUID::from_u128(format);
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
            Gdi::GdiFlush();
            let mut bmp = null_mut();
            assert_eq!(
                GdipCreateBitmapFromHBITMAP(self.bitmap, null_mut(), &mut bmp),
                0
            );
            let img = Image(bmp.cast(), self.pixels.0, self.pixels.1);
            assert_eq!(
                GdipSaveImageToFile(img.0, wide(path).as_ptr(), &guid, null()),
                0
            );
        }
    }
    pub fn clear(&self, c: Color) {
        unsafe {
            GdipGraphicsClear(self.g, c);
        }
    }
    pub fn fill(&self, b: R, rad: i32, c: Color) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(c, &mut brush);
            if rad == 0 {
                GdipFillRectangleI(self.g, brush.cast(), b.x, b.y, b.w, b.h);
            } else {
                GdipFillPath(self.g, brush.cast(), Shape::new(b, rad).0);
            }
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn stroke(&self, b: R, rad: i32, c: Color, size: f32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(c, size, UnitPixel, &mut pen);
            GdipDrawPath(self.g, pen, Shape::new(b, rad).0);
            GdipDeletePen(pen);
        }
    }
    pub fn line(&self, start: (i32, i32), end: (i32, i32), c: Color, size: f32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(c, size, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawLineI(self.g, pen, start.0, start.1, end.0, end.1);
            GdipDeletePen(pen);
        }
    }
    pub fn triangle(&self, b: R, color: Color) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color, &mut brush);
            let points = [
                Point { X: b.x, Y: b.y },
                Point {
                    X: b.x + b.w,
                    Y: b.center().1,
                },
                Point {
                    X: b.x,
                    Y: b.y + b.h,
                },
            ];
            GdipFillPolygonI(self.g, brush.cast(), points.as_ptr(), 3, FillModeWinding);
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn ring(&self, orb: R, angle: f32, front: bool, color: Color, size: f32) {
        let (x, y) = orb.center();
        let rx = orb.w as f32 * 0.74;
        let ry = orb.h as f32 * 0.135;
        unsafe {
            let mut state = 0;
            let mut pen = null_mut();
            GdipSaveGraphics(self.g, &mut state);
            GdipTranslateWorldTransform(self.g, x as f32, y as f32, MatrixOrderPrepend);
            GdipRotateWorldTransform(self.g, angle, MatrixOrderPrepend);
            GdipCreatePen1(color, size, UnitPixel, &mut pen);
            GdipDrawArc(
                self.g,
                pen,
                -rx,
                -ry,
                2. * rx,
                2. * ry,
                if front { 0. } else { 180. },
                180.,
            );
            GdipDeletePen(pen);
            GdipRestoreGraphics(self.g, state);
        }
    }
    pub fn grad(&self, b: R, rad: i32, from: Color, to: Color, horizontal: bool) {
        self.gradient(b, rad, [from, to], [0., 1.], horizontal)
    }
    pub fn gradient<const N: usize>(
        &self,
        b: R,
        rad: i32,
        colors: [Color; N],
        stops: [f32; N],
        horizontal: bool,
    ) {
        let mut br = null_mut();
        let p = PointF {
            X: b.x as f32,
            Y: b.y as f32,
        };
        let q = if horizontal {
            PointF {
                X: (b.x + b.w) as f32,
                Y: p.Y,
            }
        } else {
            PointF {
                X: p.X,
                Y: (b.y + b.h) as f32,
            }
        };
        unsafe {
            GdipCreateLineBrush(
                &p,
                &q,
                colors[0],
                colors[N - 1],
                WrapModeTileFlipXY,
                &mut br,
            );
            if N > 2 {
                GdipSetLinePresetBlend(br, colors.as_ptr(), stops.as_ptr(), N as i32);
            }
            GdipFillPath(self.g, br.cast(), Shape::new(b, rad).0);
            GdipDeleteBrush(br.cast());
        }
    }
    pub fn clip(&self, b: R, rad: i32) -> u32 {
        unsafe {
            let mut state = 0;
            GdipSaveGraphics(self.g, &mut state);
            GdipSetClipPath(self.g, Shape::new(b, rad).0, CombineModeIntersect);
            state
        }
    }
    pub fn restore(&self, state: u32) {
        unsafe {
            GdipRestoreGraphics(self.g, state);
        }
    }
    pub fn image(&self, b: R, img: &Image, rad: i32) {
        let state = self.clip(b, rad);
        let scale = (img.1 as f32 / b.w as f32).min(img.2 as f32 / b.h as f32);
        let (sw, sh) = (b.w as f32 * scale, b.h as f32 * scale);
        unsafe {
            GdipDrawImageRectRect(
                self.g,
                img.0,
                b.x as f32,
                b.y as f32,
                b.w as f32,
                b.h as f32,
                (img.1 as f32 - sw) / 2.,
                (img.2 as f32 - sh) / 2.,
                sw,
                sh,
                UnitPixel,
                null(),
                0,
                null_mut(),
            );
        }
        self.restore(state)
    }
    pub fn label(&self, b: R, s: &str, size: i32, c: Color, bold: bool) {
        self.text(b, s, size, c, if bold { 1 } else { 0 }, 0);
    }
    pub fn center(&self, b: R, s: &str, size: i32, c: Color, bold: bool) {
        self.text(b, s, size, c, if bold { 1 } else { 0 }, 1);
    }
    pub fn icon(&self, b: R, s: &str, size: i32, c: Color) {
        if s == "folder" {
            let (x, y) = b.center();
            let w = size / 2;
            let h = (size * 3 / 8).max(5);
            for (p, q) in [
                ((-w, h), (-w, -h)),
                ((-w, -h), (-2, -h)),
                ((-2, -h), (1, 3 - h)),
                ((1, 3 - h), (w, 3 - h)),
                ((w, 3 - h), (w, h)),
                ((w, h), (-w, h)),
                ((-w, 5 - h), (w, 5 - h)),
            ] {
                self.line((p.0 + x, p.1 + y), (q.0 + x, q.1 + y), c, 1.55);
            }
        } else {
            self.text(b, s, size, c, 2, 1)
        }
    }
    pub fn body(&self, b: R, s: &str, size: i32, c: Color) {
        self.text(b, s, size, c, 0, 2)
    }
    pub fn path(&self, b: R, s: &str, size: i32, c: Color) {
        self.text(b, s, size, c, 0, 3)
    }
    fn font(&self, size: i32, style: i32) -> Gdi::HFONT {
        let px = |n: i32| (n as f32 * self.scale).round() as i32;
        unsafe {
            *self
                .fonts
                .borrow_mut()
                .entry((size, style))
                .or_insert_with(|| {
                    let (face, weight) = match style {
                        2 => ("Segoe MDL2 Assets", Gdi::FW_NORMAL),
                        1 if size >= 22 => ("Segoe UI", Gdi::FW_BOLD),
                        1 => ("Segoe UI Semibold", Gdi::FW_NORMAL),
                        _ => ("Segoe UI", Gdi::FW_NORMAL),
                    };
                    Gdi::CreateFontW(
                        -px(size),
                        0,
                        0,
                        0,
                        weight as i32,
                        0,
                        0,
                        0,
                        Gdi::DEFAULT_CHARSET as u32,
                        0,
                        0,
                        if size >= 22 || style == 2 {
                            Gdi::ANTIALIASED_QUALITY
                        } else {
                            Gdi::CLEARTYPE_QUALITY
                        } as u32,
                        0,
                        wide(face).as_ptr(),
                    )
                })
        }
    }
    // Measure the same native font with the same wrap settings used to paint it.
    pub fn measure(&self, s: &str, size: i32, bold: bool, width: i32) -> (i32, i32) {
        if s.is_empty() {
            return (0, 0);
        }
        let mut rect = RECT {
            right: (width as f32 * self.scale).round() as i32,
            ..Default::default()
        };
        let flags = Gdi::DT_CALCRECT | Gdi::DT_NOPREFIX | Gdi::DT_WORDBREAK | Gdi::DT_EDITCONTROL;
        unsafe {
            let old = Gdi::SelectObject(self.dc, self.font(size, bold as i32));
            Gdi::DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut rect, flags);
            Gdi::SelectObject(self.dc, old);
        }
        let logical = |v: i32| (v as f32 / self.scale).ceil() as i32;
        (logical(rect.right), logical(rect.bottom))
    }
    pub fn heading(&self, b: R, s: &str, size: i32, c: Color) {
        self.text(b, s, size, c, 1, 2)
    }
    fn text(&self, b: R, s: &str, size: i32, c: Color, style: i32, align: i32) {
        if s.is_empty() || b.w <= 0 || b.h <= 0 {
            return;
        }
        let px = |n: i32| (n as f32 * self.scale).round() as i32;
        let mut rect = RECT {
            left: px(b.x),
            top: px(b.y),
            right: px(b.x + b.w),
            bottom: px(b.y + b.h),
        };
        let flags = Gdi::DT_NOPREFIX
            | if align == 3 {
                Gdi::DT_PATH_ELLIPSIS
            } else {
                Gdi::DT_END_ELLIPSIS
            }
            | match align {
                2 => Gdi::DT_WORDBREAK | Gdi::DT_EDITCONTROL,
                1 => Gdi::DT_CENTER | Gdi::DT_VCENTER | Gdi::DT_SINGLELINE,
                _ => Gdi::DT_VCENTER | Gdi::DT_SINGLELINE,
            };
        unsafe {
            let font = self.font(size, style);
            let mut clip = RectF::default();
            GdipGetVisibleClipBounds(self.g, &mut clip);
            let mut dc = null_mut();
            if GdipGetDC(self.g, &mut dc) != 0 {
                return;
            }
            let state = Gdi::SaveDC(dc);
            let screen = |v: f32| (v * self.scale).round() as i32;
            Gdi::IntersectClipRect(
                dc,
                screen(clip.X),
                screen(clip.Y),
                screen(clip.X + clip.Width),
                screen(clip.Y + clip.Height),
            );
            Gdi::SelectObject(dc, font);
            Gdi::SetBkMode(dc, Gdi::TRANSPARENT as i32);
            Gdi::SetTextColor(dc, (c.swap_bytes() >> 8) & 0xffffff);
            Gdi::DrawTextW(dc, wide(s).as_ptr(), -1, &mut rect, flags);
            Gdi::RestoreDC(dc, state);
            GdipReleaseDC(self.g, dc);
        }
    }
}

// Hold the outgoing view and a temporary composite only for the duration of
// the slide. The destination canvas stays sharp and can be reused on each tick.
pub struct Slide {
    previous: Canvas,
    buffer: Canvas,
    start: std::time::Instant,
    forward: bool,
    header: i32,
}
impl Slide {
    pub fn new(previous: Canvas, scale: f32, from: u8, to: u8) -> Self {
        let (w, h) = previous.pixels;
        let library = 2..=4;
        let header = if library.contains(&from) && library.contains(&to) {
            (78. * scale).round() as i32
        } else {
            0
        };
        Self {
            previous,
            buffer: Canvas::new(w, h, scale),
            start: std::time::Instant::now(),
            forward: to > from,
            header,
        }
    }
    pub fn finished(&self, next: &Canvas) -> bool {
        self.start.elapsed().as_millis() >= 220
            || next.pixels != self.previous.pixels
            || next.scale != self.buffer.scale
    }
    pub fn present(&self, next: &Canvas, dc: HDC) {
        let t = (self.start.elapsed().as_secs_f32() / 0.22).min(1.);
        self.compose(next, t);
        self.buffer.present(dc);
    }
    fn compose(&self, next: &Canvas, progress: f32) {
        let (w, h) = next.pixels;
        let t = 1. - (1. - progress).powi(3);
        let shift = (next.scale * 36. * (1. - t)).round() as i32;
        let x = if self.forward { shift } else { 0 };
        let top = self.header;
        let fade = Gdi::BLENDFUNCTION {
            BlendOp: Gdi::AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (t * 255.).round() as u8,
            AlphaFormat: 0,
        };
        unsafe {
            GdipFlush(next.g, FlushIntentionSync);
            GdipFlush(self.previous.g, FlushIntentionSync);
            let out = self.buffer.dc;
            if top > 0 {
                Gdi::BitBlt(out, 0, 0, w, top, next.dc, 0, 0, Gdi::SRCCOPY);
            }
            Gdi::BitBlt(
                out,
                0,
                top,
                w,
                h - top,
                self.previous.dc,
                0,
                top,
                Gdi::SRCCOPY,
            );
            Gdi::GdiAlphaBlend(
                out,
                x,
                top,
                w - shift,
                h - top,
                next.dc,
                shift - x,
                top,
                w - shift,
                h - top,
                fade,
            );
        }
    }
}
