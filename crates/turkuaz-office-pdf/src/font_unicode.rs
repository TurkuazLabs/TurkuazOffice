// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/font_unicode.rs
// Amac: Sinirli glif adi Unicode eslemesi ve konumlu metin cikarimi
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Explicit simple-font fallback; no ToUnicode guessing
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::ops::Range;

use crate::catalog::DictionaryIndex;
use crate::cmap::{ToUnicodeError, parse_simple_to_unicode};
use crate::config::{
    MAX_GLYPH_NAME_BYTES, MAX_PAGE_UNICODE_BYTES, MAX_SIMPLE_CMAP_BYTES, SIMPLE_FONT_CODE_COUNT,
};
use crate::content_filter::{Budget, ContentFilterError, decode_stream_bytes};
use crate::content_stream::{ClassicContentError, read_stream};
use crate::font_encoding::{FontEncodingError, read_simple_font_encoding};
use crate::font_resources::ClassicFontResource;
use crate::model::PdfValue;
use crate::text_layout::{ClassicTextError, ClassicTextPage, read_text_page_with_fonts};

// Contiguous Unicode ranges. Names are the PDF encoding glyph names,
// not the raw byte values of a platform encoding. Cross-checked against
// fontTools.agl for the supported WinAnsi/MacRoman and Turkish names.
const ASCII_PUNCTUATION: [&str; 6] = [
    "space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash",
    "zero one two three four five six seven eight nine colon semicolon less equal greater question",
    "at A B C D E F G H I J K L M N O",
    "P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore",
    "grave a b c d e f g h i j k l m n o",
    "p q r s t u v w x y z braceleft bar braceright asciitilde",
];
const LATIN1: [&str; 6] = [
    "- exclamdown cent sterling currency yen brokenbar section dieresis copyright ordfeminine guillemotleft logicalnot - registered macron",
    "degree plusminus twosuperior threesuperior acute mu paragraph periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters questiondown",
    "Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex Edieresis Igrave Iacute Icircumflex Idieresis",
    "Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls",
    "agrave aacute acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex idieresis",
    "eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex udieresis yacute thorn ydieresis",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphUnicodeError {
    InvalidName,
    NameLimit,
    UnknownGlyph,
    InvalidScalar,
}

fn table_scalar(name: &str, start: u32, rows: &[&str]) -> Option<char> {
    let offset = rows
        .iter()
        .flat_map(|row| row.split_ascii_whitespace())
        .position(|entry| entry != "-" && entry == name)?;
    char::from_u32(start + u32::try_from(offset).ok()?)
}

fn named_scalar(name: &str) -> Option<char> {
    match name {
        "Gbreve" => Some('\u{011e}'),
        "gbreve" => Some('\u{011f}'),
        "Idotaccent" => Some('\u{0130}'),
        "dotlessi" => Some('\u{0131}'),
        "OE" => Some('\u{0152}'),
        "oe" => Some('\u{0153}'),
        "Scedilla" => Some('\u{015e}'),
        "scedilla" => Some('\u{015f}'),
        "Scaron" => Some('\u{0160}'),
        "scaron" => Some('\u{0161}'),
        "Ydieresis" => Some('\u{0178}'),
        "Zcaron" => Some('\u{017d}'),
        "zcaron" => Some('\u{017e}'),
        "florin" => Some('\u{0192}'),
        "circumflex" => Some('\u{02c6}'),
        "caron" => Some('\u{02c7}'),
        "breve" => Some('\u{02d8}'),
        "dotaccent" => Some('\u{02d9}'),
        "ring" => Some('\u{02da}'),
        "ogonek" => Some('\u{02db}'),
        "tilde" => Some('\u{02dc}'),
        "hungarumlaut" => Some('\u{02dd}'),
        "endash" => Some('\u{2013}'),
        "emdash" => Some('\u{2014}'),
        "quoteleft" => Some('\u{2018}'),
        "quoteright" => Some('\u{2019}'),
        "quotesinglbase" => Some('\u{201a}'),
        "quotedblleft" => Some('\u{201c}'),
        "quotedblright" => Some('\u{201d}'),
        "quotedblbase" => Some('\u{201e}'),
        "dagger" => Some('\u{2020}'),
        "daggerdbl" => Some('\u{2021}'),
        "bullet" => Some('\u{2022}'),
        "ellipsis" => Some('\u{2026}'),
        "perthousand" => Some('\u{2030}'),
        "guilsinglleft" => Some('\u{2039}'),
        "guilsinglright" => Some('\u{203a}'),
        "fraction" => Some('\u{2044}'),
        "Euro" => Some('\u{20ac}'),
        "trademark" => Some('\u{2122}'),
        "fi" => Some('\u{fb01}'),
        "fl" => Some('\u{fb02}'),
        _ => {
            table_scalar(name, 32, &ASCII_PUNCTUATION).or_else(|| table_scalar(name, 160, &LATIN1))
        }
    }
}

fn hex_scalar(hex: &str) -> Result<char, GlyphUnicodeError> {
    if !hex
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
    {
        return Err(GlyphUnicodeError::InvalidName);
    }
    let value = u32::from_str_radix(hex, 16).map_err(|_| GlyphUnicodeError::InvalidName)?;
    char::from_u32(value).ok_or(GlyphUnicodeError::InvalidScalar)
}

fn append_component(component: &str, output: &mut String) -> Result<(), GlyphUnicodeError> {
    if let Some(value) = named_scalar(component) {
        output.push(value);
    } else if let Some(hex) = component.strip_prefix("uni") {
        if hex.is_empty() || hex.len() % 4 != 0 {
            return Err(GlyphUnicodeError::InvalidName);
        }
        for group in hex.as_bytes().chunks_exact(4) {
            let group = std::str::from_utf8(group).map_err(|_| GlyphUnicodeError::InvalidName)?;
            output.push(hex_scalar(group)?);
        }
    } else if let Some(hex) = component.strip_prefix('u') {
        if !(4..=6).contains(&hex.len()) {
            return Err(GlyphUnicodeError::UnknownGlyph);
        }
        output.push(hex_scalar(hex)?);
    } else {
        return Err(GlyphUnicodeError::UnknownGlyph);
    }
    Ok(())
}

/// Resolve the supported glyph-name subset using conventional name,
/// suffix, underscore, uniXXXX and uXXXXX semantics. The latter are
/// Unicode scalar values, not UTF-16 surrogate pairs. No normalization.
///
/// # Errors
/// Rejects unsupported names, non-ASCII names, excessive lengths,
/// empty components, invalid hex and invalid Unicode scalar values.
pub fn glyph_name_to_unicode(name: &[u8]) -> Result<String, GlyphUnicodeError> {
    if name.len() > MAX_GLYPH_NAME_BYTES {
        return Err(GlyphUnicodeError::NameLimit);
    }
    if name.is_empty() || !name.is_ascii() {
        return Err(GlyphUnicodeError::InvalidName);
    }
    let name = std::str::from_utf8(name).map_err(|_| GlyphUnicodeError::InvalidName)?;
    let base = name
        .split('.')
        .next()
        .ok_or(GlyphUnicodeError::InvalidName)?;
    let mut output = String::new();
    for component in base.split('_') {
        if component.is_empty() {
            return Err(GlyphUnicodeError::InvalidName);
        }
        append_component(component, &mut output)?;
    }
    Ok(output)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontUnicodeError {
    Encoding(FontEncodingError),
    ToUnicodeUnsupported,
    InvalidToUnicode,
    ToUnicodeStream(ClassicContentError),
    ToUnicodeFilter(ContentFilterError),
    ToUnicodeMap(ToUnicodeError),
}

/// Cached Unicode map for one supported simple font.
#[derive(Debug, PartialEq, Eq)]
pub struct SimpleFontUnicode {
    values: [Option<String>; SIMPLE_FONT_CODE_COUNT],
}

impl SimpleFontUnicode {
    #[must_use]
    pub fn unicode(&self, code: u8) -> Option<&str> {
        self.values[usize::from(code)].as_deref()
    }
}

/// Resolve fallback Unicode values only when no explicit ToUnicode map
/// is present. Unrecognized glyph names stay unmapped.
///
/// # Errors
/// Rejects unsupported encodings and explicit ToUnicode maps, which must
/// be parsed separately rather than silently overridden by a fallback.
pub fn read_simple_font_unicode(
    font: &ClassicFontResource,
) -> Result<SimpleFontUnicode, FontUnicodeError> {
    if font
        .dictionary
        .get(b"ToUnicode".as_slice())
        .is_some_and(|value| *value != PdfValue::Null)
    {
        return Err(FontUnicodeError::ToUnicodeUnsupported);
    }
    let encoding = read_simple_font_encoding(font).map_err(FontUnicodeError::Encoding)?;
    Ok(SimpleFontUnicode {
        values: std::array::from_fn(|index| {
            let code = u8::try_from(index).ok()?;
            glyph_name_to_unicode(encoding.glyph_name(code)?).ok()
        }),
    })
}

// @dev-id TO-PDF-UNICODE-002
// Explicit ToUnicode is authoritative, including unmapped slots. A
// malformed or unsupported explicit map never triggers a guessed fallback.
fn read_indexed_font_unicode(
    font: &ClassicFontResource,
    index: &DictionaryIndex<'_>,
    budget: &mut Budget,
) -> Result<SimpleFontUnicode, FontUnicodeError> {
    let reference = match font.dictionary.get(b"ToUnicode".as_slice()) {
        None | Some(PdfValue::Null) => return read_simple_font_unicode(font),
        Some(PdfValue::Reference(reference)) => *reference,
        _ => return Err(FontUnicodeError::InvalidToUnicode),
    };
    let (stream, _) = read_stream(index, reference).map_err(FontUnicodeError::ToUnicodeStream)?;
    if stream.dictionary.contains_key(b"UseCMap".as_slice()) {
        return Err(FontUnicodeError::ToUnicodeUnsupported);
    }
    if stream.bytes.len() > MAX_SIMPLE_CMAP_BYTES {
        return Err(FontUnicodeError::ToUnicodeMap(ToUnicodeError::InputLimit));
    }
    let bytes = decode_stream_bytes(
        &stream.dictionary,
        stream.bytes,
        budget,
        MAX_SIMPLE_CMAP_BYTES,
    )
    .map_err(FontUnicodeError::ToUnicodeFilter)?;
    let map = parse_simple_to_unicode(&bytes).map_err(FontUnicodeError::ToUnicodeMap)?;
    Ok(SimpleFontUnicode {
        values: map.into_values(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnicodePageError {
    Layout(ClassicTextError),
    Font {
        font_index: usize,
        error: FontUnicodeError,
    },
    UnmappedCode {
        glyph_index: usize,
        code: u8,
    },
    OutputLimit,
    AllocationFailed,
}

/// Source-order text with a UTF-8 byte range for every positioned glyph.
/// Ranges may contain multiple Unicode scalars. No reading-order sorting,
/// inferred whitespace, normalization, clipping or visual rendering.
#[derive(Debug, PartialEq)]
pub struct ClassicUnicodePage {
    pub layout: ClassicTextPage,
    pub text: String,
    pub utf8_ranges: Vec<Range<usize>>,
}

// @dev-id TO-PDF-UNICODE-001
/// Extract supported text-only page content with the same positioned glyph
/// sequence as the layout API. Cache each used font map once per page.
/// Resolve explicit ToUnicode streams before the glyph-name fallback.
///
/// # Errors
/// Returns layout, font or unmapped-code errors without partial text.
/// Bounds the complete UTF-8 output and range allocation.
pub fn read_classic_unicode_page(
    envelope: &crate::model::PdfEnvelope,
    page_index: usize,
) -> Result<ClassicUnicodePage, UnicodePageError> {
    let (layout, fonts, index) =
        read_text_page_with_fonts(envelope, page_index).map_err(UnicodePageError::Layout)?;
    let mut maps: Vec<Option<SimpleFontUnicode>> = (0..fonts.fonts.len()).map(|_| None).collect();
    let mut budget = Budget::new();
    let mut text = String::new();
    let mut utf8_ranges = Vec::new();
    utf8_ranges
        .try_reserve_exact(layout.glyphs.len())
        .map_err(|_| UnicodePageError::AllocationFailed)?;
    for (glyph_index, glyph) in layout.glyphs.iter().enumerate() {
        let map = &mut maps[glyph.font_index];
        if map.is_none() {
            *map = Some(
                read_indexed_font_unicode(&fonts.fonts[glyph.font_index], &index, &mut budget).map_err(|error| {
                    UnicodePageError::Font {
                        font_index: glyph.font_index,
                        error,
                    }
                })?,
            );
        }
        let value = map.as_ref().and_then(|map| map.unicode(glyph.code)).ok_or(
            UnicodePageError::UnmappedCode {
                glyph_index,
                code: glyph.code,
            },
        )?;
        let start = text.len();
        if value.len() > MAX_PAGE_UNICODE_BYTES - start {
            return Err(UnicodePageError::OutputLimit);
        }
        text.try_reserve(value.len())
            .map_err(|_| UnicodePageError::AllocationFailed)?;
        text.push_str(value);
        utf8_ranges.push(start..text.len());
    }
    Ok(ClassicUnicodePage {
        layout,
        text,
        utf8_ranges,
    })
}
