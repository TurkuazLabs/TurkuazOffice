// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/embedded_font.rs
// Amac: PDF icindeki FontFile2 kaynaklarini dogrulanmis TrueType motoruna baglar
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Same-document descriptor resolution and bounded font stream decoding
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::borrow::Cow;

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::config::{MAX_TRUETYPE_BYTES, SIMPLE_FONT_CODE_COUNT};
use crate::content_filter::{Budget, ContentFilterError, decode_stream_bytes};
use crate::content_stream::{ClassicContentError, read_stream};
use crate::font_encoding::{FontEncodingError, read_simple_font_encoding};
use crate::font_resources::{ClassicFontResource, FontResourceError, read_fonts_indexed};
use crate::font_unicode::glyph_name_to_unicode;
use crate::model::{PdfEnvelope, PdfObjectReference, PdfValue};
use crate::page_tree::read_tree_indexed;
use crate::truetype_cmap::{TrueTypeCmapError, read_pdf_unicode_cmap};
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
    flags: Option<u32>,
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
        .any(|key| {
            descriptor
                .get(*key)
                .is_some_and(|value| *value != PdfValue::Null)
        })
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
    let flags = match descriptor.get(b"Flags".as_slice()) {
        Some(PdfValue::Integer(value)) => u32::try_from(*value).ok(),
        _ => None,
    };
    Ok(EmbeddedTrueTypeFont {
        reference,
        bytes,
        flags,
    })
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
    let fonts =
        read_fonts_indexed(&tree, &index, page_index).map_err(EmbeddedTrueTypeError::Resources)?;
    let font = fonts
        .fonts
        .iter()
        .find(|font| font.name == resource_name)
        .ok_or(EmbeddedTrueTypeError::FontNotFound)?;
    read_indexed_embedded_truetype(font, &index, &mut Budget::new())
}

const SYMBOLIC: u32 = 1 << 2;
const NONSYMBOLIC: u32 = 1 << 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeCodeError {
    Embedded(EmbeddedTrueTypeError),
    Encoding(FontEncodingError),
    UnsupportedFlags,
    Face(TrueTypeFaceError),
    Cmap(TrueTypeCmapError),
}

/// Font program and its fixed single-byte PDF rendering map.
/// Unmapped codes are explicit absence, never inferred from ToUnicode.
#[derive(Debug, PartialEq, Eq)]
pub struct MappedTrueTypeFont<'a> {
    pub program: EmbeddedTrueTypeFont<'a>,
    glyph_ids: [Option<u16>; SIMPLE_FONT_CODE_COUNT],
}

impl MappedTrueTypeFont<'_> {
    #[must_use]
    pub fn glyph_id(&self, code: u8) -> Option<u16> {
        self.glyph_ids[usize::from(code)]
    }
}

// @dev-id TO-PDF-EMBEDFONT-002
// @purpose Resolve PDF encoding names to font glyph IDs.
// @reason ToUnicode describes extraction and may disagree with visual glyphs.
// @contract Strict nonsymbolic Microsoft Unicode format 4 only; no guesses.
pub(crate) fn read_indexed_mapped_truetype<'a>(
    font: &ClassicFontResource,
    index: &DictionaryIndex<'a>,
    budget: &mut Budget,
) -> Result<MappedTrueTypeFont<'a>, TrueTypeCodeError> {
    let program =
        read_indexed_embedded_truetype(font, index, budget).map_err(TrueTypeCodeError::Embedded)?;
    if !program
        .flags
        .is_some_and(|flags| flags & (SYMBOLIC | NONSYMBOLIC) == NONSYMBOLIC)
    {
        return Err(TrueTypeCodeError::UnsupportedFlags);
    }
    let encoding = read_simple_font_encoding(font).map_err(TrueTypeCodeError::Encoding)?;
    let face = program.face().map_err(TrueTypeCodeError::Face)?;
    let cmap = read_pdf_unicode_cmap(&face).map_err(TrueTypeCodeError::Cmap)?;
    let glyph_ids = std::array::from_fn(|index| {
        let name = encoding.glyph_name(u8::try_from(index).ok()?)?;
        // Do not silently strip alternate glyph names or split ligatures.
        if name.contains(&b'.') || name.contains(&b'_') {
            return None;
        }
        let unicode = glyph_name_to_unicode(name).ok()?;
        let mut characters = unicode.chars();
        let character = characters.next()?;
        if characters.next().is_some() {
            return None;
        }
        cmap.glyph_id(character)
    });
    Ok(MappedTrueTypeFont { program, glyph_ids })
}

/// Select a simple embedded nonsymbolic TrueType font and resolve its
/// explicit WinAnsi/MacRoman encoding (including supported Differences)
/// through the Microsoft Unicode (3,1) format 4 cmap. ToUnicode is ignored.
/// No symbol, Mac cmap, post fallback, CID mapping or shaping.
/// Unmapped codes return None, not an invented glyph.
///
/// # Errors
/// Rejects resource, font, flags, encoding and cmap errors.
pub fn read_classic_mapped_truetype<'a>(
    envelope: &'a PdfEnvelope,
    page_index: usize,
    resource_name: &[u8],
) -> Result<MappedTrueTypeFont<'a>, TrueTypeCodeError> {
    let (tree, index) = read_tree_indexed(envelope).map_err(|error| {
        TrueTypeCodeError::Embedded(EmbeddedTrueTypeError::Resources(FontResourceError::Tree(
            error,
        )))
    })?;
    let fonts = read_fonts_indexed(&tree, &index, page_index)
        .map_err(|error| TrueTypeCodeError::Embedded(EmbeddedTrueTypeError::Resources(error)))?;
    let font = fonts
        .fonts
        .iter()
        .find(|font| font.name == resource_name)
        .ok_or(TrueTypeCodeError::Embedded(
            EmbeddedTrueTypeError::FontNotFound,
        ))?;
    read_indexed_mapped_truetype(font, &index, &mut Budget::new())
}
