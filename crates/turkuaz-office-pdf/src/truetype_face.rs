// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_face.rs
// Amac: TrueType head, maxp ve loca tablolarini guvenli cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Validated design units, glyph counts and borrowed glyph slices
// Bagimli Oldugu Katman: Service -> Model

use crate::truetype::{TrueTypeDirectory, TrueTypeError, parse_truetype_directory};

const HEAD_LENGTH: usize = 54;
const MAXP_LENGTH: usize = 32;
const VERSION_1: u32 = 0x0001_0000;
const HEAD_MAGIC: u32 = 0x5f0f_3cf5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeFaceError {
    Directory(TrueTypeError),
    MissingTable([u8; 4]),
    InvalidHeadLength,
    InvalidHeadVersion,
    InvalidHeadMagic,
    InvalidUnitsPerEm,
    InvalidBounds,
    UnsupportedLocationFormat,
    UnsupportedGlyphFormat,
    InvalidMaxProfile,
    InvalidGlyphCount,
    InvalidLocationLength,
    InvalidLocationOffset,
    DescendingLocation,
    GlyphOutOfRange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeLocationFormat {
    Short,
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeBounds {
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeHead {
    pub units_per_em: u16,
    pub bounds: TrueTypeBounds,
    pub location_format: TrueTypeLocationFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeMaxProfile {
    pub glyph_count: u16,
    pub max_points: u16,
    pub max_contours: u16,
    pub max_composite_points: u16,
    pub max_composite_contours: u16,
    pub max_instruction_bytes: u16,
    pub max_component_elements: u16,
    pub max_component_depth: u16,
}

/// Initial static TrueType geometry context, not a renderable face.
/// Glyph ranges have been validated; glyph records are still opaque.
#[derive(Debug, PartialEq, Eq)]
pub struct TrueTypeFace<'a> {
    directory: TrueTypeDirectory<'a>,
    head: TrueTypeHead,
    profile: TrueTypeMaxProfile,
    glyf: &'a [u8],
    locations: Vec<usize>,
}

impl<'a> TrueTypeFace<'a> {
    #[must_use]
    pub fn directory(&self) -> &TrueTypeDirectory<'a> {
        &self.directory
    }

    #[must_use]
    pub fn head(&self) -> TrueTypeHead {
        self.head
    }

    #[must_use]
    pub fn profile(&self) -> TrueTypeMaxProfile {
        self.profile
    }

    /// Return the exact glyph-data slice. Empty outlines are valid.
    ///
    /// # Errors
    /// Rejects a glyph ID outside the validated glyph count.
    pub fn glyph_data(&self, glyph_id: u16) -> Result<&'a [u8], TrueTypeFaceError> {
        if glyph_id >= self.profile.glyph_count {
            return Err(TrueTypeFaceError::GlyphOutOfRange);
        }
        let index = usize::from(glyph_id);
        Ok(&self.glyf[self.locations[index]..self.locations[index + 1]])
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn i16_at(bytes: &[u8], offset: usize) -> i16 {
    i16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_head(bytes: &[u8]) -> Result<TrueTypeHead, TrueTypeFaceError> {
    if bytes.len() != HEAD_LENGTH {
        return Err(TrueTypeFaceError::InvalidHeadLength);
    }
    if u32_at(bytes, 0) != VERSION_1 {
        return Err(TrueTypeFaceError::InvalidHeadVersion);
    }
    if u32_at(bytes, 12) != HEAD_MAGIC {
        return Err(TrueTypeFaceError::InvalidHeadMagic);
    }
    let units_per_em = u16_at(bytes, 18);
    if !(16..=16_384).contains(&units_per_em) {
        return Err(TrueTypeFaceError::InvalidUnitsPerEm);
    }
    let bounds = TrueTypeBounds {
        x_min: i16_at(bytes, 36),
        y_min: i16_at(bytes, 38),
        x_max: i16_at(bytes, 40),
        y_max: i16_at(bytes, 42),
    };
    if bounds.x_min > bounds.x_max || bounds.y_min > bounds.y_max {
        return Err(TrueTypeFaceError::InvalidBounds);
    }
    let location_format = match i16_at(bytes, 50) {
        0 => TrueTypeLocationFormat::Short,
        1 => TrueTypeLocationFormat::Long,
        _ => return Err(TrueTypeFaceError::UnsupportedLocationFormat),
    };
    if i16_at(bytes, 52) != 0 {
        return Err(TrueTypeFaceError::UnsupportedGlyphFormat);
    }
    Ok(TrueTypeHead {
        units_per_em,
        bounds,
        location_format,
    })
}

fn read_maxp(bytes: &[u8]) -> Result<TrueTypeMaxProfile, TrueTypeFaceError> {
    if bytes.len() != MAXP_LENGTH || u32_at(bytes, 0) != VERSION_1 {
        return Err(TrueTypeFaceError::InvalidMaxProfile);
    }
    let glyph_count = u16_at(bytes, 4);
    if glyph_count == 0 {
        return Err(TrueTypeFaceError::InvalidGlyphCount);
    }
    // maxp maxima are declarations, not trusted allocation/work limits.
    Ok(TrueTypeMaxProfile {
        glyph_count,
        max_points: u16_at(bytes, 6),
        max_contours: u16_at(bytes, 8),
        max_composite_points: u16_at(bytes, 10),
        max_composite_contours: u16_at(bytes, 12),
        max_instruction_bytes: u16_at(bytes, 26),
        max_component_elements: u16_at(bytes, 28),
        max_component_depth: u16_at(bytes, 30),
    })
}

// @dev-id TO-PDF-TTF-LOCA-001
// Validate every location before exposing any glyph range. The u16 glyph
// count bounds the allocation; no allocation is based on glyf offsets.
fn read_locations(
    bytes: &[u8],
    count: u16,
    format: TrueTypeLocationFormat,
    glyf_length: usize,
) -> Result<Vec<usize>, TrueTypeFaceError> {
    let entries = usize::from(count) + 1;
    let width = match format {
        TrueTypeLocationFormat::Short => 2,
        TrueTypeLocationFormat::Long => 4,
    };
    if bytes.len() != entries * width {
        return Err(TrueTypeFaceError::InvalidLocationLength);
    }
    let mut offsets = Vec::with_capacity(entries);
    for record in bytes.chunks_exact(width) {
        let value = match format {
            TrueTypeLocationFormat::Short => usize::from(u16_at(record, 0)) * 2,
            TrueTypeLocationFormat::Long => usize::try_from(u32_at(record, 0))
                .map_err(|_| TrueTypeFaceError::InvalidLocationOffset)?,
        };
        if value > glyf_length {
            return Err(TrueTypeFaceError::InvalidLocationOffset);
        }
        if offsets.last().is_some_and(|&previous| previous > value) {
            return Err(TrueTypeFaceError::DescendingLocation);
        }
        offsets.push(value);
    }
    // Initial strict profile requires the first glyph to begin at zero.
    // Unreferenced trailing bytes are allowed but never exposed as glyphs.
    if offsets.first() != Some(&0) {
        return Err(TrueTypeFaceError::InvalidLocationOffset);
    }
    Ok(offsets)
}

/// Read the initial static TrueType geometry context through the existing
/// sfnt directory. Requires head, maxp, loca and glyf; validates short and
/// long location formats, including the terminal offset. No outline parsing,
/// hint execution, checksum requirement or variation processing.
///
/// # Errors
/// Rejects invalid directory/table shapes, unsupported formats and any
/// location outside glyf or out of monotonic order.
pub fn read_truetype_face(bytes: &[u8]) -> Result<TrueTypeFace<'_>, TrueTypeFaceError> {
    let directory = parse_truetype_directory(bytes).map_err(TrueTypeFaceError::Directory)?;
    let required = |tag| {
        directory
            .table(tag)
            .ok_or(TrueTypeFaceError::MissingTable(tag))
    };
    let head = read_head(required(*b"head")?)?;
    let profile = read_maxp(required(*b"maxp")?)?;
    let glyf = required(*b"glyf")?;
    let locations = read_locations(
        required(*b"loca")?,
        profile.glyph_count,
        head.location_format,
        glyf.len(),
    )?;
    Ok(TrueTypeFace {
        directory,
        head,
        profile,
        glyf,
        locations,
    })
}
