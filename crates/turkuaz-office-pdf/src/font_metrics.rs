// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/font_metrics.rs
// Amac: Basit font genisliklerini ve yatay metin ilerlemesini sinirli cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Explicit width ranges, MissingWidth and text-space advances
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::config::{SIMPLE_FONT_CODE_COUNT, SIMPLE_FONT_WIDTH_SCALE};
use crate::font_resources::{ClassicFontResource, FontResourceError, read_fonts_indexed};
use crate::graphics_state::{checked, number};
use crate::model::{PdfDictionary, PdfEnvelope, PdfValue};
use crate::page_tree::read_tree_indexed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontMetricsError {
    Resources(FontResourceError),
    Object(ClassicCatalogError),
    UnknownFont,
    UnsupportedFont,
    MissingWidths,
    InvalidRange,
    InvalidWidths,
    UnsupportedWidths,
    InvalidDescriptor,
    UnsupportedDescriptor,
    InvalidMetric,
    NumericLimit,
}

/// Explicit horizontal widths of a Type1/TrueType simple font.
/// Values are in thousandths of a text-space unit, before font size,
/// spacing or horizontal scaling is applied.
#[derive(Debug, PartialEq)]
pub struct SimpleFontMetrics {
    widths: [Option<f64>; SIMPLE_FONT_CODE_COUNT],
    missing_width: f64,
}

impl SimpleFontMetrics {
    #[must_use]
    pub fn explicit_width(&self, code: u8) -> Option<f64> {
        self.widths[usize::from(code)]
    }

    #[must_use]
    pub fn width(&self, code: u8) -> f64 {
        self.explicit_width(code).unwrap_or(self.missing_width)
    }

    #[must_use]
    pub fn missing_width(&self) -> f64 {
        self.missing_width
    }

    // @dev-id TO-PDF-FONT-METRIC-001
    /// Horizontal displacement in text space for a single byte code.
    /// Word spacing applies only to code 32, regardless of glyph name.
    /// Horizontal scaling is a percentage (100 = unchanged).
    ///
    /// # Errors
    /// Rejects nonfinite or out-of-policy values and intermediate results.
    pub fn horizontal_advance(
        &self,
        code: u8,
        font_size: f64,
        character_spacing: f64,
        word_spacing: f64,
        horizontal_scaling: f64,
    ) -> Result<f64, FontMetricsError> {
        let font_size = bounded(font_size)?;
        let character_spacing = bounded(character_spacing)?;
        let word_spacing = bounded(word_spacing)?;
        let scaling = bounded(horizontal_scaling)? / 100.0;
        let glyph = bounded(self.width(code) / SIMPLE_FONT_WIDTH_SCALE * font_size)?;
        let advance = bounded(glyph + character_spacing)?;
        let advance = if code == b' ' {
            bounded(advance + word_spacing)?
        } else {
            advance
        };
        bounded(advance * scaling)
    }
}

fn bounded(value: f64) -> Result<f64, FontMetricsError> {
    checked(value).map_err(|_| FontMetricsError::NumericLimit)
}

fn metric(value: &PdfValue) -> Result<f64, FontMetricsError> {
    let width = number(value).map_err(|_| FontMetricsError::InvalidMetric)?;
    if width < 0.0 {
        return Err(FontMetricsError::InvalidMetric);
    }
    Ok(width)
}

fn code(value: Option<&PdfValue>) -> Result<u8, FontMetricsError> {
    match value {
        Some(PdfValue::Integer(value)) => {
            u8::try_from(*value).map_err(|_| FontMetricsError::InvalidRange)
        }
        _ => Err(FontMetricsError::InvalidRange),
    }
}

fn descriptor_width(descriptor: &PdfDictionary) -> Result<f64, FontMetricsError> {
    if descriptor
        .get(b"Type".as_slice())
        .is_some_and(|value| !matches!(value, PdfValue::Name(name) if name == b"FontDescriptor"))
    {
        return Err(FontMetricsError::InvalidDescriptor);
    }
    match descriptor.get(b"MissingWidth".as_slice()) {
        None | Some(PdfValue::Null) => Ok(0.0),
        Some(value) => metric(value),
    }
}

fn missing_width(
    dictionary: &PdfDictionary,
    index: Option<&DictionaryIndex<'_>>,
) -> Result<f64, FontMetricsError> {
    match dictionary.get(b"FontDescriptor".as_slice()) {
        None | Some(PdfValue::Null) => Ok(0.0),
        Some(PdfValue::Dictionary(descriptor)) => descriptor_width(descriptor),
        Some(PdfValue::Reference(reference)) => {
            let index = index.ok_or(FontMetricsError::UnsupportedDescriptor)?;
            let descriptor = index
                .dictionary_at(*reference)
                .map_err(FontMetricsError::Object)?;
            descriptor_width(&descriptor)
        }
        _ => Err(FontMetricsError::InvalidDescriptor),
    }
}

pub(crate) fn metrics(
    font: &ClassicFontResource,
    index: Option<&DictionaryIndex<'_>>,
) -> Result<SimpleFontMetrics, FontMetricsError> {
    if !matches!(font.subtype.as_slice(), b"Type1" | b"TrueType") {
        return Err(FontMetricsError::UnsupportedFont);
    }
    let dictionary = &font.dictionary;
    let items = match dictionary.get(b"Widths".as_slice()) {
        None | Some(PdfValue::Null) => return Err(FontMetricsError::MissingWidths),
        Some(PdfValue::Array(items)) => items,
        Some(PdfValue::Reference(_)) => return Err(FontMetricsError::UnsupportedWidths),
        _ => return Err(FontMetricsError::InvalidWidths),
    };
    let first = usize::from(code(dictionary.get(b"FirstChar".as_slice()))?);
    let last = usize::from(code(dictionary.get(b"LastChar".as_slice()))?);
    if last < first {
        return Err(FontMetricsError::InvalidRange);
    }
    if items.len() != last - first + 1 {
        return Err(FontMetricsError::InvalidWidths);
    }
    let mut widths = [None; SIMPLE_FONT_CODE_COUNT];
    for (slot, value) in widths[first..=last].iter_mut().zip(items) {
        *slot = Some(metric(value)?);
    }
    Ok(SimpleFontMetrics {
        widths,
        missing_width: missing_width(dictionary, index)?,
    })
}

/// Reads explicit simple-font width metadata without resolving references.
/// MissingWidth defaults to zero if absent. Built-in font metrics,
/// indirect Widths arrays and composite-font metrics are not supported.
///
/// # Errors
/// Rejects unsupported fonts, incomplete ranges, malformed descriptors,
/// indirect references and invalid numeric values.
pub fn read_simple_font_metrics(
    font: &ClassicFontResource,
) -> Result<SimpleFontMetrics, FontMetricsError> {
    metrics(font, None)
}

/// Reads a named simple font from the validated page resource context.
/// A single-hop indirect FontDescriptor is resolved against the same
/// envelope and exact generation. No external font program is loaded.
///
/// # Errors
/// Returns page/resource/reference errors, unknown font, or metric errors.
pub fn read_classic_page_font_metrics(
    envelope: &PdfEnvelope,
    page_index: usize,
    font_name: &[u8],
) -> Result<SimpleFontMetrics, FontMetricsError> {
    let (tree, index) = read_tree_indexed(envelope)
        .map_err(|error| FontMetricsError::Resources(FontResourceError::Tree(error)))?;
    let page =
        read_fonts_indexed(&tree, &index, page_index).map_err(FontMetricsError::Resources)?;
    let font = page
        .fonts
        .iter()
        .find(|font| font.name == font_name)
        .ok_or(FontMetricsError::UnknownFont)?;
    metrics(font, Some(&index))
}
