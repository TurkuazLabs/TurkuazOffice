// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_cmap.rs
// Amac: TrueType Unicode kodlarini dogrulanmis glif kimliklerine esler
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Unicode cmap formats 4 and 12 with bounded lookup
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_TRUETYPE_BYTES, MAX_TTF_CMAP_GROUPS, MAX_TTF_CMAP_RECORDS};
use crate::truetype_face::TrueTypeFace;

const BMP_COUNT: usize = 65_536;
const CMAP_HEADER: usize = 4;
const ENCODING_RECORD: usize = 8;
const FORMAT4_HEADER: usize = 16;
const FORMAT12_HEADER: usize = 16;
const GROUP_BYTES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeCmapError {
    MissingTable,
    InputLimit,
    InvalidHeader,
    RecordLimit,
    InvalidOffset,
    UnsupportedEncoding,
    InvalidLength,
    InvalidSegment,
    InvalidRangeOffset,
    InvalidGroup,
    GroupLimit,
    InvalidGlyphId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeCmapFormat {
    Bmp,
    FullUnicode,
}

#[derive(Debug, PartialEq, Eq)]
struct Group {
    first: u32,
    last: u32,
    glyph: u32,
}

#[derive(Debug, PartialEq, Eq)]
enum Mapping {
    Bmp(Vec<u16>),
    FullUnicode(Vec<Group>),
}

/// Validated Unicode cmap. Glyph zero represents a missing mapping.
/// No shaping, variation selectors, symbol-font remapping or PDF
/// encoding inference is performed.
#[derive(Debug, PartialEq, Eq)]
pub struct TrueTypeCmap {
    mapping: Mapping,
}

impl TrueTypeCmap {
    #[must_use]
    pub fn format(&self) -> TrueTypeCmapFormat {
        match &self.mapping {
            Mapping::Bmp(_) => TrueTypeCmapFormat::Bmp,
            Mapping::FullUnicode(_) => TrueTypeCmapFormat::FullUnicode,
        }
    }

    #[must_use]
    pub fn glyph_id(&self, character: char) -> Option<u16> {
        let code = u32::from(character);
        let id = match &self.mapping {
            Mapping::Bmp(ids) => *ids.get(usize::try_from(code).ok()?)?,
            Mapping::FullUnicode(groups) => {
                let index = groups.partition_point(|group| group.last < code);
                let group = groups.get(index)?;
                if code < group.first {
                    return None;
                }
                u16::try_from(group.glyph + code - group.first).ok()?
            }
        };
        (id != 0).then_some(id)
    }
}

fn short(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn long(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn size(value: u32) -> Result<usize, TrueTypeCmapError> {
    usize::try_from(value).map_err(|_| TrueTypeCmapError::InvalidLength)
}

// @dev-id TO-PDF-TTF-CMAP-001
// Validate all segments before returning a dense bounded BMP map.
// Offset arithmetic is relative to the current idRangeOffset word,
// not the start of the table. Delta is modulo 65536; zero stays zero
// when it came from glyphIdArray.
fn format4(bytes: &[u8], glyph_count: u16) -> Result<Mapping, TrueTypeCmapError> {
    if bytes.len() < FORMAT4_HEADER {
        return Err(TrueTypeCmapError::InvalidLength);
    }
    let length = usize::from(short(bytes, 2));
    let bytes = bytes
        .get(..length)
        .ok_or(TrueTypeCmapError::InvalidLength)?;
    if length < FORMAT4_HEADER || !length.is_multiple_of(2) {
        return Err(TrueTypeCmapError::InvalidLength);
    }
    let twice = usize::from(short(bytes, 6));
    if twice == 0 || !twice.is_multiple_of(2) {
        return Err(TrueTypeCmapError::InvalidSegment);
    }
    let count = twice / 2;
    let array_start = FORMAT4_HEADER + count * 8;
    if length < array_start || short(bytes, 14 + twice) != 0 {
        return Err(TrueTypeCmapError::InvalidSegment);
    }
    let start_base = 16 + twice;
    let delta_base = start_base + twice;
    let offset_base = delta_base + twice;
    let mut ids = vec![0; BMP_COUNT];
    let mut previous = None;
    for index in 0..count {
        let word = index * 2;
        let first = short(bytes, start_base + word);
        let last = short(bytes, 14 + word);
        if first > last || previous.is_some_and(|end| first <= end) {
            return Err(TrueTypeCmapError::InvalidSegment);
        }
        previous = Some(last);
        if index + 1 == count && (first != u16::MAX || last != u16::MAX) {
            return Err(TrueTypeCmapError::InvalidSegment);
        }
        let delta = short(bytes, delta_base + word);
        let offset_position = offset_base + word;
        let offset = usize::from(short(bytes, offset_position));
        let glyph_base = if offset == 0 {
            None
        } else {
            let base = offset_position + offset;
            let end = base + (usize::from(last - first) + 1) * 2;
            if !offset.is_multiple_of(2) || base < array_start || end > length {
                return Err(TrueTypeCmapError::InvalidRangeOffset);
            }
            Some(base)
        };
        for code in first..=last {
            let id = match glyph_base {
                None => code.wrapping_add(delta),
                Some(base) => {
                    let raw = short(bytes, base + usize::from(code - first) * 2);
                    if raw == 0 { 0 } else { raw.wrapping_add(delta) }
                }
            };
            if id >= glyph_count {
                return Err(TrueTypeCmapError::InvalidGlyphId);
            }
            ids[usize::from(code)] = id;
        }
    }
    if ids[BMP_COUNT - 1] != 0 {
        return Err(TrueTypeCmapError::InvalidSegment);
    }
    Ok(Mapping::Bmp(ids))
}

fn format12(bytes: &[u8], glyph_count: u16) -> Result<Mapping, TrueTypeCmapError> {
    if bytes.len() < FORMAT12_HEADER || short(bytes, 2) != 0 {
        return Err(TrueTypeCmapError::InvalidHeader);
    }
    let length = size(long(bytes, 4))?;
    let count = size(long(bytes, 12))?;
    if count > MAX_TTF_CMAP_GROUPS {
        return Err(TrueTypeCmapError::GroupLimit);
    }
    if length != FORMAT12_HEADER + count * GROUP_BYTES || length > bytes.len() {
        return Err(TrueTypeCmapError::InvalidLength);
    }
    let mut groups: Vec<Group> = Vec::with_capacity(count);
    for record in bytes[FORMAT12_HEADER..length].as_chunks::<GROUP_BYTES>().0 {
        let first = long(record, 0);
        let last = long(record, 4);
        let glyph = long(record, 8);
        if first > last
            || last > 0x10_ffff
            || (first <= 0xdfff && last >= 0xd800)
            || groups.last().is_some_and(|group| group.last >= first)
        {
            return Err(TrueTypeCmapError::InvalidGroup);
        }
        let final_id = glyph
            .checked_add(last - first)
            .ok_or(TrueTypeCmapError::InvalidGlyphId)?;
        if final_id >= u32::from(glyph_count) {
            return Err(TrueTypeCmapError::InvalidGlyphId);
        }
        groups.push(Group { first, last, glyph });
    }
    Ok(Mapping::FullUnicode(groups))
}

fn rank(platform: u16, encoding: u16, format: u16) -> u8 {
    match (platform, encoding, format) {
        (3, 10, 12) => 4,
        (0, 4, 12) => 3,
        (3, 1, 4) => 2,
        (0, 0..=3, 4) => 1,
        _ => 0,
    }
}

/// Parse a Unicode cmap table with a validated nonzero glyph count.
/// Prefer supported full Unicode format 12 over BMP format 4; use
/// Windows before Unicode-platform records at the same width.
/// Ignore unsupported encodings, but never fall back from a selected
/// malformed subtable. Search accelerator hints are not trusted.
///
/// # Errors
/// Rejects invalid header, offsets, segment/group shapes and glyph IDs.
/// Limits the input, encoding record count and format 12 group count.
pub fn parse_truetype_cmap(
    bytes: &[u8],
    glyph_count: u16,
) -> Result<TrueTypeCmap, TrueTypeCmapError> {
    parse_selected_cmap(bytes, glyph_count, false)
}

fn parse_selected_cmap(
    bytes: &[u8],
    glyph_count: u16,
    pdf_unicode: bool,
) -> Result<TrueTypeCmap, TrueTypeCmapError> {
    if bytes.len() > MAX_TRUETYPE_BYTES {
        return Err(TrueTypeCmapError::InputLimit);
    }
    if bytes.len() < CMAP_HEADER || short(bytes, 0) != 0 || glyph_count == 0 {
        return Err(TrueTypeCmapError::InvalidHeader);
    }
    let count = usize::from(short(bytes, 2));
    if count == 0 || count > MAX_TTF_CMAP_RECORDS {
        return Err(TrueTypeCmapError::RecordLimit);
    }
    let end = CMAP_HEADER + count * ENCODING_RECORD;
    let records = bytes
        .get(CMAP_HEADER..end)
        .ok_or(TrueTypeCmapError::InvalidHeader)?;
    let mut chosen = None;
    let mut best = 0;
    for record in records.as_chunks::<ENCODING_RECORD>().0 {
        let offset = size(long(record, 4))?;
        if offset < end {
            return Err(TrueTypeCmapError::InvalidOffset);
        }
        let subtable = bytes
            .get(offset..)
            .filter(|slice| slice.len() >= 2)
            .ok_or(TrueTypeCmapError::InvalidOffset)?;
        let format = short(subtable, 0);
        let platform = short(record, 0);
        let encoding = short(record, 2);
        let priority = if pdf_unicode {
            if platform == 3 && encoding == 1 {
                if format != 4 || chosen.is_some() {
                    return Err(TrueTypeCmapError::UnsupportedEncoding);
                }
                1
            } else {
                0
            }
        } else {
            rank(platform, encoding, format)
        };
        if priority > best {
            best = priority;
            chosen = Some((format, subtable));
        }
    }
    let (format, subtable) = chosen.ok_or(TrueTypeCmapError::UnsupportedEncoding)?;
    let mapping = if format == 12 {
        format12(subtable, glyph_count)?
    } else {
        format4(subtable, glyph_count)?
    };
    Ok(TrueTypeCmap { mapping })
}

/// Resolve the cmap table in the same validated face and maxp context.
///
/// # Errors
/// Rejects missing or malformed supported Unicode cmap data.
pub fn read_truetype_cmap(face: &TrueTypeFace<'_>) -> Result<TrueTypeCmap, TrueTypeCmapError> {
    let table = face
        .directory()
        .table(*b"cmap")
        .ok_or(TrueTypeCmapError::MissingTable)?;
    parse_truetype_cmap(table, face.profile().glyph_count)
}

// PDF simple nonsymbolic TrueType selection is not the general Unicode
// preference policy: use the Microsoft BMP Unicode subtable explicitly.
pub(crate) fn read_pdf_unicode_cmap(
    face: &TrueTypeFace<'_>,
) -> Result<TrueTypeCmap, TrueTypeCmapError> {
    let table = face
        .directory()
        .table(*b"cmap")
        .ok_or(TrueTypeCmapError::MissingTable)?;
    parse_selected_cmap(table, face.profile().glyph_count, true)
}
