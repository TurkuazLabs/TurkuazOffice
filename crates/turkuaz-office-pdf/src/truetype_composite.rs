// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_composite.rs
// Amac: Bilesik TrueType gliflerini sinirli vektor yollarina cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: XY components, affine transforms and bounded recursive expansion
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_GRAPHICS_NUMBER, MAX_TTF_COMPONENT_DEPTH, MAX_TTF_COMPONENT_VISITS, MAX_TTF_GLYPH_BYTES,
    MAX_TTF_GLYPH_INSTRUCTIONS, MAX_TTF_OUTLINE_SEGMENTS, MAX_TTF_OUTLINE_WORK,
};
use crate::model::{PdfPathSegment, PdfPoint};
use crate::truetype_face::{TrueTypeFace, TrueTypeFaceError};
use crate::truetype_glyph::{TrueTypeGlyphError, parse_truetype_simple_glyph};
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
    Cycle,
    DepthLimit,
    ComponentLimit,
    SegmentLimit,
    WorkLimit,
    CoordinateLimit,
    InstructionLimit,
    InvalidPadding,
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

fn component_transform(
    cursor: &mut Cursor<'_>,
    flags: u16,
) -> Result<Transform, TrueTypeCompositeError> {
    if flags & !KNOWN != 0
        || (flags & SCALED_OFFSET != 0 && flags & UNSCALED_OFFSET != 0)
        || (flags & (SCALE | XY_SCALE | MATRIX)).count_ones() > 1
    {
        return Err(TrueTypeCompositeError::InvalidFlags);
    }
    if flags & XY_ARGS == 0 {
        return Err(TrueTypeCompositeError::PointAttachmentUnsupported);
    }
    let words = flags & WORD_ARGS != 0;
    let x = cursor.offset(words)?;
    let y = cursor.offset(words)?;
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
    if flags & SCALED_OFFSET != 0 {
        let p = t.linear(PdfPoint { x, y });
        t.x = p.x;
        t.y = p.y;
    }
    // Default to unscaled offsets, as recommended for unspecified flags.
    // ROUND_GRID and USE_METRICS are inert here: this API returns only
    // unhinted geometry, not device-rounded coordinates or font metrics.
    Ok(t)
}

struct Expansion<'a, 'b> {
    face: &'a TrueTypeFace<'b>,
    stack: Vec<u16>,
    visits: usize,
    work: usize,
    output: Vec<PdfPathSegment>,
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
    fn visit(&mut self, id: u16) -> Result<(), TrueTypeCompositeError> {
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
        self.charge(bytes.len())?;
        self.stack.push(id);
        let result = if bytes.starts_with(&[0xff, 0xff]) {
            self.composite(bytes)
        } else {
            self.simple(bytes)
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
        self.charge(path.len())?;
        self.output.extend(path);
        Ok(())
    }

    fn composite(&mut self, bytes: &[u8]) -> Result<(), TrueTypeCompositeError> {
        let mut cursor = Cursor(bytes);
        let _ = cursor.signed()?;
        let x_min = cursor.signed()?;
        let y_min = cursor.signed()?;
        let x_max = cursor.signed()?;
        let y_max = cursor.signed()?;
        if x_min > x_max || y_min > y_max {
            return Err(TrueTypeCompositeError::InvalidHeader);
        }
        let mut instructions = false;
        loop {
            let flags = cursor.unsigned()?;
            let id = cursor.unsigned()?;
            let transform = component_transform(&mut cursor, flags)?;
            let start = self.output.len();
            self.visit(id)?;
            self.charge(self.output.len() - start)?;
            for segment in &mut self.output[start..] {
                *segment = transform.segment(*segment)?;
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
        Ok(())
    }
}

/// Resolve simple or XY-positioned composite glyphs to closed cubic paths.
/// Supports byte/word offsets, uniform and axis scaling, 2x2 matrices,
/// explicit scaled offsets and recursive components. No point-number
/// attachments, device grid rounding, metric inheritance, font hints,
/// variation or rasterization. The composite bounds are checked for
/// ordering only, not used for clipping or allocation.
///
/// # Errors
/// Rejects malformed glyphs, unknown flags, invalid IDs, cycles, and
/// excessive depth, visits, segments, coordinates or work. No partial path.
pub fn read_truetype_outline(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
) -> Result<Vec<PdfPathSegment>, TrueTypeCompositeError> {
    let mut expansion = Expansion {
        face,
        stack: Vec::new(),
        visits: MAX_TTF_COMPONENT_VISITS,
        work: MAX_TTF_OUTLINE_WORK,
        output: Vec::new(),
    };
    expansion.visit(glyph_id)?;
    Ok(expansion.output)
}
