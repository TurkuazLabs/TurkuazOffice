// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_glyph.rs
// Amac: TrueType basit glif konturlarini ve nokta koordinatlarini cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Bounded glyf decoding with inert hint data
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_TTF_GLYPH_BYTES, MAX_TTF_GLYPH_CONTOURS, MAX_TTF_GLYPH_INSTRUCTIONS, MAX_TTF_GLYPH_POINTS,
};
use crate::truetype_face::{TrueTypeBounds, TrueTypeFace, TrueTypeFaceError};

const ON_CURVE: u8 = 0x01;
const X_SHORT: u8 = 0x02;
const Y_SHORT: u8 = 0x04;
const REPEAT: u8 = 0x08;
const X_SAME: u8 = 0x10;
const Y_SAME: u8 = 0x20;
const OVERLAP: u8 = 0x40;
const RESERVED: u8 = 0x80;
const MAX_PADDING: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeGlyphError {
    Face(TrueTypeFaceError),
    InputLimit,
    Truncated,
    CompositeUnsupported,
    InvalidBounds,
    ContourLimit,
    InvalidContourEnds,
    PointLimit,
    InstructionLimit,
    InvalidFlags,
    InvalidRepeat,
    CoordinateOverflow,
    PointOutsideBounds,
    InvalidPadding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeGlyphPoint {
    pub x: i16,
    pub y: i16,
    pub on_curve: bool,
}

/// Unhinted simple glyph in font design units. The end indices are
/// inclusive, strictly increasing, and cover the entire point array.
/// A zero-length glyf record has no declared bounding box.
#[derive(Debug, PartialEq, Eq)]
pub struct TrueTypeSimpleGlyph {
    bounds: Option<TrueTypeBounds>,
    contour_ends: Vec<u16>,
    points: Vec<TrueTypeGlyphPoint>,
    instruction_length: usize,
    overlap: bool,
}

impl TrueTypeSimpleGlyph {
    #[must_use]
    pub fn bounds(&self) -> Option<TrueTypeBounds> {
        self.bounds
    }

    #[must_use]
    pub fn contour_ends(&self) -> &[u16] {
        &self.contour_ends
    }

    #[must_use]
    pub fn points(&self) -> &[TrueTypeGlyphPoint] {
        &self.points
    }

    #[must_use]
    pub fn instruction_length(&self) -> usize {
        self.instruction_length
    }

    #[must_use]
    pub fn overlap(&self) -> bool {
        self.overlap
    }
}

struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], TrueTypeGlyphError> {
        let (value, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(TrueTypeGlyphError::Truncated)?;
        self.rest = rest;
        Ok(value)
    }

    fn byte(&mut self) -> Result<u8, TrueTypeGlyphError> {
        Ok(self.take(1)?[0])
    }

    fn unsigned(&mut self) -> Result<u16, TrueTypeGlyphError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn signed(&mut self) -> Result<i16, TrueTypeGlyphError> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn is_padding(&self) -> bool {
        self.rest.len() <= MAX_PADDING && self.rest.iter().all(|&byte| byte == 0)
    }

    fn instruction_length(&mut self) -> Result<usize, TrueTypeGlyphError> {
        let length = usize::from(self.unsigned()?);
        if length > MAX_TTF_GLYPH_INSTRUCTIONS {
            return Err(TrueTypeGlyphError::InstructionLimit);
        }
        let _ = self.take(length)?;
        Ok(length)
    }
}

fn read_ends(cursor: &mut Cursor<'_>, count: usize) -> Result<Vec<u16>, TrueTypeGlyphError> {
    let mut ends = Vec::with_capacity(count);
    for _ in 0..count {
        let end = cursor.unsigned()?;
        if ends.last().is_some_and(|&previous| previous >= end) {
            return Err(TrueTypeGlyphError::InvalidContourEnds);
        }
        if usize::from(end) >= MAX_TTF_GLYPH_POINTS {
            return Err(TrueTypeGlyphError::PointLimit);
        }
        ends.push(end);
    }
    Ok(ends)
}

// @dev-id TO-PDF-TTF-GLYF-001
// Expand only the bounded logical point count. A repeat byte counts
// additional entries, and the overlap marker belongs to the first
// encoded flag. Reserved bits and repeat overrun fail before coordinates.
fn read_flags(
    cursor: &mut Cursor<'_>,
    count: usize,
) -> Result<(Vec<u8>, bool), TrueTypeGlyphError> {
    let mut flags = Vec::with_capacity(count);
    let mut overlap = false;
    while flags.len() < count {
        let flag = cursor.byte()?;
        if flag & RESERVED != 0 || (flag & OVERLAP != 0 && !flags.is_empty()) {
            return Err(TrueTypeGlyphError::InvalidFlags);
        }
        overlap |= flag & OVERLAP != 0;
        let run = if flag & REPEAT != 0 {
            usize::from(cursor.byte()?) + 1
        } else {
            1
        };
        if run > count - flags.len() {
            return Err(TrueTypeGlyphError::InvalidRepeat);
        }
        flags.resize(flags.len() + run, flag & !(REPEAT | OVERLAP));
    }
    Ok((flags, overlap))
}

fn coordinate(
    cursor: &mut Cursor<'_>,
    previous: i16,
    flag: u8,
    short: u8,
    same: u8,
) -> Result<i16, TrueTypeGlyphError> {
    let delta = if flag & short != 0 {
        let value = i16::from(cursor.byte()?);
        if flag & same == 0 { -value } else { value }
    } else if flag & same != 0 {
        0
    } else {
        cursor.signed()?
    };
    previous
        .checked_add(delta)
        .ok_or(TrueTypeGlyphError::CoordinateOverflow)
}

fn read_points(
    cursor: &mut Cursor<'_>,
    flags: &[u8],
    bounds: TrueTypeBounds,
) -> Result<Vec<TrueTypeGlyphPoint>, TrueTypeGlyphError> {
    let mut points = Vec::with_capacity(flags.len());
    let mut x = 0;
    for &flag in flags {
        x = coordinate(cursor, x, flag, X_SHORT, X_SAME)?;
        if x < bounds.x_min || x > bounds.x_max {
            return Err(TrueTypeGlyphError::PointOutsideBounds);
        }
        points.push(TrueTypeGlyphPoint {
            x,
            y: 0,
            on_curve: flag & ON_CURVE != 0,
        });
    }
    let mut y = 0;
    for (point, &flag) in points.iter_mut().zip(flags) {
        y = coordinate(cursor, y, flag, Y_SHORT, Y_SAME)?;
        if y < bounds.y_min || y > bounds.y_max {
            return Err(TrueTypeGlyphError::PointOutsideBounds);
        }
        point.y = y;
    }
    Ok(points)
}

/// Decode one exact simple glyf record, including short/long signed
/// coordinate deltas, repeated flags and on/off-curve control points.
/// Instruction bytes are skipped, never executed. Accept zero-length
/// outlines and zero-contour headers. Permit only up to three zero
/// padding bytes after the parsed record. Bounds must contain all
/// decoded points. Composite and variation geometry are not resolved.
///
/// # Errors
/// Rejects malformed, truncated or out-of-policy records, including
/// invalid contour indices, point counts, coordinate sums and flags.
pub fn parse_truetype_simple_glyph(
    bytes: &[u8],
) -> Result<TrueTypeSimpleGlyph, TrueTypeGlyphError> {
    if bytes.len() > MAX_TTF_GLYPH_BYTES {
        return Err(TrueTypeGlyphError::InputLimit);
    }
    if bytes.is_empty() {
        return Ok(TrueTypeSimpleGlyph {
            bounds: None,
            contour_ends: Vec::new(),
            points: Vec::new(),
            instruction_length: 0,
            overlap: false,
        });
    }
    let mut cursor = Cursor { rest: bytes };
    let count = cursor.signed()?;
    let count = usize::try_from(count).map_err(|_| TrueTypeGlyphError::CompositeUnsupported)?;
    if count > MAX_TTF_GLYPH_CONTOURS {
        return Err(TrueTypeGlyphError::ContourLimit);
    }
    let bounds = TrueTypeBounds {
        x_min: cursor.signed()?,
        y_min: cursor.signed()?,
        x_max: cursor.signed()?,
        y_max: cursor.signed()?,
    };
    if bounds.x_min > bounds.x_max || bounds.y_min > bounds.y_max {
        return Err(TrueTypeGlyphError::InvalidBounds);
    }
    let contour_ends = read_ends(&mut cursor, count)?;
    let point_count = contour_ends.last().map_or(0, |&end| usize::from(end) + 1);
    let instruction_length = if count == 0 && cursor.is_padding() {
        0
    } else {
        cursor.instruction_length()?
    };
    let (flags, overlap) = read_flags(&mut cursor, point_count)?;
    let points = read_points(&mut cursor, &flags, bounds)?;
    if !cursor.is_padding() {
        return Err(TrueTypeGlyphError::InvalidPadding);
    }
    Ok(TrueTypeSimpleGlyph {
        bounds: Some(bounds),
        contour_ends,
        points,
        instruction_length,
        overlap,
    })
}

/// Decode a simple glyph using the validated loca slice from the face.
///
/// # Errors
/// Returns a typed glyph ID or record validation error.
pub fn read_truetype_simple_glyph(
    face: &TrueTypeFace<'_>,
    glyph_id: u16,
) -> Result<TrueTypeSimpleGlyph, TrueTypeGlyphError> {
    let bytes = face
        .glyph_data(glyph_id)
        .map_err(TrueTypeGlyphError::Face)?;
    parse_truetype_simple_glyph(bytes)
}
