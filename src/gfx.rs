use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, Prefix},
    ptr::null_mut,
};
type P = *mut c_void;
const LOGICAL_W: f32 = 1600.;
const LOGICAL_H: f32 = 900.;
#[repr(C)]
struct FileInfo {
    icon: isize,
    index: i32,
    attributes: u32,
    display_name: [u16; 260],
    type_name: [u16; 80],
}
#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(
        path: *const u16,
        attributes: u32,
        info: *mut FileInfo,
        size: u32,
        flags: u32,
    ) -> usize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn DestroyIcon(icon: isize) -> i32;
}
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
    fn GdipSetInterpolationMode(g: P, mode: i32) -> i32;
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
    fn GdipSetPenStartCap(p: P, cap: i32) -> i32;
    fn GdipSetPenEndCap(p: P, cap: i32) -> i32;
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
    fn GdipCreateBitmapFromHICON(icon: isize, image: *mut P) -> i32;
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
    fn GdipAddPathRectangle(path: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipAddPathArc(path: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(path: P) -> i32;
    fn GdipDeletePath(path: P) -> i32;
    fn GdipFillPath(g: P, b: P, path: P) -> i32;
    fn GdipDrawPath(g: P, pen: P, path: P) -> i32;
    fn GdipSetClipPath(g: P, path: P, op: i32) -> i32;
    fn GdipResetClip(g: P) -> i32;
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
    fn SetBrushOrgEx(dc: isize, x: i32, y: i32, old: *mut [i32; 2]) -> i32;
    fn PatBlt(dc: isize, x: i32, y: i32, w: i32, h: i32, mode: u32) -> i32;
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
    w: f32,
    h: f32,
}
impl Image {
    /// Read the executable's icon on the UI thread, which already owns a COM apartment.
    pub fn exe_icon(path: &Path) -> Option<Self> {
        if !path.is_absolute() || !path.extension()?.to_str()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        let mut components = path.components();
        let Component::Prefix(prefix) = components.next()? else {
            return None;
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return None;
        };
        let root = [letter as u16, 58, 92, 0];
        // Do not dereference mapped network drives, UNC paths, junctions or remote placeholders.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
            return None;
        }
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if name.len() > 260 || name[..name.len() - 1].contains(&0) {
            return None;
        }
        let mut local = prefix.as_os_str().to_owned();
        local.push("\\");
        let mut local = std::path::PathBuf::from(local);
        for item in components {
            let part = match item {
                Component::RootDir => continue,
                Component::Normal(part) if !part.encode_wide().any(|c| c == 58) => part,
                _ => return None,
            };
            local.push(part);
            let attr = local.symlink_metadata().ok()?.file_attributes();
            if attr & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
                return None;
            }
        }
        if !local.is_file() {
            return None;
        }
        unsafe {
            let mut info: FileInfo = std::mem::zeroed();
            let result = SHGetFileInfoW(
                name.as_ptr(),
                0,
                &mut info,
                std::mem::size_of::<FileInfo>() as u32,
                0x100,
            );
            if result == 0 || info.icon == 0 {
                return None;
            }
            let mut image = null_mut();
            let status = GdipCreateBitmapFromHICON(info.icon, &mut image);
            DestroyIcon(info.icon);
            (status == 0 && !image.is_null()).then(|| Self::make(image))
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
            let image = Self::make(h);
            if image.w > 5000. || image.h > 5000. {
                None
            } else {
                Some(image)
            }
        }
    }
    unsafe fn make(handle: P) -> Self {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(handle, &mut w);
        GdipGetImageHeight(handle, &mut h);
        Self {
            handle,
            w: w.max(1) as f32,
            h: h.max(1) as f32,
        }
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.handle);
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
    if r <= 0. {
        GdipAddPathRectangle(path, x, y, w, h);
        return path;
    }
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
    width: i32,
    height: i32,
    scale: f32,
    left: f32,
    top: f32,
    fonts: RefCell<HashMap<(i32, i32), P>>,
}
// Coordinates, bounds and colours deliberately follow the flat GDI+ API.
#[allow(clippy::too_many_arguments)]
impl Canvas {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::for_size(1600, 900)
    }
    pub fn for_size(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(1) as f64, h.max(1) as f64);
        let cap = (1920. / w).min(1080. / h).min(1.);
        let width = (w * cap).round().max(1.) as i32;
        let height = (h * cap).round().max(1.) as i32;
        let scale = (width as f32 / LOGICAL_W).min(height as f32 / LOGICAL_H);
        unsafe {
            let mut buf = vec![0u32; (width * height) as usize];
            let mut bmp = null_mut();
            let mut g = null_mut();
            assert_eq!(
                GdipCreateBitmapFromScan0(
                    width,
                    height,
                    width * 4,
                    0xE200B,
                    buf.as_mut_ptr().cast(),
                    &mut bmp
                ),
                0
            );
            assert_eq!(GdipGetImageGraphicsContext(bmp, &mut g), 0);
            GdipSetSmoothingMode(g, 4);
            GdipSetPixelOffsetMode(g, 4);
            GdipSetInterpolationMode(g, 6); // high-quality bilinear for covers
            GdipSetTextRenderingHint(g, 3); // grayscale antialiasing with pixel grid fitting
            Self {
                g,
                bmp,
                buf,
                width,
                height,
                scale,
                left: (width as f32 - LOGICAL_W * scale) * 0.5,
                top: (height as f32 - LOGICAL_H * scale) * 0.5,
                fonts: RefCell::new(HashMap::new()),
            }
        }
    }
    // Map paths, glyphs, pen widths and clip bounds in the same space before rasterization.
    fn xy(&self, x: f32, y: f32) -> (f32, f32) {
        (self.left + x * self.scale, self.top + y * self.scale)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let (x, y) = self.xy(x, y);
        (x, y, w * self.scale, h * self.scale)
    }
    fn target(&self, w: i32, h: i32) -> (i32, i32, i32, i32) {
        let ratio = (w as f64 / self.width as f64).min(h as f64 / self.height as f64);
        let dw = (self.width as f64 * ratio).round().max(1.) as i32;
        let dh = (self.height as f64 * ratio).round().max(1.) as i32;
        ((w - dw) / 2, (h - dh) / 2, dw, dh)
    }
    pub fn virtual_point(&self, x: f32, y: f32, w: i32, h: i32) -> (f32, f32) {
        let (dx, dy, dw, dh) = self.target(w.max(1), h.max(1));
        (
            ((x - dx as f32) * self.width as f32 / dw as f32 - self.left) / self.scale,
            ((y - dy as f32) * self.height as f32 / dh as f32 - self.top) / self.scale,
        )
    }
    pub fn show(&self, dc: isize, w: i32, h: i32, fast: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (dx, dy, dw, dh) = self.target(w, h);
        unsafe {
            let hdr = [
                40u32,
                self.width as u32,
                (-self.height) as u32,
                (32 << 16) | 1,
                0,
                0,
                0,
                0,
                0,
                0,
            ];
            if dw < w || dh < h {
                // Only clear the letterbox strips, not the entire destination.
                for (x, y, bw, bh) in [
                    (0, 0, w, dy),
                    (0, dy + dh, w, h - dy - dh),
                    (0, dy, dx, dh),
                    (dx + dw, dy, w - dx - dw, dh),
                ] {
                    if bw > 0 && bh > 0 {
                        PatBlt(dc, x, y, bw, bh, 0x42);
                    }
                }
            }
            // COLORONCOLOR is a 1:1 pixel copy on native-size frames. Only resample when necessary.
            let filtered = !fast && (dw != self.width || dh != self.height);
            let old = SetStretchBltMode(dc, if filtered { 4 } else { 3 });
            let mut origin = [0i32; 2];
            if filtered {
                SetBrushOrgEx(dc, 0, 0, &mut origin);
            }
            StretchDIBits(
                dc,
                dx,
                dy,
                dw,
                dh,
                0,
                0,
                self.width,
                self.height,
                self.buf.as_ptr(),
                hdr.as_ptr(),
                0,
                0x00CC0020,
            );
            if old != 0 {
                SetStretchBltMode(dc, old);
            }
            if filtered {
                SetBrushOrgEx(dc, origin[0], origin[1], null_mut());
            }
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
        let (x, y, w, h) = if x == 0. && y == 0. && w == LOGICAL_W && h == LOGICAL_H {
            (0., 0., self.width as f32, self.height as f32)
        } else {
            self.rect(x, y, w, h)
        };
        unsafe {
            let b = solid(color);
            GdipFillRectangle(self.g, b, x, y, w, h);
            GdipDeleteBrush(b);
        }
    }
    pub fn fade(&self, x: f32, y: f32, w: f32, h: f32, a: u32, b: u32, mode: i32) {
        let (x, y, w, h) = self.rect(x, y, w, h);
        unsafe {
            let mut brush = null_mut();
            GdipCreateLineBrushFromRect(&RectF { x, y, w, h }, a, b, mode, 3, &mut brush);
            GdipFillRectangle(self.g, brush, x, y, w, h);
            GdipDeleteBrush(brush);
        }
    }
    pub fn line(&self, x: f32, y: f32, a: f32, b: f32, width: f32, color: u32) {
        self.segment(x, y, a, b, width, color, false);
    }
    pub fn stroke(&self, x: f32, y: f32, a: f32, b: f32, width: f32, color: u32) {
        self.segment(x, y, a, b, width, color, true);
    }
    fn segment(&self, x: f32, y: f32, a: f32, b: f32, width: f32, color: u32, rounded: bool) {
        let (x, y) = self.xy(x, y);
        let (a, b) = self.xy(a, b);
        unsafe {
            let p = pen(width * self.scale, color);
            if rounded {
                GdipSetPenStartCap(p, 2);
                GdipSetPenEndCap(p, 2);
            }
            GdipDrawLine(self.g, p, x, y, a, b);
            GdipDeletePen(p);
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, width: f32, color: u32) {
        let (x, y) = self.xy(x, y);
        let r = r * self.scale;
        unsafe {
            let p = pen(width * self.scale, color);
            GdipDrawEllipse(self.g, p, x - r, y - r, r * 2., r * 2.);
            GdipDeletePen(p);
        }
    }
    pub fn disc(&self, x: f32, y: f32, r: f32, color: u32) {
        let (x, y) = self.xy(x, y);
        let r = r * self.scale;
        unsafe {
            let b = solid(color);
            GdipFillEllipse(self.g, b, x - r, y - r, r * 2., r * 2.);
            GdipDeleteBrush(b);
        }
    }
    pub fn poly(&self, pts: &[(f32, f32)], color: u32) {
        unsafe {
            let pp = pts
                .iter()
                .map(|&(x, y)| {
                    let (x, y) = self.xy(x, y);
                    Point { x, y }
                })
                .collect::<Vec<_>>();
            let b = solid(color);
            GdipFillPolygon(self.g, b, pp.as_ptr(), pp.len() as _, 0);
            GdipDeleteBrush(b);
        }
    }
    pub fn round(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        let (x, y, w, h) = self.rect(x, y, w, h);
        unsafe {
            let q = rr(x, y, w, h, r * self.scale);
            let b = solid(color);
            GdipFillPath(self.g, b, q);
            GdipDeleteBrush(b);
            GdipDeletePath(q);
        }
    }
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: u32) {
        let (x, y, w, h) = self.rect(x, y, w, h);
        unsafe {
            let q = rr(x, y, w, h, r * self.scale);
            let p = pen(width * self.scale, color);
            GdipDrawPath(self.g, p, q);
            GdipDeletePen(p);
            GdipDeletePath(q);
        }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let (x, y, w, h) = self.rect(x, y, w, h);
        unsafe {
            let q = rr(x, y, w, h, r * self.scale);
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
        let (x, y, w, h) = self.rect(x, y, w, h);
        if w <= 0. || h <= 0. {
            return;
        }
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
        if t.is_empty() || w <= 0. || h <= 0. {
            return;
        }
        let (x, y, w, h) = self.rect(x, y, w, h);
        // Quantize the cache key and the actual font to the same eighth of a device pixel.
        let size_key = (sz * self.scale * 8.).round().max(8.) as i32;
        unsafe {
            let font = *self
                .fonts
                .borrow_mut()
                .entry((size_key, face))
                .or_insert_with(|| {
                    let name = match face {
                        2 => "Segoe MDL2 Assets",
                        3 => "Arial Black",
                        4 => "Segoe UI Semibold",
                        5 => "Segoe UI Light",
                        6 => "Segoe UI Semilight",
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
                        size_key as f32 / 8.,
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
