// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/font_encoding_tests.rs
// Amac: PDF basit font kodlama ve Differences sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Explicit glyph-name mappings, Turkish overrides and negative cases
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    ClassicFontResource, FontEncodingError, PdfDictionary, PdfValue, read_simple_font_encoding,
};

fn name(value: &str) -> PdfValue {
    PdfValue::Name(value.as_bytes().to_vec())
}

fn font(subtype: &str, encoding: Option<PdfValue>) -> ClassicFontResource {
    let mut dictionary = PdfDictionary::new();
    if let Some(encoding) = encoding {
        dictionary.insert(b"Encoding".to_vec(), encoding);
    }
    ClassicFontResource {
        name: b"F1".to_vec(),
        reference: None,
        subtype: subtype.as_bytes().to_vec(),
        base_font: None,
        dictionary,
    }
}

fn differences(items: Vec<PdfValue>) -> PdfValue {
    PdfValue::Dictionary(PdfDictionary::from([
        (b"BaseEncoding".to_vec(), name("WinAnsiEncoding")),
        (b"Differences".to_vec(), PdfValue::Array(items)),
    ]))
}

#[test]
fn win_ansi_maps_pdf_slots_not_raw_windows_code_page() {
    let encoding =
        read_simple_font_encoding(&font("Type1", Some(name("WinAnsiEncoding")))).unwrap();
    for (code, expected) in [
        (32, "space"),
        (65, "A"),
        (127, "bullet"),
        (128, "Euro"),
        (129, "bullet"),
        (160, "space"),
        (173, "hyphen"),
        (255, "ydieresis"),
    ] {
        assert_eq!(encoding.glyph_name(code), Some(expected.as_bytes()));
    }
    assert_eq!(encoding.glyph_name(0), None);
    assert_eq!(encoding.glyph_name(31), None);
}

#[test]
fn mac_roman_preserves_pdf_subset_and_distinct_high_slots() {
    let encoding =
        read_simple_font_encoding(&font("TrueType", Some(name("MacRomanEncoding")))).unwrap();
    assert_eq!(encoding.glyph_name(127), None);
    assert_eq!(encoding.glyph_name(128), Some(b"Adieresis".as_slice()));
    assert_eq!(encoding.glyph_name(0x9a), Some(b"odieresis".as_slice()));
    assert_eq!(encoding.glyph_name(0x9f), Some(b"udieresis".as_slice()));
    assert_eq!(encoding.glyph_name(0xa0), Some(b"dagger".as_slice()));
    assert_eq!(encoding.glyph_name(0xad), None);
    assert_eq!(encoding.glyph_name(0xde), Some(b"fi".as_slice()));
    assert_eq!(encoding.glyph_name(0xff), Some(b"caron".as_slice()));
}

#[test]
fn differences_can_override_turkish_glyph_names_and_undefine_slots() {
    let encoding = read_simple_font_encoding(&font(
        "Type1",
        Some(differences(vec![
            PdfValue::Integer(208),
            name("Gbreve"),
            PdfValue::Integer(221),
            name("Idotaccent"),
            PdfValue::Integer(222),
            name("Scedilla"),
            PdfValue::Integer(240),
            name("gbreve"),
            PdfValue::Integer(253),
            name("dotlessi"),
            name("scedilla"),
            PdfValue::Integer(65),
            name(".notdef"),
        ])),
    ))
    .unwrap();
    for (code, expected) in [
        (208, "Gbreve"),
        (221, "Idotaccent"),
        (222, "Scedilla"),
        (240, "gbreve"),
        (253, "dotlessi"),
        (254, "scedilla"),
        (66, "B"),
    ] {
        assert_eq!(encoding.glyph_name(code), Some(expected.as_bytes()));
    }
    assert_eq!(encoding.glyph_name(65), None);
}

#[test]
fn differences_reject_invalid_sequences_without_wrapping_or_duplicates() {
    for items in [
        vec![name("A")],
        vec![PdfValue::Integer(-1), name("A")],
        vec![PdfValue::Integer(256), name("A")],
        vec![PdfValue::Integer(255), name("A"), name("B")],
        vec![PdfValue::Integer(1)],
        vec![PdfValue::Integer(1), PdfValue::Integer(2), name("A")],
        vec![
            PdfValue::Integer(1),
            name("A"),
            PdfValue::Integer(1),
            name("B"),
        ],
        vec![PdfValue::Integer(1), PdfValue::Null],
    ] {
        assert_eq!(
            read_simple_font_encoding(&font("Type1", Some(differences(items)))),
            Err(FontEncodingError::InvalidDifferences)
        );
    }
}

#[test]
fn rejects_unknown_encodings_and_implicit_font_defaults() {
    assert_eq!(
        read_simple_font_encoding(&font("Type1", None)),
        Err(FontEncodingError::MissingEncoding)
    );
    assert_eq!(
        read_simple_font_encoding(&font("Type0", Some(name("Identity-H")))),
        Err(FontEncodingError::UnsupportedFont)
    );
    assert_eq!(
        read_simple_font_encoding(&font("Type1", Some(name("MacExpertEncoding")))),
        Err(FontEncodingError::UnsupportedEncoding)
    );
    assert_eq!(
        read_simple_font_encoding(&font(
            "Type1",
            Some(PdfValue::Dictionary(PdfDictionary::new()))
        )),
        Err(FontEncodingError::InvalidEncoding)
    );
}

#[test]
fn bounds_differences_count_and_glyph_name_bytes() {
    let items = (0..513).map(|_| PdfValue::Integer(0)).collect();
    assert_eq!(
        read_simple_font_encoding(&font("Type1", Some(differences(items)))),
        Err(FontEncodingError::DifferenceLimit)
    );
    let items = vec![PdfValue::Integer(0), PdfValue::Name(vec![b'A'; 128])];
    assert_eq!(
        read_simple_font_encoding(&font("Type1", Some(differences(items)))),
        Err(FontEncodingError::GlyphNameLimit)
    );
}
