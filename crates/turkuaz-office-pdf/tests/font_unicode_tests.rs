// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/font_unicode_tests.rs
// Amac: Glif adi Unicode esleme ve fallback kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Turkish glyphs, predefined coverage and invalid scalars
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    ClassicFontResource, FontUnicodeError, GlyphUnicodeError, PdfDictionary, PdfObjectReference,
    PdfValue, glyph_name_to_unicode, read_simple_font_encoding, read_simple_font_unicode,
};

fn font(encoding: &str) -> ClassicFontResource {
    ClassicFontResource {
        name: b"F1".to_vec(),
        reference: None,
        subtype: b"Type1".to_vec(),
        base_font: None,
        dictionary: PdfDictionary::from([(
            b"Encoding".to_vec(),
            PdfValue::Name(encoding.as_bytes().to_vec()),
        )]),
    }
}

#[test]
fn unicode_maps_turkish_names_and_common_symbols() {
    for (name, expected) in [
        ("Gbreve", "Ğ"),
        ("gbreve", "ğ"),
        ("Idotaccent", "İ"),
        ("dotlessi", "ı"),
        ("Scedilla", "Ş"),
        ("scedilla", "ş"),
        ("Ccedilla", "Ç"),
        ("ccedilla", "ç"),
        ("Odieresis", "Ö"),
        ("odieresis", "ö"),
        ("Udieresis", "Ü"),
        ("udieresis", "ü"),
        ("Euro", "€"),
        ("fi", "\u{fb01}"),
        ("bullet", "•"),
    ] {
        assert_eq!(glyph_name_to_unicode(name.as_bytes()).unwrap(), expected);
    }
}

#[test]
fn unicode_supports_explicit_scalars_suffixes_and_sequences() {
    for (name, expected) in [
        ("uni0041031E", "A\u{031e}"),
        ("uni01300131.alt", "İı"),
        ("u1F600", "\u{1f600}"),
        ("f_i", "fi"),
        ("A_uni011E", "AĞ"),
    ] {
        assert_eq!(glyph_name_to_unicode(name.as_bytes()).unwrap(), expected);
    }
}

#[test]
fn unicode_rejects_invalid_names_surrogates_and_out_of_range_scalars() {
    for name in [
        "",
        ".notdef",
        "A__B",
        "uni123",
        "uni00ff",
        "u110000",
        "uniD800",
        "uniD83DDE00",
    ] {
        assert!(glyph_name_to_unicode(name.as_bytes()).is_err(), "{name}");
    }
    assert_eq!(
        glyph_name_to_unicode(b"customglyph"),
        Err(GlyphUnicodeError::UnknownGlyph)
    );
    assert_eq!(
        glyph_name_to_unicode(&[0xff]),
        Err(GlyphUnicodeError::InvalidName)
    );
    assert_eq!(
        glyph_name_to_unicode(&[b'A'; 128]),
        Err(GlyphUnicodeError::NameLimit)
    );
}

#[test]
fn unicode_covers_every_defined_predefined_encoding_slot() {
    for base in ["WinAnsiEncoding", "MacRomanEncoding"] {
        let font = font(base);
        let encoding = read_simple_font_encoding(&font).unwrap();
        let map = read_simple_font_unicode(&font).unwrap();
        for code in 0..=u8::MAX {
            assert_eq!(
                map.unicode(code).is_some(),
                encoding.glyph_name(code).is_some(),
                "{base}: {code}"
            );
        }
    }
    let map = read_simple_font_unicode(&font("WinAnsiEncoding")).unwrap();
    assert_eq!(map.unicode(160), Some(" "));
    assert_eq!(map.unicode(173), Some("-"));
    assert_eq!(map.unicode(129), Some("•"));
}

#[test]
fn unicode_never_silently_ignores_explicit_to_unicode() {
    let mut font = font("WinAnsiEncoding");
    font.dictionary.insert(
        b"ToUnicode".to_vec(),
        PdfValue::Reference(PdfObjectReference {
            object_number: 5,
            generation: 0,
        }),
    );
    assert_eq!(
        read_simple_font_unicode(&font),
        Err(FontUnicodeError::ToUnicodeUnsupported)
    );
}
