use std::{cell::RefCell, collections::HashMap, ffi::c_void, path::Path, ptr::null_mut};
type P = *mut c_void;
#[repr(C)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
#[repr(C)]
struct Point {
    x: f32,
    y: f32,
}
#[repr(C)]
struct GdiStart {
    version: u32,
    callback: usize,
    background: i32,
    codecs: i32,
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiStart, out: P) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromScan0(
        w: i32,
        h: i32,
        stride: i32,
        format: i32,
        bits: *mut u8,
        bmp: *mut P,
    ) -> i32;
    fn GdipGetImageGraphicsContext(image: P, graphics: *mut P) -> i32;
    fn GdipDeleteGraphics(graphics: P) -> i32;
    fn GdipSetSmoothingMode(g: P, m: i32) -> i32;
    fn GdipSetPixelOffsetMode(g: P, m: i32) -> i32;
    fn GdipSetTextRenderingHint(g: P, h: i32) -> i32;
    fn GdipCreateSolidFill(color: u32, fill: *mut P) -> i32;
    fn GdipCreateLineBrushFromRect(
        rect: *const RectF,
        a: u32,
        b: u32,
        mode: i32,
        wrap: i32,
        brush: *mut P,
    ) -> i32;
    fn GdipDeleteBrush(b: P) -> i32;
    fn GdipFillRectangle(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillEllipse(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillPolygon(g: P, b: P, pts: *const Point, n: i32, mode: i32) -> i32;
    fn GdipCreatePen1(col: u32, width: f32, unit: i32, pen: *mut P) -> i32;
    fn GdipDeletePen(p: P) -> i32;
    fn GdipDrawLine(g: P, p: P, x: f32, y: f32, a: f32, b: f32) -> i32;
    fn GdipDrawEllipse(g: P, p: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, collection: P, family: *mut P) -> i32;
    fn GdipDeleteFontFamily(f: P) -> i32;
    fn GdipCreateFont(family: P, size: f32, style: i32, units: i32, font: *mut P) -> i32;
    fn GdipDeleteFont(font: P) -> i32;
    fn GdipCreateStringFormat(flags: i32, lang: u16, format: *mut P) -> i32;
    fn GdipSetStringFormatAlign(fmt: P, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(fmt: P, align: i32) -> i32;
    fn GdipSetStringFormatTrimming(fmt: P, trimming: i32) -> i32;
    fn GdipDeleteStringFormat(fmt: P) -> i32;
    fn GdipDrawString(
        g: P,
        text: *const u16,
        len: i32,
        font: P,
        area: *const RectF,
        fmt: P,
        b: P,
    ) -> i32;
    fn GdipLoadImageFromStream(stream: P, image: *mut P) -> i32;
    fn GdipLoadImageFromFile(name: *const u16, image: *mut P) -> i32;
    fn GdipGetImageWidth(image: P, w: *mut u32) -> i32;
    fn GdipGetImageHeight(image: P, h: *mut u32) -> i32;
    fn GdipDisposeImage(image: P) -> i32;
    fn GdipDrawImageRectRect(
        g: P,
        image: P,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        sx: f32,
        sy: f32,
        sw: f32,
        sh: f32,
        unit: i32,
        attr: P,
        call: P,
        data: P,
    ) -> i32;
    #[cfg(test)]
    fn GdipSaveImageToFile(image: P, name: *const u16, clsid: *const u32, params: P) -> i32;
    fn GdipCreatePath(mode: i32, out: *mut P) -> i32;
    fn GdipAddPathArc(path: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: P) -> i32;
    fn GdipDeletePath(path: P) -> i32;
    fn GdipFillPath(g: P, b: P, path: P) -> i32;
    fn GdipDrawPath(g: P, pen: P, path: P) -> i32;
    fn GdipSetClipPath(g: P, path: P, op: i32) -> i32;
    fn GdipResetClip(g: P) -> i32;
}
#[link(name = "shlwapi")]
extern "system" {
    fn SHCreateMemStream(data: *const u8, size: u32) -> P;
}
#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        dc: isize,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        bits: *const u32,
        header: *const u32,
        usage: u32,
        rop: u32,
    ) -> i32;
    fn SetStretchBltMode(dc: isize, mode: i32) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub struct Engine(usize);
impl Engine {
    pub fn init() -> Self {
        let mut t = 0;
        unsafe {
            assert_eq!(
                GdiplusStartup(
                    &mut t,
                    &GdiStart {
                        version: 1,
                        callback: 0,
                        background: 0,
                        codecs: 0
                    },
                    null_mut()
                ),
                0
            )
        };
        Self(t)
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}
pub struct Image {
    handle: P,
    stream: P,
    w: f32,
    h: f32,
}
impl Image {
    pub fn from_bytes(bytes: &'static [u8]) -> Self {
        unsafe {
            let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as _);
            assert!(!stream.is_null());
            let mut h = null_mut();
            assert_eq!(GdipLoadImageFromStream(stream, &mut h), 0);
            Self::make(h, stream)
        }
    }
    pub fn file(path: &Path) -> Option<Self> {
        unsafe {
            if path.metadata().ok()?.len() > 10_000_000 {
                return None;
            }
            let mut h = null_mut();
            if GdipLoadImageFromFile(wide(&path.to_string_lossy()).as_ptr(), &mut h) != 0 {
                return None;
            }
            let image = Self::make(h, null_mut());
            if image.w > 5000. || image.h > 5000. {
                None
            } else {
                Some(image)
            }
        }
    }
    unsafe fn make(handle: P, stream: P) -> Self {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(handle, &mut w);
        GdipGetImageHeight(handle, &mut h);
        Self {
            handle,
            stream,
            w: w.max(1) as f32,
            h: h.max(1) as f32,
        }
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.handle);
            if !self.stream.is_null() {
                let vt = *(self.stream as *const *const P);
                let release: unsafe extern "system" fn(P) -> u32 = std::mem::transmute(*vt.add(2));
                release(self.stream);
            }
        }
    }
}
unsafe fn solid(color: u32) -> P {
    let mut b = null_mut();
    GdipCreateSolidFill(color, &mut b);
    b
}
unsafe fn pen(width: f32, color: u32) -> P {
    let mut p = null_mut();
    GdipCreatePen1(color, width, 2, &mut p);
    p
}
unsafe fn rr(x: f32, y: f32, w: f32, h: f32, r: f32) -> P {
    let mut path = null_mut();
    GdipCreatePath(0, &mut path);
    let d = 2. * r.min(w * 0.5).min(h * 0.5);
    for (a, b, start) in [
        (x, y, 180.),
        (x + w - d, y, 270.),
        (x + w - d, y + h - d, 0.),
        (x, y + h - d, 90.),
    ] {
        GdipAddPathArc(path, a, b, d, d, start, 90.);
    }
    GdipClosePathFigure(path);
    path
}
pub struct Canvas {
    g: P,
    bmp: P,
    buf: Vec<u32>,
    fonts: RefCell<HashMap<(i32, i32), P>>,
}
// Coordinates, bounds and colours deliberately follow the flat GDI+ API.
#[allow(clippy::too_many_arguments)]
impl Canvas {
    pub fn new() -> Self {
        unsafe {
            let mut buf = vec![0u32; 1600 * 900];
            let mut bmp = null_mut();
            let mut g = null_mut();
            assert_eq!(
                GdipCreateBitmapFromScan0(
                    1600,
                    900,
                    6400,
                    0xE200B,
                    buf.as_mut_ptr().cast(),
                    &mut bmp
                ),
                0
            );
            assert_eq!(GdipGetImageGraphicsContext(bmp, &mut g), 0);
            GdipSetSmoothingMode(g, 4);
            GdipSetPixelOffsetMode(g, 4);
            GdipSetTextRenderingHint(g, 4);
            Self {
                g,
                bmp,
                buf,
                fonts: RefCell::new(HashMap::new()),
            }
        }
    }
    pub fn show(&self, dc: isize, w: i32, h: i32, fast: bool) {
        unsafe {
            let hdr = [
                40u32,
                1600,
                (-900i32) as u32,
                (32 << 16) | 1,
                0,
                0,
                0,
                0,
                0,
                0,
            ];
            SetStretchBltMode(dc, if fast { 3 } else { 4 });
            StretchDIBits(
                dc,
                0,
                0,
                w,
                h,
                0,
                0,
                1600,
                900,
                self.buf.as_ptr(),
                hdr.as_ptr(),
                0,
                0x00CC0020,
            );
        }
    }
    #[cfg(test)]
    pub fn save(&self, name: &str) {
        unsafe {
            let png = [0x557cf406u32, 0x11d31a04, 0x0000739a, 0x2ef31ef8];
            assert_eq!(
                GdipSaveImageToFile(self.bmp, wide(name).as_ptr(), png.as_ptr(), null_mut()),
                0
            );
        }
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        unsafe {
            let b = solid(color);
            GdipFillRectangle(self.g, b, x, y, w, h);
            GdipDeleteBrush(b);
        }
    }
    pub fn gradient(&self, x: f32, y: f32, w: f32, h: f32, top: u32, bottom: u32) {
        self.fade(x, y, w, h, top, bottom, 1)
    }
    pub fn fade(&self, x: f32, y: f32, w: f32, h: f32, a: u32, b: u32, mode: i32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateLineBrushFromRect(&RectF { x, y, w, h }, a, b, mode, 3, &mut brush);
            GdipFillRectangle(self.g, brush, x, y, w, h);
            GdipDeleteBrush(brush);
        }
    }
    pub fn line(&self, x: f32, y: f32, a: f32, b: f32, width: f32, color: u32) {
        unsafe {
            let p = pen(width, color);
            GdipDrawLine(self.g, p, x, y, a, b);
            GdipDeletePen(p);
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, width: f32, color: u32) {
        unsafe {
            let p = pen(width, color);
            GdipDrawEllipse(self.g, p, x - r, y - r, r * 2., r * 2.);
            GdipDeletePen(p);
        }
    }
    pub fn disc(&self, x: f32, y: f32, r: f32, color: u32) {
        unsafe {
            let b = solid(color);
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2., r * 2.);
            GdipDeleteBrush(b);
        }
    }
    pub fn poly(&self, pts: &[(f32, f32)], color: u32) {
        unsafe {
            let pp = pts.iter().map(|&(x, y)| Point { x, y }).collect::<Vec<_>>();
            let b = solid(color);
            GdipFillPolygon(self.g, b, pp.as_ptr(), pp.len() as _, 0);
            GdipDeleteBrush(b);
        }
    }
    pub fn round(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        unsafe {
            let q = rr(x, y, w, h, r);
            let b = solid(color);
            GdipFillPath(self.g, b, q);
            GdipDeleteBrush(b);
            GdipDeletePath(q);
        }
    }
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: u32) {
        unsafe {
            let q = rr(x, y, w, h, r);
            let p = pen(width, color);
            GdipDrawPath(self.g, p, q);
            GdipDeletePen(p);
            GdipDeletePath(q);
        }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        unsafe {
            let q = rr(x, y, w, h, r);
            GdipSetClipPath(self.g, q, 0);
            GdipDeletePath(q);
        }
    }
    pub fn reset(&self) {
        unsafe {
            GdipResetClip(self.g);
        }
    }
    pub fn picture(&self, pic: &Image, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            let scale = (w / pic.w).max(h / pic.h);
            let (sw, sh) = (w / scale, h / scale);
            GdipDrawImageRectRect(
                self.g,
                pic.handle,
                x,
                y,
                w,
                h,
                (pic.w - sw) * 0.5,
                (pic.h - sh) * 0.42,
                sw,
                sh,
                2,
                null_mut(),
                null_mut(),
                null_mut(),
            );
        }
    }
    pub fn text(
        &self,
        t: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        sz: f32,
        bold: bool,
        color: u32,
        align: i32,
    ) {
        self.label(t, x, y, w, h, sz, if bold { 1 } else { 0 }, color, align)
    }
    pub fn icon(&self, chr: char, x: f32, y: f32, size: f32, color: u32) {
        self.label(
            &chr.to_string(),
            x - size,
            y - size,
            size * 2.,
            size * 2.,
            size,
            2,
            color,
            1,
        )
    }
    pub fn label(
        &self,
        t: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        sz: f32,
        face: i32,
        color: u32,
        align: i32,
    ) {
        unsafe {
            let font = *self
                .fonts
                .borrow_mut()
                .entry((sz.round() as i32, face))
                .or_insert_with(|| {
                    let name = match face {
                        2 => "Segoe MDL2 Assets",
                        3 => "Arial Black",
                        4 => "Segoe UI Semibold",
                        _ => "Segoe UI",
                    };
                    let mut family = null_mut();
                    let mut f = null_mut();
                    if GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family)
                        != 0
                    {
                        GdipCreateFontFamilyFromName(
                            wide("Segoe UI").as_ptr(),
                            null_mut(),
                            &mut family,
                        );
                    }
                    GdipCreateFont(
                        family,
                        sz,
                        match face {
                            1 => 1,
                            3 => 2,
                            _ => 0,
                        },
                        2,
                        &mut f,
                    );
                    GdipDeleteFontFamily(family);
                    f
                });
            let mut fmt = null_mut();
            GdipCreateStringFormat(0x1000, 0, &mut fmt);
            GdipSetStringFormatAlign(fmt, align);
            GdipSetStringFormatLineAlign(fmt, 1);
            GdipSetStringFormatTrimming(fmt, 3);
            let b = solid(color);
            let s = wide(t);
            GdipDrawString(
                self.g,
                s.as_ptr(),
                (s.len() - 1) as _,
                font,
                &RectF { x, y, w, h },
                fmt,
                b,
            );
            GdipDeleteBrush(b);
            GdipDeleteStringFormat(fmt);
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.get_mut().values() {
                GdipDeleteFont(*f);
            }
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.bmp);
        }
    }
}
