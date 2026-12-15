// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/embedded_font.rs
// Amac: PDF icindeki FontFile2 kaynaklarini dogrulanmis TrueType motoruna baglar
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Same-document descriptor resolution and bounded font stream decoding
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::borrow::Cow;

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::config::MAX_TRUETYPE_BYTES;
use crate::content_filter::{Budget, ContentFilterError, decode_stream_bytes};
use crate::content_stream::{ClassicContentError, read_stream};
use crate::font_resources::{ClassicFontResource, FontResourceError, read_fonts_indexed};
use crate::model::{PdfEnvelope, PdfObjectReference, PdfValue};
use crate::page_tree::read_tree_indexed;
use crate::truetype_face::{TrueTypeFace, TrueTypeFaceError, read_truetype_face};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbeddedTrueTypeError {
    Resources(FontResourceError),
    Object(ClassicCatalogError),
    FontNotFound,
    UnsupportedSubtype,
    InvalidDescriptor,
    MissingFontProgram,
    ConflictingFontPrograms,
    InvalidFontProgram,
    InvalidLength1,
    LengthMismatch,
    Stream(ClassicContentError),
    Filter(ContentFilterError),
    Face(TrueTypeFaceError),
}

/// A selected embedded font program. Raw streams borrow the original PDF;
/// decoded streams own their bytes. The face borrows this program on demand.
#[derive(Debug, PartialEq, Eq)]
pub struct EmbeddedTrueTypeFont<'a> {
    pub reference: PdfObjectReference,
    bytes: Cow<'a, [u8]>,
}

impl EmbeddedTrueTypeFont<'_> {
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Reopen the validated geometry context without copying font bytes.
    ///
    /// # Errors
    /// Returns any TrueType geometry validation error.
    pub fn face(&self) -> Result<TrueTypeFace<'_>, TrueTypeFaceError> {
        read_truetype_face(&self.bytes)
    }
}

// @dev-id TO-PDF-EMBEDFONT-001
// @purpose Resolve exactly one selected simple TrueType resource.
// @reason Avoid external lookup and ambiguous competing font programs.
// @contract Length1 is the exact decoded size, never an allocation request.
pub(crate) fn read_indexed_embedded_truetype<'a>(
    font: &ClassicFontResource,
    index: &DictionaryIndex<'a>,
    budget: &mut Budget,
) -> Result<EmbeddedTrueTypeFont<'a>, EmbeddedTrueTypeError> {
    if font.subtype != b"TrueType" {
        return Err(EmbeddedTrueTypeError::UnsupportedSubtype);
    }
    let owned;
    let descriptor = match font.dictionary.get(b"FontDescriptor".as_slice()) {
        Some(PdfValue::Dictionary(value)) => value,
        Some(PdfValue::Reference(reference)) => {
            owned = index
                .dictionary_at(*reference)
                .map_err(EmbeddedTrueTypeError::Object)?;
            &owned
        }
        _ => return Err(EmbeddedTrueTypeError::InvalidDescriptor),
    };
    if descriptor
        .get(b"Type".as_slice())
        .is_some_and(|value| !matches!(value, PdfValue::Name(name) if name == b"FontDescriptor"))
    {
        return Err(EmbeddedTrueTypeError::InvalidDescriptor);
    }
    if [b"FontFile".as_slice(), b"FontFile3".as_slice()]
        .iter()
        .any(|key| descriptor.get(*key).is_some_and(|value| *value != PdfValue::Null))
    {
        return Err(EmbeddedTrueTypeError::ConflictingFontPrograms);
    }
    let reference = match descriptor.get(b"FontFile2".as_slice()) {
        Some(PdfValue::Reference(reference)) => *reference,
        None | Some(PdfValue::Null) => return Err(EmbeddedTrueTypeError::MissingFontProgram),
        _ => return Err(EmbeddedTrueTypeError::InvalidFontProgram),
    };
    let (stream, _) = read_stream(index, reference).map_err(EmbeddedTrueTypeError::Stream)?;
    let Some(PdfValue::Integer(length)) = stream.dictionary.get(b"Length1".as_slice()) else {
        return Err(EmbeddedTrueTypeError::InvalidLength1);
    };
    let length = usize::try_from(*length)
        .ok()
        .filter(|&length| length > 0 && length <= MAX_TRUETYPE_BYTES)
        .ok_or(EmbeddedTrueTypeError::InvalidLength1)?;
    let bytes = decode_stream_bytes(&stream.dictionary, stream.bytes, budget, length)
        .map_err(EmbeddedTrueTypeError::Filter)?;
    if bytes.len() != length {
        return Err(EmbeddedTrueTypeError::LengthMismatch);
    }
    let _ = read_truetype_face(&bytes).map_err(EmbeddedTrueTypeError::Face)?;
    Ok(EmbeddedTrueTypeFont { reference, bytes })
}

/// Read the selected simple TrueType resource by its exact PDF name (without
/// the leading slash). Resolve its descriptor and FontFile2 using the same
/// validated classic object index, stream boundary and filter pipeline.
/// Only one font is decoded per call. Geometry is validated before return.
/// No system fallback, CIDFont, FontFile3, hinting or text painting.
///
/// # Errors
/// Rejects missing resources, unsupported subtype, invalid references,
/// conflicting programs, external streams, invalid lengths and malformed fonts.
pub fn read_classic_embedded_truetype<'a>(
    envelope: &'a PdfEnvelope,
    page_index: usize,
    resource_name: &[u8],
) -> Result<EmbeddedTrueTypeFont<'a>, EmbeddedTrueTypeError> {
    let (tree, index) = read_tree_indexed(envelope)
        .map_err(|error| EmbeddedTrueTypeError::Resources(FontResourceError::Tree(error)))?;
    let fonts = read_fonts_indexed(&tree, &index, page_index)
        .map_err(EmbeddedTrueTypeError::Resources)?;
    let font = fonts
        .fonts
        .iter()
        .find(|font| font.name == resource_name)
        .ok_or(EmbeddedTrueTypeError::FontNotFound)?;
    read_indexed_embedded_truetype(font, &index, &mut Budget::new())
}
