//! Small GDI+ canvas. All drawing values are in device independent pixels.
//! BGRA memory can be consumed by GDI StretchDIBits / UpdateLayeredWindow.
use std::ptr::null_mut;
#[cfg(test)]
use windows::core::GUID;
use windows::core::PCWSTR;
use windows::Win32::Graphics::GdiPlus::*;
pub type Color = u32;
pub type Pt = (f32, f32);
pub const PAPER: Color = 0xffffffff;
pub const INK: Color = 0xff000000;
pub fn alpha(c: Color, t: f32) -> Color {
    ((t.clamp(0., 1.) * (c >> 24) as f32).round() as u32) << 24 | (c & 0xffffff)
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0., 1.);
    let f = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    f(0) | f(8) | f(16) | f(24)
}
pub fn polar(x: f32, y: f32, r: f32, deg: f32) -> Pt {
    let (s, c) = deg.to_radians().sin_cos();
    (x + c * r, y + s * r)
}
// GDI+ startup, font initialization and shutdown are process-wide. The product
// owns one engine on its UI thread. Run in-memory render tests the same way.
#[cfg(test)]
static RENDER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub struct Engine {
    id: usize,
    #[cfg(test)]
    _guard: std::sync::MutexGuard<'static, ()>,
}
impl Engine {
    pub fn start() -> Self {
        unsafe {
            #[cfg(test)]
            let guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut id = 0;
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            };
            assert_eq!(GdiplusStartup(&mut id, &input, null_mut()), Ok);
            Self {
                id,
                #[cfg(test)]
                _guard: guard,
            }
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.id) }
    }
}
#[derive(Clone, Copy)]
pub enum Face {
    Zh,
    Zb,
    Sb,
    Bold,
}
pub use Face::*;
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub bytes: Vec<u8>,
    bitmap: *mut GpBitmap,
    g: *mut GpGraphics,
    format: *mut GpStringFormat,
    families: [*mut GpFontFamily; 3],
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteStringFormat(self.format);
            for f in self.families {
                GdipDeleteFontFamily(f);
            }
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.bitmap.cast());
        }
    }
}
impl Canvas {
    pub fn new(w: i32, h: i32, scale: f32) -> Self {
        unsafe {
            assert!(w > 0 && h > 0);
            let mut bytes = vec![0; w as usize * h as usize * 4];
            let (mut bitmap, mut g, mut format) = (null_mut(), null_mut(), null_mut());
            // PixelFormat32bppPARGB
            assert_eq!(
                GdipCreateBitmapFromScan0(
                    w,
                    h,
                    w * 4,
                    0xe200b,
                    Some(bytes.as_mut_ptr()),
                    &mut bitmap
                ),
                Ok
            );
            assert_eq!(GdipGetImageGraphicsContext(bitmap.cast(), &mut g), Ok);
            GdipSetPageUnit(g, UnitPixel);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipStringFormatGetGenericTypographic(&mut format);
            GdipSetStringFormatFlags(
                format,
                StringFormatFlagsNoWrap.0 | StringFormatFlagsNoClip.0,
            );
            GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
            GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
            let families = ["Microsoft YaHei UI", "Segoe UI", "Segoe UI Semibold"].map(|name| {
                let mut f = null_mut();
                let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                if GdipCreateFontFamilyFromName(PCWSTR(wide.as_ptr()), null_mut(), &mut f) != Ok {
                    GdipGetGenericFontFamilySansSerif(&mut f);
                }
                f
            });
            let c = Self {
                w,
                h,
                bytes,
                bitmap,
                g,
                format,
                families,
            };
            c.scale(scale);
            c
        }
    }
    pub fn save(&self) -> u32 {
        unsafe {
            let mut s = 0;
            GdipSaveGraphics(self.g, &mut s);
            s
        }
    }
    pub fn restore(&self, s: u32) {
        unsafe {
            GdipRestoreGraphics(self.g, s);
        }
    }
    pub fn shift(&self, x: f32, y: f32) {
        unsafe {
            GdipTranslateWorldTransform(self.g, x, y, MatrixOrderPrepend);
        }
    }
    pub fn scale(&self, t: f32) {
        unsafe {
            GdipScaleWorldTransform(self.g, t, t, MatrixOrderPrepend);
        }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            GdipSetClipRect(self.g, x, y, w, h, CombineModeIntersect);
        }
    }
    pub fn flush(&self) {
        unsafe {
            GdipFlush(self.g, FlushIntentionSync);
        }
    }
    #[cfg(test)]
    pub fn png(&self, file: &str) {
        unsafe {
            self.flush();
            let wide: Vec<u16> = file.encode_utf16().chain(Some(0)).collect();
            let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            assert_eq!(
                GdipSaveImageToFile(
                    self.bitmap.cast(),
                    PCWSTR(wide.as_ptr()),
                    &png,
                    std::ptr::null()
                ),
                Ok
            );
        }
    }
    fn brush(&self, c: u32) -> *mut GpBrush {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(c, &mut b);
            b.cast()
        }
    }
    fn pen(&self, c: u32, t: f32) -> *mut GpPen {
        unsafe {
            let mut p = null_mut();
            GdipCreatePen1(c, t, UnitWorld, &mut p);
            GdipSetPenLineCap197819(p, LineCapRound, LineCapRound, DashCapRound);
            p
        }
    }
    pub fn line(&self, a: Pt, b: Pt, t: f32, c: Color) {
        unsafe {
            let p = self.pen(c, t);
            GdipDrawLine(self.g, p, a.0, a.1, b.0, b.1);
            GdipDeletePen(p);
        }
    }
    pub fn lines(&self, v: &[Pt], t: f32, c: Color) {
        for i in 1..v.len() {
            self.line(v[i - 1], v[i], t, c)
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Color) {
        unsafe {
            let b = self.brush(c);
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2., r * 2.);
            GdipDeleteBrush(b);
        }
    }
    pub fn arc(&self, x: f32, y: f32, r: f32, a: f32, s: f32, t: f32, c: Color) {
        unsafe {
            if s.abs() < 0.01 {
                return;
            }
            let p = self.pen(c, t);
            if s.abs() >= 360. {
                GdipDrawEllipse(self.g, p, x - r, y - r, r * 2., r * 2.);
            } else {
                GdipDrawArc(self.g, p, x - r, y - r, r * 2., r * 2., a, s);
            }
            GdipDeletePen(p);
        }
    }
    fn path(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeWinding, &mut p);
            let d = (r * 2.).min(w).min(h);
            if d <= 0. {
                GdipAddPathRectangle(p, x, y, w, h);
            } else {
                for (u, v, a) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArc(p, u, v, d, d, a, 90.);
                }
            }
            GdipClosePathFigure(p);
            p
        }
    }
    /// Crop a uniformly scaled panel to the current reveal height. Both pieces
    /// use the same pixel grid. The lower rounded edge and shadow stay intact.
    pub fn reveal(&self, source: &Canvas, x: i32, y: i32, zoom: f32, cut: i32, bottom: i32) {
        let state = self.save();
        unsafe {
            GdipResetWorldTransform(self.g);
            GdipGraphicsClear(self.g, 0);
            GdipSetInterpolationMode(self.g, InterpolationModeBilinear);
            GdipSetCompositingMode(self.g, CompositingModeSourceCopy);
            let width = (source.w as f32 * zoom).round() as i32;
            let top = (cut as f32 * zoom).round() as i32;
            for (src_y, src_h, dst_y, dst_h) in [
                (0, cut, y, top),
                (
                    source.h - bottom,
                    bottom,
                    y + top,
                    (bottom as f32 * zoom).round() as i32,
                ),
            ] {
                GdipDrawImageRectRectI(
                    self.g,
                    source.bitmap.cast(),
                    x,
                    dst_y,
                    width,
                    dst_h,
                    0,
                    src_y,
                    source.w,
                    src_h,
                    UnitPixel,
                    std::ptr::null(),
                    0,
                    null_mut(),
                );
            }
        }
        self.restore(state);
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        unsafe {
            let b = self.brush(c);
            if r <= 0. {
                GdipFillRectangle(self.g, b, x, y, w, h);
            } else {
                let p = self.path(x, y, w, h, r);
                GdipFillPath(self.g, b, p);
                GdipDeletePath(p);
            }
            GdipDeleteBrush(b);
        }
    }
    pub fn grad(&self, x: f32, y: f32, w: f32, h: f32, r: f32, a: Color, b: Color) {
        unsafe {
            let mut fill = null_mut();
            let p = self.path(x, y, w, h, r);
            GdipCreateLineBrush(
                &PointF { X: x, Y: y - 1. },
                &PointF {
                    X: x,
                    Y: y + h + 1.,
                },
                a,
                b,
                WrapModeTileFlipXY,
                &mut fill,
            );
            GdipFillPath(self.g, fill.cast(), p);
            GdipDeletePath(p);
            GdipDeleteBrush(fill.cast());
        }
    }
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Color) {
        unsafe {
            let p = self.path(x, y, w, h, r);
            let pen = self.pen(c, t);
            GdipDrawPath(self.g, pen, p);
            GdipDeletePath(p);
            GdipDeletePen(pen);
        }
    }
    pub fn measure(&self, face: Face, size: f32, s: &str) -> f32 {
        unsafe {
            let (i, b) = match face {
                Zh => (0, 0),
                Zb => (0, 1),
                Sb => (2, 0),
                Bold => (1, 1),
            };
            let mut font = null_mut();
            GdipCreateFont(self.families[i], size, b, UnitPixel, &mut font);
            let txt: Vec<_> = s.encode_utf16().collect();
            let mut rc = RectF::default();
            GdipSetStringFormatAlign(self.format, StringAlignmentNear);
            GdipMeasureString(
                self.g,
                PCWSTR(txt.as_ptr()),
                txt.len() as i32,
                font,
                &RectF::default(),
                self.format,
                &mut rc,
                null_mut(),
                null_mut(),
            );
            GdipDeleteFont(font);
            rc.Width
        }
    }
    pub fn text(
        &self,
        x: f32,
        cy: f32,
        w: f32,
        size: f32,
        face: Face,
        c: Color,
        align: i32,
        s: &str,
    ) {
        unsafe {
            let (idx, bold) = match face {
                Zh => (0, 0),
                Zb => (0, 1),
                Sb => (2, 0),
                Bold => (1, 1),
            };

            let str16: Vec<u16> = s.encode_utf16().collect();
            GdipSetStringFormatAlign(self.format, StringAlignment(align));
            let rc = RectF {
                X: x,
                Y: cy - size,
                Width: w,
                Height: size * 2.,
            };
            let brush = self.brush(c);
            if idx == 0 {
                let mut path = null_mut();
                GdipCreatePath(FillModeWinding, &mut path);
                GdipAddPathString(
                    path,
                    PCWSTR(str16.as_ptr()),
                    str16.len() as i32,
                    self.families[idx],
                    bold,
                    size,
                    &rc,
                    self.format,
                );
                GdipFillPath(self.g, brush, path);
                GdipDeletePath(path);
            } else {
                let mut font = null_mut();
                GdipCreateFont(self.families[idx], size, bold, UnitPixel, &mut font);
                GdipDrawString(
                    self.g,
                    PCWSTR(str16.as_ptr()),
                    str16.len() as i32,
                    font,
                    &rc,
                    self.format,
                    brush,
                );
                GdipDeleteFont(font);
            }
            GdipDeleteBrush(brush);
        }
    }
    pub fn mid(&self, x: f32, y: f32, size: f32, face: Face, c: Color, s: &str) {
        self.text(x - 220., y, 440., size, face, c, 1, s)
    }
    pub fn left(&self, x: f32, y: f32, w: f32, size: f32, face: Face, c: Color, s: &str) {
        self.text(x, y, w, size, face, c, 0, s)
    }
}
