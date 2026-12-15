// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/font_encoding.rs
// Amac: Basit font karakter kodlarini sinirli glif adlarina esler
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Explicit PDF WinAnsi/MacRoman and Differences; no Unicode guess
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_FONT_DIFFERENCE_ITEMS, MAX_GLYPH_NAME_BYTES};
use crate::font_resources::ClassicFontResource;
use crate::model::PdfValue;

const CODE_COUNT: usize = 256;
const ASCII_START: usize = 32;
const HIGH_START: usize = 128;
const UNDEFINED: &str = "-";

// PDF predefined encoding tables, expressed as glyph names (not platform
// code pages). Each row starts at the next 16-code boundary. In particular,
// WinAnsi uses bullet in otherwise undefined high-byte positions and
// space/hyphen for 0xA0/0xAD. MacRoman is the PDF subset.
const ASCII: [&str; 6] = [
    "space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash",
    "zero one two three four five six seven eight nine colon semicolon less equal greater question",
    "at A B C D E F G H I J K L M N O",
    "P Q R S T U V W X Y Z bracketleft backslash bracketright asciicircum underscore",
    "grave a b c d e f g h i j k l m n o",
    "p q r s t u v w x y z braceleft bar braceright asciitilde -",
];
const WIN_ANSI: [&str; 8] = [
    "Euro bullet quotesinglbase florin quotedblbase ellipsis dagger daggerdbl circumflex perthousand Scaron guilsinglleft OE bullet Zcaron bullet",
    "bullet quoteleft quoteright quotedblleft quotedblright bullet endash emdash tilde trademark scaron guilsinglright oe bullet zcaron Ydieresis",
    "space exclamdown cent sterling currency yen brokenbar section dieresis copyright ordfeminine guillemotleft logicalnot hyphen registered macron",
    "degree plusminus twosuperior threesuperior acute mu paragraph periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters questiondown",
    "Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex Edieresis Igrave Iacute Icircumflex Idieresis",
    "Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls",
    "agrave aacute acircumflex atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex idieresis",
    "eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex udieresis yacute thorn ydieresis",
];
const MAC_ROMAN: [&str; 8] = [
    "Adieresis Aring Ccedilla Eacute Ntilde Odieresis Udieresis aacute agrave acircumflex adieresis atilde aring ccedilla eacute egrave",
    "ecircumflex edieresis iacute igrave icircumflex idieresis ntilde oacute ograve ocircumflex odieresis otilde uacute ugrave ucircumflex udieresis",
    "dagger degree cent sterling section bullet paragraph germandbls registered copyright trademark acute dieresis - AE Oslash",
    "- plusminus - - yen mu - - - - - ordfeminine ordmasculine - ae oslash",
    "questiondown exclamdown logicalnot - florin - - guillemotleft guillemotright ellipsis space Agrave Atilde Otilde OE oe",
    "endash emdash quotedblleft quotedblright quoteleft quoteright divide - ydieresis Ydieresis fraction currency guilsinglleft guilsinglright fi fl",
    "daggerdbl periodcentered quotesinglbase quotedblbase perthousand Acircumflex Ecircumflex Aacute Edieresis Egrave Iacute Icircumflex Idieresis Igrave Oacute Ocircumflex",
    "- Ograve Uacute Ucircumflex Ugrave dotlessi circumflex tilde macron breve dotaccent ring cedilla hungarumlaut ogonek caron",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontEncodingError {
    UnsupportedFont,
    MissingEncoding,
    UnsupportedEncoding,
    InvalidEncoding,
    InvalidDifferences,
    DifferenceLimit,
    GlyphNameLimit,
}

/// One-byte character code to inert glyph-name mapping. Undefined slots
/// and explicit .notdef entries are absent, not guessed as Unicode.
#[derive(Debug, PartialEq, Eq)]
pub struct SimpleFontEncoding {
    names: [Option<Vec<u8>>; CODE_COUNT],
}

impl SimpleFontEncoding {
    #[must_use]
    pub fn glyph_name(&self, code: u8) -> Option<&[u8]> {
        self.names[usize::from(code)].as_deref()
    }

    fn apply_rows(&mut self, start: usize, rows: &[&str]) {
        for (slot, name) in self.names[start..]
            .iter_mut()
            .zip(rows.iter().flat_map(|row| row.split_ascii_whitespace()))
        {
            *slot = (name != UNDEFINED).then(|| name.as_bytes().to_vec());
        }
    }

    fn predefined(name: &[u8]) -> Result<Self, FontEncodingError> {
        let high = match name {
            b"WinAnsiEncoding" => &WIN_ANSI,
            b"MacRomanEncoding" => &MAC_ROMAN,
            _ => return Err(FontEncodingError::UnsupportedEncoding),
        };
        let mut encoding = Self {
            names: std::array::from_fn(|_| None),
        };
        encoding.apply_rows(ASCII_START, &ASCII);
        encoding.apply_rows(HIGH_START, high);
        if name == b"WinAnsiEncoding" {
            encoding.names[127] = Some(b"bullet".to_vec());
        }
        Ok(encoding)
    }

    // @dev-id TO-PDF-ENC-001
    // Difference integers reset the byte code; names consume consecutive
    // slots. Never wrap at 255, or allocate from an untrusted code.
    fn apply_differences(&mut self, value: &PdfValue) -> Result<(), FontEncodingError> {
        let PdfValue::Array(items) = value else {
            return Err(FontEncodingError::InvalidDifferences);
        };
        if items.len() > MAX_FONT_DIFFERENCE_ITEMS {
            return Err(FontEncodingError::DifferenceLimit);
        }
        let mut next = None;
        let mut pending_name = false;
        let mut assigned = [false; CODE_COUNT];
        for item in items {
            match item {
                PdfValue::Integer(code) => {
                    if pending_name {
                        return Err(FontEncodingError::InvalidDifferences);
                    }
                    next = Some(usize::from(
                        u8::try_from(*code).map_err(|_| FontEncodingError::InvalidDifferences)?,
                    ));
                    pending_name = true;
                }
                PdfValue::Name(name) => {
                    let code = next.ok_or(FontEncodingError::InvalidDifferences)?;
                    if code >= CODE_COUNT || assigned[code] || name.is_empty() {
                        return Err(FontEncodingError::InvalidDifferences);
                    }
                    if name.len() > MAX_GLYPH_NAME_BYTES {
                        return Err(FontEncodingError::GlyphNameLimit);
                    }
                    assigned[code] = true;
                    self.names[code] = (name.as_slice() != b".notdef").then(|| name.clone());
                    next = Some(code + 1);
                    pending_name = false;
                }
                _ => return Err(FontEncodingError::InvalidDifferences),
            }
        }
        if pending_name {
            return Err(FontEncodingError::InvalidDifferences);
        }
        Ok(())
    }
}

/// Resolves explicit WinAnsi/MacRoman encodings for Type1 and TrueType
/// simple fonts, optionally with a direct Encoding dictionary and
/// Differences. Font built-in defaults, indirect Encoding dictionaries,
/// composite fonts, MacExpert, glyph outlines and ToUnicode are not resolved.
/// This API deliberately does not claim Unicode extraction or renderability.
///
/// # Errors
/// Rejects unsupported or missing encodings, invalid dictionary shapes,
/// ambiguous duplicate Differences and out-of-range codes/names.
pub fn read_simple_font_encoding(
    font: &ClassicFontResource,
) -> Result<SimpleFontEncoding, FontEncodingError> {
    if !matches!(font.subtype.as_slice(), b"Type1" | b"TrueType") {
        return Err(FontEncodingError::UnsupportedFont);
    }
    match font.dictionary.get(b"Encoding".as_slice()) {
        None | Some(PdfValue::Null) => Err(FontEncodingError::MissingEncoding),
        Some(PdfValue::Name(name)) => SimpleFontEncoding::predefined(name),
        Some(PdfValue::Dictionary(dictionary)) => {
            if dictionary
                .get(b"Type".as_slice())
                .is_some_and(|kind| !matches!(kind, PdfValue::Name(name) if name == b"Encoding"))
            {
                return Err(FontEncodingError::InvalidEncoding);
            }
            let Some(PdfValue::Name(base)) = dictionary.get(b"BaseEncoding".as_slice()) else {
                return Err(FontEncodingError::InvalidEncoding);
            };
            let mut encoding = SimpleFontEncoding::predefined(base)?;
            if let Some(differences) = dictionary.get(b"Differences".as_slice()) {
                encoding.apply_differences(differences)?;
            }
            Ok(encoding)
        }
        Some(PdfValue::Reference(_)) => Err(FontEncodingError::UnsupportedEncoding),
        _ => Err(FontEncodingError::InvalidEncoding),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predefined_rows_have_exact_slot_counts() {
        for row in ASCII.iter().chain(&WIN_ANSI).chain(&MAC_ROMAN) {
            assert_eq!(row.split_ascii_whitespace().count(), 16);
        }
    }
}
