// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/raster.rs
// Amac: Sinirli PDF poligon dolgularini RGB8 piksel tamponuna cizer
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Opaque scanline fill, cubic flattening and static TrueType glyph preview
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::color::{ColorConversionError, PdfRgb8, device_color_to_rgb8};
use crate::config::{
    ANTIALIAS_GRID, CURVE_FLATNESS_PIXELS, HAIRLINE_WIDTH_PIXELS, MAX_CURVE_SUBDIVISION_DEPTH,
    MAX_DECODED_CONTENT_BYTES, MAX_GRAPHICS_NUMBER, MAX_PROJECTED_COORDINATE, MAX_RASTER_EDGES,
    MAX_RASTER_PIXELS, MAX_RASTER_WORK, MAX_VECTOR_SEGMENTS,
};
use crate::content_filter::Budget;
use crate::dash::split_linear_dashes;
use crate::embedded_font::{MappedTrueTypeFont, TrueTypeCodeError, read_indexed_mapped_truetype};
use crate::image_xobject::{ClassicImage, ImageXObjectError, read_indexed_image};
use crate::model::{
    ClassicPathPaint, PdfAffineMatrix, PdfEnvelope, PdfFillRule, PdfObjectReference, PdfPaintMode,
    PdfPathSegment, PdfPoint,
};
use crate::stroke::stroke_polygons;
use crate::text_layout::{
    ClassicTextError, MixedPageError, PagePaint, read_mixed_page, read_text_page_with_fonts,
};
use crate::truetype_composite::{
    TrueTypeCompositeError, read_bounded_truetype_outline, read_truetype_outline,
};
use crate::truetype_face::{TrueTypeFace, TrueTypeFaceError};
use crate::vector_path::{ClassicVectorError, read_classic_vector_page};
use crate::viewport::{
    ClassicViewportError, PdfViewport, ViewportError, read_classic_page_viewport,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterError {
    AllocationLimit,
    AllocationFailed,
    WorkLimit,
    UnsupportedPaintMode,
    UnsupportedStroke,
    RoundSubdivisionLimit,
    DashLimit,
    DashPrecision,
    UnsupportedCurve,
    InvalidImageTransform,
    CurveSubdivisionLimit,
    EdgeLimit,
    InvalidPath,
    Projection(ViewportError),
    Color(ColorConversionError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicRasterError {
    Vector(ClassicVectorError),
    Viewport(ClassicViewportError),
    Raster(RasterError),
    Paint {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: RasterError,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeRasterError {
    InvalidFontSize,
    Outline(TrueTypeCompositeError),
    Raster(RasterError),
}

/// Row-major opaque RGB8 pixels, top-left origin.
#[derive(Debug, PartialEq, Eq)]
pub struct PdfRasterPage {
    pub page: PdfObjectReference,
    width: u32,
    height: u32,
    pixels: Vec<PdfRgb8>,
}

impl PdfRasterPage {
    #[must_use]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    #[must_use]
    pub fn pixels(&self) -> &[PdfRgb8] {
        &self.pixels
    }

    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<PdfRgb8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = u64::from(y) * u64::from(self.width) + u64::from(x);
        self.pixels.get(usize::try_from(index).ok()?).copied()
    }
}

#[derive(Clone, Copy)]
struct Edge {
    start: PdfPoint,
    end: PdfPoint,
}

fn edge(edges: &mut Vec<Edge>, start: PdfPoint, end: PdfPoint) -> Result<(), RasterError> {
    // Horizontal edges do not cross the horizontal sample line.
    if start.y != end.y {
        if edges.len() >= MAX_RASTER_EDGES {
            return Err(RasterError::EdgeLimit);
        }
        edges.push(Edge { start, end });
    }
    Ok(())
}

fn midpoint(a: PdfPoint, b: PdfPoint) -> PdfPoint {
    PdfPoint {
        x: f64::midpoint(a.x, b.x),
        y: f64::midpoint(a.y, b.y),
    }
}

fn distance_to_segment(p: PdfPoint, a: PdfPoint, b: PdfPoint) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length = dx.hypot(dy);
    if length == 0.0 {
        return (p.x - a.x).hypot(p.y - a.y);
    }
    let ux = dx / length;
    let uy = dy / length;
    let along = ((p.x - a.x) * ux + (p.y - a.y) * uy).clamp(0.0, length);
    (p.x - a.x - along * ux).hypot(p.y - a.y - along * uy)
}

// @dev-id TO-PDF-CURVE-001
// Device-space De Casteljau subdivision. Test both controls against the
// finite chord, not its infinite line: collinear reversals and coincident
// endpoints must not be mistaken for a flat zero-length segment.
fn flatten_cubic(
    points: [PdfPoint; 4],
    tolerance: f64,
    depth: u8,
    work: &mut Work,
    emit: &mut impl FnMut(PdfPoint, PdfPoint) -> Result<(), RasterError>,
) -> Result<(), RasterError> {
    work.charge(1)?;
    let [a, b, c, d] = points;
    if distance_to_segment(b, a, d) <= tolerance && distance_to_segment(c, a, d) <= tolerance {
        return emit(a, d);
    }
    if depth >= MAX_CURVE_SUBDIVISION_DEPTH {
        return Err(RasterError::CurveSubdivisionLimit);
    }
    let ab = midpoint(a, b);
    let bc = midpoint(b, c);
    let cd = midpoint(c, d);
    let abc = midpoint(ab, bc);
    let bcd = midpoint(bc, cd);
    let center = midpoint(abc, bcd);
    flatten_cubic([a, ab, abc, center], tolerance, depth + 1, work, emit)?;
    flatten_cubic([center, bcd, cd, d], tolerance, depth + 1, work, emit)
}

fn polygon_edges(
    segments: &[PdfPathSegment],
    matrix: PdfAffineMatrix,
    viewport: &PdfViewport,
    work: &mut Work,
) -> Result<Vec<Edge>, RasterError> {
    let mut edges = Vec::new();
    let mut current = None;
    let mut start = None;
    let project = |point| {
        viewport
            .project_user_point(matrix, point)
            .map_err(RasterError::Projection)
    };
    for segment in segments {
        match *segment {
            PdfPathSegment::Move(point) => {
                if let (Some(last), Some(first)) = (current, start) {
                    edge(&mut edges, last, first)?;
                }
                let point = project(point)?;
                current = Some(point);
                start = Some(point);
            }
            PdfPathSegment::Line(point) => {
                let last = current.ok_or(RasterError::InvalidPath)?;
                let point = project(point)?;
                edge(&mut edges, last, point)?;
                current = Some(point);
            }
            PdfPathSegment::Close => {
                let first = start.ok_or(RasterError::InvalidPath)?;
                edge(&mut edges, current.ok_or(RasterError::InvalidPath)?, first)?;
                current = Some(first);
            }
            PdfPathSegment::Cubic {
                control1,
                control2,
                end,
            } => {
                let last = current.ok_or(RasterError::InvalidPath)?;
                let end = project(end)?;
                flatten_cubic(
                    [last, project(control1)?, project(control2)?, end],
                    CURVE_FLATNESS_PIXELS,
                    0,
                    work,
                    &mut |a, b| edge(&mut edges, a, b),
                )?;
                current = Some(end);
            }
        }
    }
    // PDF fill implicitly closes each open subpath.
    if let (Some(last), Some(first)) = (current, start) {
        edge(&mut edges, last, first)?;
    }
    Ok(edges)
}

struct Work(u64);

impl Work {
    fn charge(&mut self, amount: u64) -> Result<(), RasterError> {
        self.0 = self.0.checked_sub(amount).ok_or(RasterError::WorkLimit)?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Crossing {
    x: f64,
    winding: i32,
}

// @dev-id TO-PDF-RASTER-001
// Pixel centers are sampled at n + 0.5, with half-open intervals.
// Clamp before converting to an integer; never cast untrusted coordinates.
fn sample_boundary(value: f64, limit: u32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = (value - 0.5).ceil().clamp(0.0, f64::from(limit)) as u32;
    index
}

fn fill_span(
    row: &mut [PdfRgb8],
    left: f64,
    right: f64,
    visible_width: u32,
    color: PdfRgb8,
    work: &mut Work,
) -> Result<(), RasterError> {
    let start = sample_boundary(left, visible_width);
    let end = sample_boundary(right, visible_width);
    if end > start {
        work.charge(u64::from(end - start))?;
        let start = usize::try_from(start).map_err(|_| RasterError::AllocationLimit)?;
        let end = usize::try_from(end).map_err(|_| RasterError::AllocationLimit)?;
        row[start..end].fill(color);
    }
    Ok(())
}

fn fill_edges(
    page: &mut PdfRasterPage,
    viewport: &PdfViewport,
    edges: &[Edge],
    rule: PdfFillRule,
    color: PdfRgb8,
    work: &mut Work,
) -> Result<(), RasterError> {
    if edges.is_empty() {
        return Ok(());
    }
    let (visible_width, visible_height) = viewport.continuous_dimensions();
    let visible_width = sample_boundary(visible_width, page.width);
    let visible_height = sample_boundary(visible_height, page.height);
    let min_y = edges
        .iter()
        .map(|edge| edge.start.y.min(edge.end.y))
        .fold(f64::INFINITY, f64::min);
    let max_y = edges
        .iter()
        .map(|edge| edge.start.y.max(edge.end.y))
        .fold(f64::NEG_INFINITY, f64::max);
    let first_row = sample_boundary(min_y, visible_height);
    let last_row = sample_boundary(max_y, visible_height);
    let edge_count = u64::try_from(edges.len()).map_err(|_| RasterError::WorkLimit)?;
    // Charge full edge traversal and a conservative sorting-work proxy per row
    // before scanning; separately charge each written pixel.
    let per_row = edge_count
        .checked_mul(u64::from(edge_count.ilog2()) + 4)
        .ok_or(RasterError::WorkLimit)?;
    work.charge(
        per_row
            .checked_mul(u64::from(last_row - first_row))
            .ok_or(RasterError::WorkLimit)?,
    )?;
    let width = usize::try_from(page.width).map_err(|_| RasterError::AllocationLimit)?;
    let mut crossings = Vec::with_capacity(edges.len());
    for y in first_row..last_row {
        crossings.clear();
        let sample_y = f64::from(y) + 0.5;
        for edge in edges {
            let (a, b) = (edge.start, edge.end);
            if sample_y >= a.y.min(b.y) && sample_y < a.y.max(b.y) {
                let t = (sample_y - a.y) / (b.y - a.y);
                crossings.push(Crossing {
                    x: a.x + (b.x - a.x) * t,
                    winding: if b.y > a.y { 1 } else { -1 },
                });
            }
        }
        crossings.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
        let offset = usize::try_from(y).map_err(|_| RasterError::AllocationLimit)? * width;
        let row = &mut page.pixels[offset..offset + width];
        let mut winding = 0i32;
        let mut left = 0.0;
        for crossing in &crossings {
            let inside = match rule {
                PdfFillRule::NonZero => winding != 0,
                PdfFillRule::EvenOdd => winding.rem_euclid(2) != 0,
            };
            if inside {
                fill_span(row, left, crossing.x, visible_width, color, work)?;
            }
            winding += crossing.winding;
            left = crossing.x;
        }
    }
    Ok(())
}

// @dev-id TO-PDF-STROKE-003
// Round cap/join strokes are the union of radius-offset centerline
// segments. Subdivide in user space to preserve anisotropic CTMs;
// use a conservative device scale to bound centerline error.
fn curved_stroke_segments(
    paint: &ClassicPathPaint,
    viewport: &PdfViewport,
    device_scale: f64,
    work: &mut Work,
) -> Result<Vec<PdfPathSegment>, RasterError> {
    if paint.state.line_cap != 1
        || paint.state.line_join != 1
        || paint.state.line_width <= 0.0
        || !paint.state.dash_pattern.is_empty()
        || !device_scale.is_finite()
        || device_scale <= 0.0
    {
        return Err(RasterError::UnsupportedCurve);
    }
    // Split the existing tolerance between centerline and disk outline
    // approximation. Round disk uses the remaining half for curved strokes.
    let tolerance = (CURVE_FLATNESS_PIXELS / 2.0) / device_scale;
    let mut output = Vec::new();
    let mut current = None;
    let mut start = None;
    let mut push = |segment| {
        if output.len() >= MAX_VECTOR_SEGMENTS {
            return Err(RasterError::EdgeLimit);
        }
        output.push(segment);
        Ok(())
    };
    for segment in &paint.segments {
        match *segment {
            PdfPathSegment::Move(point) => {
                current = Some(point);
                start = Some(point);
                push(*segment)?;
            }
            PdfPathSegment::Line(point) => {
                current = Some(point);
                push(*segment)?;
            }
            PdfPathSegment::Close => {
                current = start;
                push(*segment)?;
            }
            PdfPathSegment::Cubic {
                control1,
                control2,
                end,
            } => {
                let last = current.ok_or(RasterError::InvalidPath)?;
                for point in [last, control1, control2, end] {
                    viewport
                        .project_user_point(paint.state.matrix, point)
                        .map_err(RasterError::Projection)?;
                }
                flatten_cubic(
                    [last, control1, control2, end],
                    tolerance,
                    0,
                    work,
                    &mut |a, b| {
                        if a == b {
                            return Err(RasterError::UnsupportedCurve);
                        }
                        push(PdfPathSegment::Line(b))
                    },
                )?;
                current = Some(end);
            }
        }
    }
    Ok(output)
}

// @dev-id TO-PDF-HAIRLINE-001
// Width zero is a device hairline, not an empty user-space outline.
// Dash distances (if present) have already been resolved in user space.
fn project_linear_segments(
    segments: &[PdfPathSegment],
    viewport: &PdfViewport,
    paint: &ClassicPathPaint,
    work: &mut Work,
) -> Result<Vec<PdfPathSegment>, RasterError> {
    work.charge(u64::try_from(segments.len()).map_err(|_| RasterError::WorkLimit)?)?;
    let mut projected = Vec::new();
    projected
        .try_reserve_exact(segments.len())
        .map_err(|_| RasterError::AllocationFailed)?;
    let project = |point| {
        viewport
            .project_user_point(paint.state.matrix, point)
            .map_err(RasterError::Projection)
    };
    for segment in segments {
        projected.push(match *segment {
            PdfPathSegment::Move(point) => PdfPathSegment::Move(project(point)?),
            PdfPathSegment::Line(point) => PdfPathSegment::Line(project(point)?),
            PdfPathSegment::Close => PdfPathSegment::Close,
            PdfPathSegment::Cubic { .. } => return Err(RasterError::UnsupportedCurve),
        });
    }
    Ok(projected)
}

fn render_paint(
    page: &mut PdfRasterPage,
    viewport: &PdfViewport,
    paint: &ClassicPathPaint,
    allow_strokes: bool,
    sample_grid: u32,
    work: &mut Work,
) -> Result<(), RasterError> {
    if !allow_strokes && !matches!(paint.mode, PdfPaintMode::Fill(_)) {
        return Err(RasterError::UnsupportedPaintMode);
    }
    work.charge(u64::try_from(paint.segments.len()).map_err(|_| RasterError::WorkLimit)?)?;
    if let PdfPaintMode::Fill(rule) | PdfPaintMode::FillStroke(rule) = paint.mode {
        let color = device_color_to_rgb8(paint.state.fill).map_err(RasterError::Color)?;
        let edges = polygon_edges(&paint.segments, paint.state.matrix, viewport, work)?;
        fill_edges(page, viewport, &edges, rule, color, work)?;
    }
    if matches!(
        paint.mode,
        PdfPaintMode::Stroke | PdfPaintMode::FillStroke(_)
    ) {
        let color = device_color_to_rgb8(paint.state.stroke).map_err(RasterError::Color)?;
        let mut edges = Vec::new();
        let device_scale = viewport.linear_scale_bound(paint.state.matrix);
        let generated;
        let has_curve = paint
            .segments
            .iter()
            .any(|segment| matches!(segment, PdfPathSegment::Cubic { .. }));
        let segments = if has_curve {
            generated = curved_stroke_segments(paint, viewport, device_scale, work)?;
            generated.as_slice()
        } else if paint.state.dash_pattern.is_empty() {
            paint.segments.as_slice()
        } else {
            generated = split_linear_dashes(paint, |amount| work.charge(amount))?;
            generated.as_slice()
        };
        let hairline = paint.state.line_width == 0.0;
        let hairline_segments;
        let hairline_state;
        let (state, segments, outline_scale) = if hairline {
            hairline_segments = project_linear_segments(segments, viewport, paint, work)?;
            hairline_state = crate::model::ClassicGraphicsState {
                line_width: HAIRLINE_WIDTH_PIXELS * f64::from(sample_grid),
                ..paint.state.clone()
            };
            (&hairline_state, hairline_segments.as_slice(), 1.0)
        } else {
            let outline_scale = if has_curve {
                device_scale * 2.0
            } else {
                device_scale
            };
            (&paint.state, segments, outline_scale)
        };
        stroke_polygons(state, segments, outline_scale, |polygon| {
            work.charge(u64::try_from(polygon.len()).map_err(|_| RasterError::WorkLimit)?)?;
            let project = |point: PdfPoint| {
                if hairline {
                    if ![point.x, point.y]
                        .into_iter()
                        .all(|value| value.is_finite() && value.abs() <= MAX_PROJECTED_COORDINATE)
                    {
                        return Err(RasterError::Projection(ViewportError::CoordinateLimit));
                    }
                    Ok(point)
                } else {
                    viewport
                        .project_user_point(paint.state.matrix, point)
                        .map_err(RasterError::Projection)
                }
            };
            let (first, rest) = polygon.split_first().ok_or(RasterError::InvalidPath)?;
            let first = project(*first)?;
            let mut previous = first;
            for point in rest {
                let next = project(*point)?;
                edge(&mut edges, previous, next)?;
                previous = next;
            }
            edge(&mut edges, previous, first)
        })?;
        fill_edges(page, viewport, &edges, PdfFillRule::NonZero, color, work)?;
    }
    Ok(())
}

/// Rasterizes the strict path-fill subset onto an opaque white background.
/// Cubics are flattened in device space. No antialiasing, strokes, arbitrary clipping, text,
/// images or transparency. Unsupported paints fail; no partial page returns.
///
/// # Errors
/// Returns vector/viewport errors, allocation/work-limit errors or the
/// source paint location for unsupported or invalid geometry/colors.
pub fn rasterize_classic_fill_page(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfRasterPage, ClassicRasterError> {
    rasterize(envelope, page_index, dpi, zoom, false, 1)
}

/// Rasterizes path fills and straight-line strokes with butt/round/square
/// caps and miter/round/bevel joins. Positive dash arrays on linear paths
/// and solid cubic strokes with round caps and joins are supported.
/// Linear hairlines use a nominal one-device-pixel outline.
/// Unsupported styles fail without returning
/// a partial page. Uses the same raster pipeline as the fill-only API.
///
/// # Errors
/// Returns the source paint error for unsupported or excessive geometry.
pub fn rasterize_classic_path_page(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfRasterPage, ClassicRasterError> {
    rasterize(envelope, page_index, dpi, zoom, true, 1)
}

/// Renders the same supported path subset using four samples per output pixel.
/// Paint order is resolved at sample resolution before RGB8 box averaging.
/// The existing raster pixel limit includes the complete sample buffer.
///
/// # Errors
/// Returns the same path errors as the standard rasterizer, or a viewport,
/// allocation or work limit when the higher resolution is too expensive.
pub fn rasterize_classic_antialiased_page(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfRasterPage, ClassicRasterError> {
    rasterize(envelope, page_index, dpi, zoom, true, ANTIALIAS_GRID)
}

// @dev-id TO-PDF-AA-001
// In-place 2x2 box resolve: every output index precedes all unread blocks.
// The source contains the whole padded grid, including white crop padding.
fn resolve_samples(
    page: &mut PdfRasterPage,
    width: u32,
    height: u32,
    work: &mut Work,
) -> Result<(), RasterError> {
    let count = u64::from(width) * u64::from(height);
    work.charge(count * 5)?;
    let stride = usize::try_from(page.width).map_err(|_| RasterError::AllocationLimit)?;
    let width_usize = usize::try_from(width).map_err(|_| RasterError::AllocationLimit)?;
    let height_usize = usize::try_from(height).map_err(|_| RasterError::AllocationLimit)?;
    for y in 0..height_usize {
        for x in 0..width_usize {
            let i = 2 * y * stride + 2 * x;
            let samples = [
                page.pixels[i],
                page.pixels[i + 1],
                page.pixels[i + stride],
                page.pixels[i + stride + 1],
            ];
            let mut red = 0u16;
            let mut green = 0u16;
            let mut blue = 0u16;
            for sample in samples {
                red += u16::from(sample.red);
                green += u16::from(sample.green);
                blue += u16::from(sample.blue);
            }
            let average =
                |sum: u16| u8::try_from((sum + 2) / 4).map_err(|_| RasterError::InvalidPath);
            page.pixels[y * width_usize + x] = PdfRgb8 {
                red: average(red)?,
                green: average(green)?,
                blue: average(blue)?,
            };
        }
    }
    page.pixels.truncate(width_usize * height_usize);
    page.width = width;
    page.height = height;
    Ok(())
}

fn rasterize(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
    allow_strokes: bool,
    sample_grid: u32,
) -> Result<PdfRasterPage, ClassicRasterError> {
    let viewport = read_classic_page_viewport(envelope, page_index, dpi, zoom)
        .map_err(ClassicRasterError::Viewport)?;
    let (output_width, output_height) = viewport.pixel_dimensions();
    let viewport = if sample_grid == 1 {
        viewport
    } else {
        viewport
            .supersampled(sample_grid)
            .map_err(|error| ClassicRasterError::Viewport(ClassicViewportError::Viewport(error)))?
    };
    // Check the sample budget before reading page content.
    let (width, height) = viewport.pixel_dimensions();
    if u64::from(width) * u64::from(height) > MAX_RASTER_PIXELS {
        return Err(ClassicRasterError::Raster(RasterError::AllocationLimit));
    }
    let vector =
        read_classic_vector_page(envelope, page_index).map_err(ClassicRasterError::Vector)?;
    let mut work = Work(MAX_RASTER_WORK);
    let mut page =
        white_page(vector.page, &viewport, &mut work).map_err(ClassicRasterError::Raster)?;
    for paint in &vector.paints {
        render_paint(
            &mut page,
            &viewport,
            paint,
            allow_strokes,
            sample_grid,
            &mut work,
        )
        .map_err(|error| ClassicRasterError::Paint {
            stream: paint.stream,
            byte_offset: paint.byte_offset,
            error,
        })?;
    }
    if sample_grid == ANTIALIAS_GRID {
        resolve_samples(&mut page, output_width, output_height, &mut work)
            .map_err(ClassicRasterError::Raster)?;
    }
    Ok(page)
}

fn white_page(
    reference: PdfObjectReference,
    viewport: &PdfViewport,
    work: &mut Work,
) -> Result<PdfRasterPage, RasterError> {
    let (width, height) = viewport.pixel_dimensions();
    let count = u64::from(width) * u64::from(height);
    if count > MAX_RASTER_PIXELS {
        return Err(RasterError::AllocationLimit);
    }
    work.charge(count)?;
    let count = usize::try_from(count).map_err(|_| RasterError::AllocationLimit)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(count)
        .map_err(|_| RasterError::AllocationFailed)?;
    pixels.resize(
        count,
        PdfRgb8 {
            red: 255,
            green: 255,
            blue: 255,
        },
    );
    Ok(PdfRasterPage {
        page: reference,
        width,
        height,
        pixels,
    })
}

// @dev-id TO-PDF-TTF-RASTER-001
// @purpose Paint a validated static glyph using the existing PDF scanline core.
// @reason Keep cubic, clipping, antialias and resource policies in one renderer.
// @contract Font origin is in default user space; no hinting or text advance.
/// Render one unhinted TrueType glyph in black on a white viewport canvas.
/// The baseline origin is supplied in default PDF user coordinates; font size
/// is in the same units per em. The viewport applies rotation, DPI and zoom.
/// Uses nonzero winding and the existing 2x2 antialiasing sample budget.
/// Raw outline coordinates are used without side-bearing or phantom-point
/// adjustments. Empty glyphs produce a white canvas. No PDF font resolution,
/// text shaping, hint execution, transparent compositing or page text painting.
///
/// # Errors
/// Rejects invalid size/origin, malformed outlines, excessive sample
/// allocation, coordinate projection, edge or work limits.
pub fn rasterize_truetype_glyph(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
    viewport: &PdfViewport,
    font_size: f64,
    origin: PdfPoint,
) -> Result<PdfRasterPage, TrueTypeRasterError> {
    let scale = font_size / f64::from(face.head().units_per_em);
    if !font_size.is_finite() || font_size > MAX_GRAPHICS_NUMBER || scale <= 0.0 {
        return Err(TrueTypeRasterError::InvalidFontSize);
    }
    let matrix = PdfAffineMatrix([scale, 0.0, 0.0, scale, origin.x, origin.y]);
    // Validate placement even for an empty outline.
    viewport
        .project_user_point(matrix, PdfPoint { x: 0.0, y: 0.0 })
        .map_err(|error| TrueTypeRasterError::Raster(RasterError::Projection(error)))?;
    let (width, height) = viewport.pixel_dimensions();
    let sampled = viewport
        .supersampled(ANTIALIAS_GRID)
        .map_err(|error| TrueTypeRasterError::Raster(RasterError::Projection(error)))?;
    let (sample_width, sample_height) = sampled.pixel_dimensions();
    if u64::from(sample_width) * u64::from(sample_height) > MAX_RASTER_PIXELS {
        return Err(TrueTypeRasterError::Raster(RasterError::AllocationLimit));
    }
    let segments = read_truetype_outline(face, glyph_id).map_err(TrueTypeRasterError::Outline)?;
    let mut work = Work(MAX_RASTER_WORK);
    let segment_count = u64::try_from(segments.len())
        .map_err(|_| TrueTypeRasterError::Raster(RasterError::WorkLimit))?;
    work.charge(segment_count)
        .map_err(TrueTypeRasterError::Raster)?;
    let edges = polygon_edges(&segments, matrix, &sampled, &mut work)
        .map_err(TrueTypeRasterError::Raster)?;
    let mut page =
        white_page(viewport.page(), &sampled, &mut work).map_err(TrueTypeRasterError::Raster)?;
    fill_edges(
        &mut page,
        &sampled,
        &edges,
        PdfFillRule::NonZero,
        PdfRgb8 {
            red: 0,
            green: 0,
            blue: 0,
        },
        &mut work,
    )
    .map_err(TrueTypeRasterError::Raster)?;
    resolve_samples(&mut page, width, height, &mut work).map_err(TrueTypeRasterError::Raster)?;
    Ok(page)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextGlyphRasterError {
    Font(TrueTypeCodeError),
    UnsupportedRenderMode,
    UnmappedCode(u8),
    Outline(TrueTypeCompositeError),
    Raster(RasterError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImagePaintError {
    Resource(ImageXObjectError),
    Raster(RasterError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicTextRasterError {
    Layout(ClassicTextError),
    Vector(ClassicVectorError),
    Paint {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: RasterError,
    },
    Image {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: ImagePaintError,
    },
    Face(TrueTypeFaceError),
    Viewport(ClassicViewportError),
    Raster(RasterError),
    Glyph {
        glyph_index: usize,
        stream: PdfObjectReference,
        byte_offset: usize,
        error: TextGlyphRasterError,
    },
}

// @dev-id TO-PDF-TEXT-RASTER-001
// @purpose Paint positioned text in source order into one shared sample buffer.
// @reason Preserve PDF advances, affine transforms, colors and overlap.
// @contract Fill and invisible text only; reject unsupported paints atomically.
/// Render the supported text-only classic page subset with embedded
/// nonsymbolic TrueType fonts. Fill text uses the full positioned em
/// matrix and nonzero winding. Invisible text advances but is not painted.
/// PDF widths remain authoritative. Font programs and face contexts are
/// loaded once per visible binding; all glyph expansion and raster work
/// shares one page budget. No stroke text, mixed path painting, clipping
/// modes, system font fallback, hints, or transparency.
///
/// # Errors
/// Returns layout, viewport, resource, unsupported mode, missing glyph,
/// invalid geometry, allocation or work errors without a partial bitmap.
pub fn rasterize_classic_text_page(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfRasterPage, ClassicTextRasterError> {
    rasterize_text_profile(envelope, page_index, dpi, zoom, false)
}

/// Render interleaved vector paths, embedded TrueType fill text and opaque
/// image XObjects in source order using one antialiased sample canvas.
/// Images use nearest-neighbor sampling through the full affine CTM.
/// The strict resource profiles still apply. Stroke text, arbitrary
/// clipping, Form XObjects and unsupported image features are rejected.
///
/// # Errors
/// Returns text, vector, viewport, font, paint or shared resource errors.
/// No partial raster is returned.
pub fn rasterize_classic_mixed_page(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfRasterPage, ClassicTextRasterError> {
    rasterize_text_profile(envelope, page_index, dpi, zoom, true)
}

fn rasterize_text_profile(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
    mixed: bool,
) -> Result<PdfRasterPage, ClassicTextRasterError> {
    let viewport = read_classic_page_viewport(envelope, page_index, dpi, zoom)
        .map_err(ClassicTextRasterError::Viewport)?;
    let (width, height) = viewport.pixel_dimensions();
    let sampled = viewport
        .supersampled(ANTIALIAS_GRID)
        .map_err(|error| ClassicTextRasterError::Viewport(ClassicViewportError::Viewport(error)))?;
    let (sw, sh) = sampled.pixel_dimensions();
    if u64::from(sw) * u64::from(sh) > MAX_RASTER_PIXELS {
        return Err(ClassicTextRasterError::Raster(RasterError::AllocationLimit));
    }
    let (layout, fonts, index, paths, images, order) = if mixed {
        let page = read_mixed_page(envelope, page_index).map_err(|error| match error {
            MixedPageError::Text(error) => ClassicTextRasterError::Layout(error),
            MixedPageError::Vector(error) => ClassicTextRasterError::Vector(error),
            MixedPageError::Image {
                stream,
                byte_offset,
                error,
            } => ClassicTextRasterError::Image {
                stream,
                byte_offset,
                error: ImagePaintError::Resource(error),
            },
        })?;
        (
            page.layout,
            page.fonts,
            page.index,
            page.paths,
            page.images,
            page.order,
        )
    } else {
        let (layout, fonts, index) = read_text_page_with_fonts(envelope, page_index)
            .map_err(ClassicTextRasterError::Layout)?;
        (layout, fonts, index, Vec::new(), Vec::new(), Vec::new())
    };
    let mut programs: Vec<Option<MappedTrueTypeFont<'_>>> =
        (0..fonts.fonts.len()).map(|_| None).collect();
    let mut budget = Budget::new();
    let mut remaining = MAX_DECODED_CONTENT_BYTES;
    let mut work = Work(MAX_RASTER_WORK);
    for (glyph_index, glyph) in layout.glyphs.iter().enumerate() {
        let wrap = |error| ClassicTextRasterError::Glyph {
            glyph_index,
            stream: glyph.stream,
            byte_offset: glyph.byte_offset,
            error,
        };
        if glyph.render_mode == 3 {
            continue;
        }
        if glyph.render_mode != 0 {
            return Err(wrap(TextGlyphRasterError::UnsupportedRenderMode));
        }
        let slot = &mut programs[glyph.font_index];
        if slot.is_none() {
            let font =
                read_indexed_mapped_truetype(&fonts.fonts[glyph.font_index], &index, &mut budget)
                    .map_err(|error| wrap(TextGlyphRasterError::Font(error)))?;
            let size = font.program.bytes().len();
            remaining = remaining
                .checked_sub(size)
                .ok_or_else(|| wrap(TextGlyphRasterError::Raster(RasterError::AllocationLimit)))?;
            *slot = Some(font);
        }
    }
    let faces = programs
        .iter()
        .map(|program| program.as_ref().map(|font| font.program.face()).transpose())
        .collect::<Result<Vec<_>, _>>()
        .map_err(ClassicTextRasterError::Face)?;
    let mut page =
        white_page(layout.page, &sampled, &mut work).map_err(ClassicTextRasterError::Raster)?;
    let mut image_cache: Vec<ClassicImage<'_>> = Vec::new();
    let text_only_count = if mixed { 0 } else { layout.glyphs.len() };
    for event in order
        .into_iter()
        .chain((0..text_only_count).map(PagePaint::Glyph))
    {
        let glyph_index = match event {
            PagePaint::Path(index) => {
                let paint = &paths[index];
                render_paint(&mut page, &sampled, paint, true, ANTIALIAS_GRID, &mut work).map_err(
                    |error| ClassicTextRasterError::Paint {
                        stream: paint.stream,
                        byte_offset: paint.byte_offset,
                        error,
                    },
                )?;
                continue;
            }
            PagePaint::Image(image_index) => {
                let placement = images[image_index];
                let wrap = |error| ClassicTextRasterError::Image {
                    stream: placement.stream,
                    byte_offset: placement.byte_offset,
                    error,
                };
                let cache_index = if let Some(found) = image_cache
                    .iter()
                    .position(|image| image.reference == placement.reference)
                {
                    found
                } else {
                    let image = read_indexed_image(&index, placement.reference, &mut budget)
                        .map_err(|error| wrap(ImagePaintError::Resource(error)))?;
                    remaining = remaining
                        .checked_sub(image.samples().len())
                        .ok_or_else(|| {
                            wrap(ImagePaintError::Raster(RasterError::AllocationLimit))
                        })?;
                    image_cache.try_reserve(1).map_err(|_| {
                        wrap(ImagePaintError::Raster(RasterError::AllocationFailed))
                    })?;
                    image_cache.push(image);
                    image_cache.len() - 1
                };
                render_image(
                    &mut page,
                    &sampled,
                    &image_cache[cache_index],
                    placement.matrix,
                    &mut work,
                )
                .map_err(|error| wrap(ImagePaintError::Raster(error)))?;
                continue;
            }
            PagePaint::Glyph(index) => index,
        };
        let glyph = &layout.glyphs[glyph_index];
        if glyph.render_mode == 3 {
            continue;
        }
        let wrap = |error| ClassicTextRasterError::Glyph {
            glyph_index,
            stream: glyph.stream,
            byte_offset: glyph.byte_offset,
            error,
        };
        let id = programs[glyph.font_index]
            .as_ref()
            .and_then(|font| font.glyph_id(glyph.code))
            .ok_or_else(|| wrap(TextGlyphRasterError::UnmappedCode(glyph.code)))?;
        let face = faces[glyph.font_index]
            .as_ref()
            .ok_or_else(|| wrap(TextGlyphRasterError::Raster(RasterError::InvalidPath)))?;
        let mut matrix = glyph.matrix;
        let units = f64::from(face.head().units_per_em);
        for value in &mut matrix.0[..4] {
            *value /= units;
        }
        let raster_error = |error| wrap(TextGlyphRasterError::Raster(error));
        sampled
            .project_user_point(matrix, PdfPoint { x: 0.0, y: 0.0 })
            .map_err(|error| raster_error(RasterError::Projection(error)))?;
        let (segments, cost) =
            read_bounded_truetype_outline(face, id, usize::try_from(work.0).unwrap_or(usize::MAX))
                .map_err(|error| wrap(TextGlyphRasterError::Outline(error)))?;
        work.charge(u64::try_from(cost).map_err(|_| raster_error(RasterError::WorkLimit))?)
            .map_err(raster_error)?;
        let edges = polygon_edges(&segments, matrix, &sampled, &mut work).map_err(raster_error)?;
        let color = device_color_to_rgb8(glyph.fill)
            .map_err(|error| raster_error(RasterError::Color(error)))?;
        fill_edges(
            &mut page,
            &sampled,
            &edges,
            PdfFillRule::NonZero,
            color,
            &mut work,
        )
        .map_err(raster_error)?;
    }
    resolve_samples(&mut page, width, height, &mut work).map_err(ClassicTextRasterError::Raster)?;
    Ok(page)
}

// @dev-id TO-PDF-IMAGE-RASTER-001
// @purpose Inverse-map device sample centers into the image unit square.
// @reason Correct rotation, reflection, shear and scaling without gaps.
// @contract Top-down source rows, half-open image bounds, opaque samples.
fn render_image(
    page: &mut PdfRasterPage,
    viewport: &PdfViewport,
    image: &ClassicImage<'_>,
    matrix: PdfAffineMatrix,
    work: &mut Work,
) -> Result<(), RasterError> {
    work.charge(1)?;
    let project = |x, y| {
        viewport
            .project_user_point(matrix, PdfPoint { x, y })
            .map_err(RasterError::Projection)
    };
    let origin = project(0.0, 1.0)?;
    let right = project(1.0, 1.0)?;
    let bottom = project(0.0, 0.0)?;
    let opposite = project(1.0, 0.0)?;
    let a = right.x - origin.x;
    let b = right.y - origin.y;
    let c = bottom.x - origin.x;
    let d = bottom.y - origin.y;
    let determinant = a * d - b * c;
    let norm = a.hypot(b) * c.hypot(d);
    // Reject collapsed or numerically singular transforms, not a guessed
    // bounding-box fill. The relative tolerance is independent of DPI.
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON * norm * 8.0 {
        return Err(RasterError::InvalidImageTransform);
    }
    let (cw, ch) = viewport.continuous_dimensions();
    let vw = sample_boundary(cw, page.width);
    let vh = sample_boundary(ch, page.height);
    let corners = [origin, right, bottom, opposite];
    let min_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    // Include centers on either bounding-box boundary; the inverse
    // half-open test decides which edge belongs to the image.
    let first_x = sample_boundary(min_x, vw);
    let last_x = sample_boundary(max_x, vw).saturating_add(1).min(vw);
    let first_y = sample_boundary(min_y, vh);
    let last_y = sample_boundary(max_y, vh).saturating_add(1).min(vh);
    let area = u64::from(last_x - first_x) * u64::from(last_y - first_y);
    work.charge(area * 8)?;
    let (width, height) = image.dimensions();
    let stride = usize::try_from(page.width).map_err(|_| RasterError::AllocationLimit)?;
    for y in first_y..last_y {
        let dy = f64::from(y) + 0.5 - origin.y;
        let row = usize::try_from(y).map_err(|_| RasterError::AllocationLimit)? * stride;
        for x in first_x..last_x {
            let dx = f64::from(x) + 0.5 - origin.x;
            let u = (d * dx - c * dy) / determinant;
            let v = (a * dy - b * dx) / determinant;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            // u and v were checked finite and in [0,1). Clamp the
            // rounded product at the last source sample.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sx = ((u * f64::from(width)) as u32).min(width - 1);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sy = ((v * f64::from(height)) as u32).min(height - 1);
            let color = image.pixel(sx, sy).ok_or(RasterError::InvalidPath)?;
            let column = usize::try_from(x).map_err(|_| RasterError::AllocationLimit)?;
            page.pixels[row + column] = color;
        }
    }
    Ok(())
}
