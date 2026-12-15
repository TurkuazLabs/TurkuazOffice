// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_composite.rs
// Amac: Bilesik TrueType gliflerini sinirli vektor yollarina cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Bounded outline expansion and unhinted horizontal metric inheritance
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_GRAPHICS_NUMBER, MAX_TTF_COMPONENT_DEPTH, MAX_TTF_COMPONENT_VISITS, MAX_TTF_GLYPH_BYTES,
    MAX_TTF_GLYPH_INSTRUCTIONS, MAX_TTF_OUTLINE_POINTS, MAX_TTF_OUTLINE_SEGMENTS,
    MAX_TTF_OUTLINE_WORK,
};
use crate::model::{PdfPathSegment, PdfPoint};
use crate::truetype_face::{TrueTypeFace, TrueTypeFaceError};
use crate::truetype_glyph::{TrueTypeGlyphError, parse_truetype_simple_glyph};
use crate::truetype_metrics::{
    TrueTypeHorizontalMetric, TrueTypeMetricsError, read_truetype_horizontal_metrics,
};
use crate::truetype_outline::build_truetype_simple_outline;

const WORD_ARGS: u16 = 0x0001;
const XY_ARGS: u16 = 0x0002;
const ROUND_GRID: u16 = 0x0004;
const SCALE: u16 = 0x0008;
const MORE: u16 = 0x0020;
const XY_SCALE: u16 = 0x0040;
const MATRIX: u16 = 0x0080;
const INSTRUCTIONS: u16 = 0x0100;
const USE_METRICS: u16 = 0x0200;
const OVERLAP: u16 = 0x0400;
const SCALED_OFFSET: u16 = 0x0800;
const UNSCALED_OFFSET: u16 = 0x1000;
const KNOWN: u16 = WORD_ARGS
    | XY_ARGS
    | ROUND_GRID
    | SCALE
    | MORE
    | XY_SCALE
    | MATRIX
    | INSTRUCTIONS
    | USE_METRICS
    | OVERLAP
    | SCALED_OFFSET
    | UNSCALED_OFFSET;
const F2DOT14_SCALE: f64 = 16_384.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeCompositeError {
    Face(TrueTypeFaceError),
    Simple(TrueTypeGlyphError),
    Truncated,
    InputLimit,
    InvalidHeader,
    InvalidFlags,
    PointAttachmentUnsupported,
    InvalidParentPoint,
    InvalidChildPoint,
    PointLimit,
    Metrics(TrueTypeMetricsError),
    MultipleMetricSources,
    UnsupportedMetricTransform,
    Cycle,
    DepthLimit,
    ComponentLimit,
    SegmentLimit,
    WorkLimit,
    CoordinateLimit,
    InstructionLimit,
    InvalidPadding,
}

/// Unhinted outline and the selected base-instance horizontal metrics.
#[derive(Debug, PartialEq)]
pub struct TrueTypeMeasuredOutline {
    pub segments: Vec<PdfPathSegment>,
    pub metric_source: u16,
    pub metric: TrueTypeHorizontalMetric,
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], TrueTypeCompositeError> {
        let (value, rest) = self
            .0
            .split_at_checked(size)
            .ok_or(TrueTypeCompositeError::Truncated)?;
        self.0 = rest;
        Ok(value)
    }

    fn unsigned(&mut self) -> Result<u16, TrueTypeCompositeError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn signed(&mut self) -> Result<i16, TrueTypeCompositeError> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn offset(&mut self, words: bool) -> Result<f64, TrueTypeCompositeError> {
        if words {
            Ok(f64::from(self.signed()?))
        } else {
            Ok(f64::from(i8::from_be_bytes([self.take(1)?[0]])))
        }
    }

    fn point_index(&mut self, words: bool) -> Result<usize, TrueTypeCompositeError> {
        if words {
            Ok(usize::from(self.unsigned()?))
        } else {
            Ok(usize::from(self.take(1)?[0]))
        }
    }

    fn factor(&mut self) -> Result<f64, TrueTypeCompositeError> {
        Ok(f64::from(self.signed()?) / F2DOT14_SCALE)
    }
}

#[derive(Clone, Copy)]
struct Transform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    x: f64,
    y: f64,
}

impl Transform {
    fn linear(self, p: PdfPoint) -> PdfPoint {
        PdfPoint {
            x: self.a * p.x + self.c * p.y,
            y: self.b * p.x + self.d * p.y,
        }
    }

    fn point(self, p: PdfPoint) -> Result<PdfPoint, TrueTypeCompositeError> {
        let p = self.linear(p);
        let p = PdfPoint {
            x: p.x + self.x,
            y: p.y + self.y,
        };
        if !p.x.is_finite()
            || !p.y.is_finite()
            || p.x.abs() > MAX_GRAPHICS_NUMBER
            || p.y.abs() > MAX_GRAPHICS_NUMBER
        {
            return Err(TrueTypeCompositeError::CoordinateLimit);
        }
        Ok(p)
    }

    fn segment(self, segment: PdfPathSegment) -> Result<PdfPathSegment, TrueTypeCompositeError> {
        Ok(match segment {
            PdfPathSegment::Move(p) => PdfPathSegment::Move(self.point(p)?),
            PdfPathSegment::Line(p) => PdfPathSegment::Line(self.point(p)?),
            PdfPathSegment::Cubic {
                control1,
                control2,
                end,
            } => PdfPathSegment::Cubic {
                control1: self.point(control1)?,
                control2: self.point(control2)?,
                end: self.point(end)?,
            },
            PdfPathSegment::Close => PdfPathSegment::Close,
        })
    }
}

#[derive(Clone, Copy)]
enum Placement {
    Offset,
    Points { parent: usize, child: usize },
}

fn component_transform(
    cursor: &mut Cursor<'_>,
    flags: u16,
) -> Result<(Transform, Placement), TrueTypeCompositeError> {
    if flags & !KNOWN != 0
        || (flags & SCALED_OFFSET != 0 && flags & UNSCALED_OFFSET != 0)
        || (flags & (SCALE | XY_SCALE | MATRIX)).count_ones() > 1
    {
        return Err(TrueTypeCompositeError::InvalidFlags);
    }
    let words = flags & WORD_ARGS != 0;
    let (x, y, placement) = if flags & XY_ARGS != 0 {
        (
            cursor.offset(words)?,
            cursor.offset(words)?,
            Placement::Offset,
        )
    } else {
        let parent = cursor.point_index(words)?;
        let child = cursor.point_index(words)?;
        (0.0, 0.0, Placement::Points { parent, child })
    };
    let mut t = Transform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        x,
        y,
    };
    if flags & SCALE != 0 {
        t.a = cursor.factor()?;
        t.d = t.a;
    } else if flags & XY_SCALE != 0 {
        t.a = cursor.factor()?;
        t.d = cursor.factor()?;
    } else if flags & MATRIX != 0 {
        t.a = cursor.factor()?;
        t.b = cursor.factor()?;
        t.c = cursor.factor()?;
        t.d = cursor.factor()?;
    }
    if matches!(placement, Placement::Offset) && flags & SCALED_OFFSET != 0 {
        let p = t.linear(PdfPoint { x, y });
        t.x = p.x;
        t.y = p.y;
    }
    // Default to unscaled offsets, as recommended for unspecified flags.
    // ROUND_GRID is inert for unhinted design-space geometry.
    // USE_METRICS is resolved separately from geometric placement.
    Ok((t, placement))
}

struct Expansion<'a, 'b> {
    face: &'a TrueTypeFace<'b>,
    stack: Vec<u16>,
    visits: usize,
    work: usize,
    output: Vec<PdfPathSegment>,
    points: Vec<PdfPoint>,
    resolve_metrics: bool,
}

impl Expansion<'_, '_> {
    fn charge(&mut self, amount: usize) -> Result<(), TrueTypeCompositeError> {
        self.work = self
            .work
            .checked_sub(amount)
            .ok_or(TrueTypeCompositeError::WorkLimit)?;
        Ok(())
    }

    // @dev-id TO-PDF-TTF-COMP-001
    // Count every visit, including repeated glyph IDs and empty leaves.
    // Only ancestor IDs constitute a cycle. Each transformed segment is
    // charged again at every level, bounding recursive expansion work.
    fn visit(&mut self, id: u16) -> Result<u16, TrueTypeCompositeError> {
        if self.stack.contains(&id) {
            return Err(TrueTypeCompositeError::Cycle);
        }
        if self.stack.len() >= MAX_TTF_COMPONENT_DEPTH {
            return Err(TrueTypeCompositeError::DepthLimit);
        }
        self.visits = self
            .visits
            .checked_sub(1)
            .ok_or(TrueTypeCompositeError::ComponentLimit)?;
        let bytes = self
            .face
            .glyph_data(id)
            .map_err(TrueTypeCompositeError::Face)?;
        if bytes.len() > MAX_TTF_GLYPH_BYTES {
            return Err(TrueTypeCompositeError::InputLimit);
        }
        self.charge(bytes.len() + 1)?;
        self.stack.push(id);
        let result = if bytes.starts_with(&[0xff, 0xff]) {
            self.composite(id, bytes)
        } else {
            self.simple(bytes).map(|()| id)
        };
        self.stack.pop();
        result
    }

    fn simple(&mut self, bytes: &[u8]) -> Result<(), TrueTypeCompositeError> {
        let glyph = parse_truetype_simple_glyph(bytes).map_err(TrueTypeCompositeError::Simple)?;
        let path = build_truetype_simple_outline(&glyph);
        if path.len() > MAX_TTF_OUTLINE_SEGMENTS - self.output.len() {
            return Err(TrueTypeCompositeError::SegmentLimit);
        }
        if glyph.points().len() > MAX_TTF_OUTLINE_POINTS - self.points.len() {
            return Err(TrueTypeCompositeError::PointLimit);
        }
        self.charge(path.len() + glyph.points().len())?;
        self.output.extend(path);
        self.points
            .extend(glyph.points().iter().map(|point| PdfPoint {
                x: f64::from(point.x),
                y: f64::from(point.y),
            }));
        Ok(())
    }

    fn composite(&mut self, glyph_id: u16, bytes: &[u8]) -> Result<u16, TrueTypeCompositeError> {
        let mut cursor = Cursor(bytes);
        let _ = cursor.signed()?;
        let x_min = cursor.signed()?;
        let y_min = cursor.signed()?;
        let x_max = cursor.signed()?;
        let y_max = cursor.signed()?;
        if x_min > x_max || y_min > y_max {
            return Err(TrueTypeCompositeError::InvalidHeader);
        }
        let parent_start = self.points.len();
        let mut first = true;
        let mut instructions = false;
        let mut metric_source = None;
        loop {
            let flags = cursor.unsigned()?;
            let id = cursor.unsigned()?;
            let (mut transform, placement) = component_transform(&mut cursor, flags)?;
            // First component must have an explicit XY placement.
            if first && matches!(placement, Placement::Points { .. }) {
                return Err(TrueTypeCompositeError::PointAttachmentUnsupported);
            }
            first = false;
            let start = self.output.len();
            let point_start = self.points.len();
            // Parent references are relative to this composite, not the
            // global expansion or the child about to be appended.
            let anchor = match placement {
                Placement::Offset => None,
                Placement::Points { parent, child } => {
                    let point = self.points[parent_start..point_start]
                        .get(parent)
                        .copied()
                        .ok_or(TrueTypeCompositeError::InvalidParentPoint)?;
                    Some((point, child))
                }
            };
            let child_source = self.visit(id)?;
            // @dev-id TO-PDF-TTF-COMP-002
            // @purpose Resolve the designated horizontal metric source.
            // @reason Prevent ambiguous or undefined metric inheritance.
            // @contract Geometry-only callers retain their existing behavior.
            if self.resolve_metrics && flags & USE_METRICS != 0 {
                if metric_source.is_some() {
                    return Err(TrueTypeCompositeError::MultipleMetricSources);
                }
                // Rotated/sheared and reflected components are outside
                // this conservative static metric profile.
                if transform.b != 0.0
                    || transform.c != 0.0
                    || transform.a <= 0.0
                    || transform.d <= 0.0
                {
                    return Err(TrueTypeCompositeError::UnsupportedMetricTransform);
                }
                metric_source = Some(child_source);
            }
            if let Some((parent, child)) = anchor {
                let point = self.points[point_start..]
                    .get(child)
                    .copied()
                    .ok_or(TrueTypeCompositeError::InvalidChildPoint)?;
                let mapped = transform.linear(point);
                transform.x = parent.x - mapped.x;
                transform.y = parent.y - mapped.y;
            }
            self.charge(self.output.len() - start + self.points.len() - point_start)?;
            for segment in &mut self.output[start..] {
                *segment = transform.segment(*segment)?;
            }
            for point in &mut self.points[point_start..] {
                *point = transform.point(*point)?;
            }
            instructions |= flags & INSTRUCTIONS != 0;
            if flags & MORE == 0 {
                break;
            }
        }
        if instructions {
            let length = usize::from(cursor.unsigned()?);
            if length > MAX_TTF_GLYPH_INSTRUCTIONS {
                return Err(TrueTypeCompositeError::InstructionLimit);
            }
            let _ = cursor.take(length)?;
        }
        if cursor.0.len() > 3 || cursor.0.iter().any(|&byte| byte != 0) {
            return Err(TrueTypeCompositeError::InvalidPadding);
        }
        Ok(metric_source.unwrap_or(glyph_id))
    }
}

fn expand(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
    resolve_metrics: bool,
    work_limit: usize,
) -> Result<(Vec<PdfPathSegment>, u16, usize), TrueTypeCompositeError> {
    let mut expansion = Expansion {
        face,
        stack: Vec::new(),
        visits: MAX_TTF_COMPONENT_VISITS,
        work: work_limit,
        output: Vec::new(),
        points: Vec::new(),
        resolve_metrics,
    };
    let source = expansion.visit(glyph_id)?;
    Ok((expansion.output, source, work_limit - expansion.work))
}

/// Resolve simple or composite glyphs to closed cubic paths.
/// Supports byte/word offsets, contour-point attachments, uniform and
/// axis scaling, 2x2 matrices, scaled offsets and recursive components.
/// Only original contour points participate in attachments; phantom
/// points, device rounding, metric inheritance, hints, variation and
/// rasterization remain unsupported. The composite bounds are checked for
/// ordering only, not used for clipping or allocation.
///
/// # Errors
/// Rejects malformed glyphs, unknown flags, invalid IDs, cycles, and
/// excessive depth, visits, segments, coordinates or work. No partial path.
pub fn read_truetype_outline(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
) -> Result<Vec<PdfPathSegment>, TrueTypeCompositeError> {
    expand(face, glyph_id, false, MAX_TTF_OUTLINE_WORK).map(|(segments, _, _)| segments)
}

// Share the page-wide outline work budget without relaxing per-glyph limits.
pub(crate) fn read_bounded_truetype_outline(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
    remaining: usize,
) -> Result<(Vec<PdfPathSegment>, usize), TrueTypeCompositeError> {
    expand(face, glyph_id, false, remaining.min(MAX_TTF_OUTLINE_WORK))
        .map(|(segments, _, work)| (segments, work))
}

/// Resolve geometry and effective unhinted horizontal metrics together.
/// Follow USE_MY_METRICS through nested components; otherwise use the
/// requested glyph's own hmtx entry. Offsets and positive axis scales
/// affect geometry only, not the inherited advance or left bearing.
/// PDF text advances remain authoritative for PDF positioning.
/// Phantom points, right bearings, hinting and variations are not resolved.
///
/// # Errors
/// Rejects invalid outlines or horizontal metric tables, multiple metric
/// sources in a composite and unsupported metric-source transforms.
pub fn read_truetype_measured_outline(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
) -> Result<TrueTypeMeasuredOutline, TrueTypeCompositeError> {
    let (segments, metric_source, _) = expand(face, glyph_id, true, MAX_TTF_OUTLINE_WORK)?;
    let metric = read_truetype_horizontal_metrics(face)
        .and_then(|metrics| metrics.glyph_metric(metric_source))
        .map_err(TrueTypeCompositeError::Metrics)?;
    Ok(TrueTypeMeasuredOutline {
        segments,
        metric_source,
        metric,
    })
}
