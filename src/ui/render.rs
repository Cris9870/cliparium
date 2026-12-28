//! Direct2D and DirectWrite, drawing into a bitmap in memory. Software rendering is
//! plenty for a window this small, and keeps the graphics driver out of the process.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::core::{Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::drawers::Rgb;
use super::svg::{self, Segment};

pub static ONEST_REGULAR: &[u8] = include_bytes!("../../fonts/onest-400.ttf");
pub static ONEST_MEDIUM: &[u8] = include_bytes!("../../fonts/onest-500.ttf");
pub static ONEST_BOLD: &[u8] = include_bytes!("../../fonts/onest-700.ttf");
static DM_MONO: &[u8] = include_bytes!("../../fonts/dm-mono-400.ttf");

/// Ascent and descent of each family, as a fraction of the size (from the font files).
const ONEST_METRICS: (f32, f32) = (0.970, 0.305);
const DM_MONO_METRICS: (f32, f32) = (0.992, 0.310);

/// The text styles of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Title,
    Search,
    Item,
    ItemBold,
    Mono,
    Group,
    MonthName,
    /// Visible range and result count.
    Range,
    /// Times, dates and counts.
    Small,
    SmallBold,
    /// Settings window.
    Button,
    Help,
}

const FONTS: [Font; 12] = [
    Font::Title,
    Font::Search,
    Font::Item,
    Font::ItemBold,
    Font::Mono,
    Font::Group,
    Font::MonthName,
    Font::Range,
    Font::Small,
    Font::SmallBold,
    Font::Button,
    Font::Help,
];

impl Font {
    /// Weight, size and line height.
    fn spec(self) -> (i32, f32, f32) {
        match self {
            Font::Title => (700, 21.0, 26.0),
            Font::Search => (500, 17.0, 22.0),
            Font::Item => (400, 14.5, 18.0),
            Font::ItemBold => (700, 14.5, 18.0),
            Font::Mono => (400, 13.0, 18.0),
            Font::Group => (700, 13.0, 18.0),
            Font::MonthName => (500, 14.0, 18.0),
            Font::Range => (400, 12.5, 16.0),
            Font::Small => (400, 12.0, 16.0),
            Font::SmallBold => (700, 12.0, 16.0),
            Font::Button => (500, 14.5, 20.0),
            Font::Help => (400, 13.0, 18.0),
        }
    }

    pub fn line_height(self) -> f32 {
        self.spec().2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }

    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: radius, radiusY: radius }
    }

    pub fn inset(self, by: f32) -> Rect {
        rect(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }
}

pub fn rgba(color: Rgb, alpha: f32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F { r: channel(16), g: channel(8), b: channel(0), a: alpha }
}

const IDENTITY: Matrix3x2 = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };

/// A drawing target kept between frames. Its bitmaps only work with it.
pub struct Renderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory5,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    formats: HashMap<Font, IDWriteTextFormat>,
    icons: RefCell<HashMap<&'static str, ID2D1PathGeometry>>,
}

impl Renderer {
    /// `transparent`: for the icons of menus, which have rounded corners.
    pub fn new(transparent: bool) -> Result<Renderer> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let alpha = if transparent { D2D1_ALPHA_MODE_PREMULTIPLIED } else { D2D1_ALPHA_MODE_IGNORE };
            let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&rgba(0, 1.0), None)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let formats = text_formats(&dwrite)?;
            Ok(Renderer { d2d, dwrite, target, brush, round, formats, icons: RefCell::default() })
        }
    }

    /// Draws a frame of `width` × `height` real pixels on `dc`, starting at (`x`, `y`).
    /// Inside `paint` everything is in logical pixels.
    pub fn draw(
        &self,
        dc: HDC,
        (x, y, width, height): (i32, i32, i32, i32),
        dpi: u32,
        paint: impl FnOnce(&Renderer),
    ) -> Result<()> {
        unsafe {
            self.target.BindDC(dc, &RECT { left: x, top: y, right: x + width, bottom: y + height })?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target.BeginDraw();
            self.target.SetTransform(&IDENTITY);
            paint(self);
            self.target.EndDraw(None, None)
        }
    }

    pub fn clear(&self, color: Option<Rgb>) {
        unsafe { self.target.Clear(Some(&color.map_or(rgba(0, 0.0), |c| rgba(c, 1.0)))) }
    }

    fn brush(&self, color: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color) };
        &self.brush
    }

    pub fn fill(&self, area: Rect, color: D2D1_COLOR_F) {
        unsafe { self.target.FillRectangle(&area.d2d(), self.brush(color)) }
    }

    pub fn fill_rounded(&self, area: Rect, radius: f32, color: D2D1_COLOR_F) {
        unsafe { self.target.FillRoundedRectangle(&area.rounded(radius), self.brush(color)) }
    }

    pub fn stroke_rounded(&self, area: Rect, radius: f32, width: f32, color: D2D1_COLOR_F) {
        unsafe { self.target.DrawRoundedRectangle(&area.rounded(radius), self.brush(color), width, None) }
    }

    pub fn fill_circle(&self, x: f32, y: f32, radius: f32, color: D2D1_COLOR_F) {
        let circle = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        unsafe { self.target.FillEllipse(&circle, self.brush(color)) }
    }

    pub fn stroke_circle(&self, x: f32, y: f32, radius: f32, width: f32, color: D2D1_COLOR_F) {
        let circle = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        unsafe { self.target.DrawEllipse(&circle, self.brush(color), width, None) }
    }

    /// Fills `area` with a gradient along x (or y); stops are position and colour.
    pub fn gradient(&self, area: Rect, vertical: bool, stops: &[(f32, D2D1_COLOR_F)]) {
        let stops: Vec<D2D1_GRADIENT_STOP> =
            stops.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color }).collect();
        let end = if vertical { (area.x, area.y + area.h) } else { (area.x + area.w, area.y) };
        unsafe {
            let brush = self
                .target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|stops| {
                    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: area.x, Y: area.y },
                        endPoint: Vector2 { X: end.0, Y: end.1 },
                    };
                    self.target.CreateLinearGradientBrush(&line, None, &stops)
                });
            if let Ok(brush) = brush {
                self.target.FillRectangle(&area.d2d(), &brush);
            }
        }
    }

    pub fn clipped(&self, area: Rect, paint: impl FnOnce()) {
        unsafe {
            self.target.PushAxisAlignedClip(&area.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            paint();
            self.target.PopAxisAlignedClip();
        }
    }

    // ------------------------------------------------------------ text

    /// Lays text out in at most `lines` lines of `width`, ending in «…» if it does not fit.
    fn layout(&self, text: &str, font: Font, width: f32, lines: u32, align: Align) -> Option<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: utf16.len() as u32 };
        let format = &self.formats[&font];
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, format, width.max(0.0), font.line_height() * lines as f32)
                .ok()?;
            let wrap = if lines > 1 { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP };
            layout.SetWordWrapping(wrap).ok()?;
            let align = match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            layout.SetTextAlignment(align).ok()?;
            if font == Font::Title {
                let _ = layout
                    .cast::<IDWriteTextLayout1>()
                    .and_then(|l| l.SetCharacterSpacing(0.0, -0.02 * font.spec().1, 0.0, all));
            }
            Some(layout)
        }
    }

    /// Draws text vertically centred in `area`, in at most `lines` lines.
    pub fn text(&self, text: &str, font: Font, area: Rect, lines: u32, align: Align, color: D2D1_COLOR_F) {
        let Some(layout) = self.layout(text, font, area.w, lines, align) else { return };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = layout.GetMetrics(&mut metrics);
            let height = metrics.lineCount.clamp(1, lines) as f32 * font.line_height();
            let origin = Vector2 { X: area.x, Y: area.y + ((area.h - height) / 2.0) };
            self.target.DrawTextLayout(
                origin,
                &layout,
                self.brush(color),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    pub fn text_width(&self, text: &str, font: Font) -> f32 {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if let Some(layout) = self.layout(text, font, 10_000.0, 1, Align::Left) {
            let _ = unsafe { layout.GetMetrics(&mut metrics) };
        }
        metrics.width.ceil()
    }

    /// Lines that `text` takes at this width.
    pub fn lines(&self, text: &str, font: Font, width: f32) -> u32 {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if let Some(layout) = self.layout(text, font, width, 100, Align::Left) {
            let _ = unsafe { layout.GetMetrics(&mut metrics) };
        }
        metrics.lineCount.max(1)
    }

    // ------------------------------------------------------------ icons and pictures

    /// An icon drawn on a 20 × 20 grid, at `size` pixels.
    pub fn icon(&self, path: &'static str, x: f32, y: f32, size: f32, color: D2D1_COLOR_F) {
        let mut icons = self.icons.borrow_mut();
        if !icons.contains_key(path) {
            let Ok(geometry) = self.path(path) else { return };
            icons.insert(path, geometry);
        }
        let scale = size / 20.0;
        unsafe {
            self.target.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: x, M32: y });
            self.target.DrawGeometry(&icons[path], self.brush(color), 1.7, &self.round);
            self.target.SetTransform(&IDENTITY);
        }
    }

    fn path(&self, path: &str) -> Result<ID2D1PathGeometry> {
        let point = |x: f32, y: f32| Vector2 { X: x, Y: y };
        unsafe {
            let geometry = self.d2d.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            let mut open = false;
            for segment in svg::parse(path) {
                match segment {
                    Segment::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_HOLLOW);
                        open = true;
                    }
                    Segment::Line(x, y) => sink.AddLine(point(x, y)),
                    Segment::Cubic([a, b, c, d, x, y]) => sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: point(a, b),
                        point2: point(c, d),
                        point3: point(x, y),
                    }),
                    Segment::Arc { radius, large, clockwise, to } => sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: point(to.0, to.1),
                        size: D2D_SIZE_F { width: radius.0, height: radius.1 },
                        rotationAngle: 0.0,
                        sweepDirection: if clockwise {
                            D2D1_SWEEP_DIRECTION_CLOCKWISE
                        } else {
                            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                        },
                        arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    }),
                    Segment::Close => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(geometry)
        }
    }

    /// `pixels` are premultiplied BGRA.
    pub fn bitmap(&self, width: u32, height: u32, pixels: &[u8]) -> Result<ID2D1Bitmap> {
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let data = pixels.as_ptr().cast::<c_void>();
        unsafe { self.target.CreateBitmap(D2D_SIZE_U { width, height }, Some(data), width * 4, &properties) }
    }

    /// Fills `area` with the picture, cropping what does not fit (like CSS `cover`).
    pub fn picture(&self, bitmap: &ID2D1Bitmap, area: Rect, radius: f32) {
        unsafe {
            let size = bitmap.GetSize();
            let scale = (area.w / size.width).max(area.h / size.height);
            let transform = Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: area.x + (area.w - size.width * scale) / 2.0,
                M32: area.y + (area.h - size.height * scale) / 2.0,
            };
            let brush = self.target.CreateBitmapBrush(
                bitmap,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                }),
                Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform }),
            );
            if let Ok(brush) = brush {
                self.target.FillRoundedRectangle(&area.rounded(radius), &brush);
            }
        }
    }
}

/// The fonts come from the program itself; nothing is installed in Windows.
fn text_formats(dwrite: &IDWriteFactory5) -> Result<HashMap<Font, IDWriteTextFormat>> {
    unsafe {
        let loader = dwrite.CreateInMemoryFontFileLoader()?;
        dwrite.RegisterFontFileLoader(&loader)?;
        let builder = dwrite.CreateFontSetBuilder()?;
        for data in [ONEST_REGULAR, ONEST_MEDIUM, ONEST_BOLD, DM_MONO] {
            let file =
                loader.CreateInMemoryFontFileReference(dwrite, data.as_ptr().cast(), data.len() as u32, None)?;
            builder.AddFontFile(&file)?;
        }
        let fonts = dwrite.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;

        let mut formats = HashMap::new();
        for font in FONTS {
            let (weight, size, line) = font.spec();
            let (family, (ascent, descent)) =
                if font == Font::Mono { (w!("DM Mono"), DM_MONO_METRICS) } else { (w!("Onest"), ONEST_METRICS) };
            let format = dwrite.CreateTextFormat(
                family,
                &fonts,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &windows::core::HSTRING::from(crate::lang::text().code),
            )?;
            // The text sits in the middle of its line, like CSS does.
            let baseline = (line - (ascent + descent) * size) / 2.0 + ascent * size;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, baseline)?;
            let ellipsis = dwrite.CreateEllipsisTrimmingSign(&format)?;
            let trimming =
                DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            format.SetTrimming(&trimming, &ellipsis)?;
            formats.insert(font, format);
        }
        Ok(formats)
    }
}

/// A 32-bit picture in memory with a device context to draw on it.
pub struct Surface {
    pub dc: HDC,
    pub bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Result<Surface> {
        let (width, height) = (width.max(1), height.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // rows from top to bottom
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Surface { dc, bitmap, previous, bits: bits.cast(), width, height })
        }
    }

    /// BGRA rows from top to bottom.
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        }
    }

    /// Gives up the device context and keeps the picture, for a menu item.
    pub fn into_bitmap(self) -> HBITMAP {
        let bitmap = self.bitmap;
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
        }
        std::mem::forget(self);
        bitmap
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
