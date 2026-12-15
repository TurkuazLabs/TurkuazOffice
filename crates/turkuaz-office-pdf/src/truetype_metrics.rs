// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype_metrics.rs
// Amac: TrueType yatay font metriklerini dogrulanmis glif sayisiyla cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: hhea/hmtx base metrics with exact table bounds
// Bagimli Oldugu Katman: Service -> Model

use crate::truetype_face::TrueTypeFace;

const HHEA_LENGTH: usize = 36;
const LONG_METRIC_BYTES: usize = 4;
const BEARING_BYTES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeMetricsError {
    MissingTable([u8; 4]),
    InvalidHeaderLength,
    UnsupportedVersion,
    InvalidReservedField,
    UnsupportedMetricFormat,
    InvalidGlyphCount,
    InvalidMetricCount,
    InvalidMetricsLength,
    InvalidAdvanceMaximum,
    GlyphOutOfRange,
}

/// Base-instance horizontal header values in font design units.
/// Ascender, descender and line gap are hhea declarations, not
/// a platform-independent line-layout recommendation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeHorizontalHeader {
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub advance_width_max: u16,
    pub min_left_side_bearing: i16,
    pub min_right_side_bearing: i16,
    pub x_max_extent: i16,
    pub caret_slope_rise: i16,
    pub caret_slope_run: i16,
    pub caret_offset: i16,
    pub metric_count: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeHorizontalMetric {
    pub advance_width: u16,
    pub left_side_bearing: i16,
}

/// Validated base-instance horizontal metrics. Borrow the exact table
/// slice rather than expanding the repeated advance-width suffix.
#[derive(Debug, PartialEq, Eq)]
pub struct TrueTypeHorizontalMetrics<'a> {
    header: TrueTypeHorizontalHeader,
    glyph_count: u16,
    bytes: &'a [u8],
}

impl TrueTypeHorizontalMetrics<'_> {
    #[must_use]
    pub fn header(&self) -> TrueTypeHorizontalHeader {
        self.header
    }

    #[must_use]
    pub fn glyph_count(&self) -> u16 {
        self.glyph_count
    }

    /// Return the base advance width and signed left side bearing for
    /// the requested glyph ID. Glyph zero is an ordinary metrics record.
    ///
    /// # Errors
    /// Rejects IDs outside the validated maxp count.
    pub fn glyph_metric(
        &self,
        glyph_id: u16,
    ) -> Result<TrueTypeHorizontalMetric, TrueTypeMetricsError> {
        if glyph_id >= self.glyph_count {
            return Err(TrueTypeMetricsError::GlyphOutOfRange);
        }
        let index = usize::from(glyph_id);
        let count = usize::from(self.header.metric_count);
        let advance_offset = index.min(count - 1) * LONG_METRIC_BYTES;
        let bearing_offset = if index < count {
            advance_offset + BEARING_BYTES
        } else {
            count * LONG_METRIC_BYTES + (index - count) * BEARING_BYTES
        };
        Ok(TrueTypeHorizontalMetric {
            advance_width: unsigned(self.bytes, advance_offset),
            left_side_bearing: signed(self.bytes, bearing_offset),
        })
    }
}

fn unsigned(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn signed(bytes: &[u8], offset: usize) -> i16 {
    i16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_header(bytes: &[u8]) -> Result<TrueTypeHorizontalHeader, TrueTypeMetricsError> {
    if bytes.len() != HHEA_LENGTH {
        return Err(TrueTypeMetricsError::InvalidHeaderLength);
    }
    if unsigned(bytes, 0) != 1 || unsigned(bytes, 2) != 0 {
        return Err(TrueTypeMetricsError::UnsupportedVersion);
    }
    if bytes[24..32].iter().any(|&byte| byte != 0) {
        return Err(TrueTypeMetricsError::InvalidReservedField);
    }
    if signed(bytes, 32) != 0 {
        return Err(TrueTypeMetricsError::UnsupportedMetricFormat);
    }
    Ok(TrueTypeHorizontalHeader {
        ascender: signed(bytes, 4),
        descender: signed(bytes, 6),
        line_gap: signed(bytes, 8),
        advance_width_max: unsigned(bytes, 10),
        min_left_side_bearing: signed(bytes, 12),
        min_right_side_bearing: signed(bytes, 14),
        x_max_extent: signed(bytes, 16),
        caret_slope_rise: signed(bytes, 18),
        caret_slope_run: signed(bytes, 20),
        caret_offset: signed(bytes, 22),
        metric_count: unsigned(bytes, 34),
    })
}

// @dev-id TO-PDF-TTF-HMTX-001
/// Parse hhea and hmtx using a nonzero validated maxp glyph count.
/// Require exact lengths and an in-range numberOfHMetrics. The trailing
/// signed bearings share the last explicit advance width. Check the
/// declared advanceWidthMax against the explicit records.
/// No variation interpolation, kerning, shaping or hint execution.
///
/// # Errors
/// Rejects unsupported versions, reserved fields, invalid counts,
/// truncated or excessive table data and inconsistent maximum advance.
pub fn parse_truetype_horizontal_metrics<'a>(
    hhea: &[u8],
    hmtx: &'a [u8],
    glyph_count: u16,
) -> Result<TrueTypeHorizontalMetrics<'a>, TrueTypeMetricsError> {
    let header = read_header(hhea)?;
    if glyph_count == 0 {
        return Err(TrueTypeMetricsError::InvalidGlyphCount);
    }
    if header.metric_count == 0 || header.metric_count > glyph_count {
        return Err(TrueTypeMetricsError::InvalidMetricCount);
    }
    let count = usize::from(header.metric_count);
    let explicit_bytes = count * LONG_METRIC_BYTES;
    let expected = explicit_bytes + usize::from(glyph_count - header.metric_count) * BEARING_BYTES;
    if hmtx.len() != expected {
        return Err(TrueTypeMetricsError::InvalidMetricsLength);
    }
    let (records, _) = hmtx[..explicit_bytes].as_chunks::<LONG_METRIC_BYTES>();
    let max = records.iter().map(|record| unsigned(record, 0)).max();
    if max != Some(header.advance_width_max) {
        return Err(TrueTypeMetricsError::InvalidAdvanceMaximum);
    }
    Ok(TrueTypeHorizontalMetrics {
        header,
        glyph_count,
        bytes: hmtx,
    })
}

/// Read horizontal metrics from the same validated TrueType face.
///
/// # Errors
/// Rejects missing or invalid hhea/hmtx tables.
pub fn read_truetype_horizontal_metrics<'a>(
    face: &TrueTypeFace<'a>,
) -> Result<TrueTypeHorizontalMetrics<'a>, TrueTypeMetricsError> {
    let required = |tag| {
        face.directory()
            .table(tag)
            .ok_or(TrueTypeMetricsError::MissingTable(tag))
    };
    parse_truetype_horizontal_metrics(
        required(*b"hhea")?,
        required(*b"hmtx")?,
        face.profile().glyph_count,
    )
}
