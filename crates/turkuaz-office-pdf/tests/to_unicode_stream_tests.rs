// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/to_unicode_stream_tests.rs
// Amac: ToUnicode PDF akisi ve konumlu metin entegrasyonunu dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Explicit precedence, Flate, reference and resource limits
// Bagimli Oldugu Katman: Test -> Service

use std::fmt::Write as _;
use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};
use turkuaz_office_pdf::{
    ClassicCatalogError, ClassicContentError, ContentFilterError, FontUnicodeError, PdfEnvelope,
    PdfObjectReference, ToUnicodeError, UnicodePageError, read_classic_unicode_page,
    read_pdf_envelope,
};

const CMAP: &[u8] = b"begincmap 1 begincodespacerange <00> <FF> endcodespacerange 2 beginbfchar <41> <011E> <42> <00660069> endbfchar endcmap";

fn stream(payload: &[u8], extra: &str) -> Vec<u8> {
    let mut bytes = format!("<< /Length {} {extra} >>\nstream\n", payload.len()).into_bytes();
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(b"\nendstream\nendobj\n");
    bytes
}

fn fixture(font_entry: &str, map: &[u8], extra: &str, content: &[u8]) -> PdfEnvelope {
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 << /Subtype /Type1 /FirstChar 65 /LastChar 66 /Widths [500 600] /Encoding /WinAnsiEncoding {font_entry} >> >> >> >>\nendobj\n"
    );
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n".to_vec(),
        page.into_bytes(),
        stream(content, ""),
        stream(map, extra),
    ];
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut records = String::from("0 6\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(records, "{:010} 00000 n ", body.len()).unwrap();
        body.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let offset = body.len();
    body.extend_from_slice(
        format!("xref\n{records}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n")
            .as_bytes(),
    );
    read_pdf_envelope(body.as_slice()).unwrap()
}

fn compressed(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

const CONTENT: &[u8] = b"BT /F1 10 Tf (AB) Tj ET";

#[test]
fn explicit_to_unicode_overrides_encoding_and_preserves_positions() {
    let pdf = fixture("/ToUnicode 5 0 R", CMAP, "", CONTENT);
    let page = read_classic_unicode_page(&pdf, 0).unwrap();
    assert_eq!(page.text, "Ğfi");
    assert_eq!(page.utf8_ranges, [0..2, 2..4]);
    assert_eq!(page.layout.glyphs[1].matrix.0[4], 5.0);
}

#[test]
fn flate_to_unicode_uses_the_existing_filter_pipeline() {
    let map = compressed(CMAP);
    let pdf = fixture("/ToUnicode 5 0 R", &map, "/Filter /FlateDecode", CONTENT);
    assert_eq!(read_classic_unicode_page(&pdf, 0).unwrap().text, "Ğfi");
}

#[test]
fn absent_and_null_maps_use_the_original_fallback() {
    for entry in ["", "/ToUnicode null"] {
        let pdf = fixture(entry, b"not used", "", CONTENT);
        assert_eq!(read_classic_unicode_page(&pdf, 0).unwrap().text, "AB");
    }
}

#[test]
fn partial_explicit_map_does_not_guess_missing_code() {
    let map = b"begincmap 1 begincodespacerange <00> <FF> endcodespacerange 1 beginbfchar <41> <011E> endbfchar endcmap";
    let pdf = fixture("/ToUnicode 5 0 R", map, "", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::UnmappedCode {
            glyph_index: 1,
            code: 66
        })
    );
}

#[test]
fn invalid_explicit_map_and_reference_fail_closed() {
    let pdf = fixture("/ToUnicode 5 0 R", b"malformed", "", CONTENT);
    assert!(matches!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            error: FontUnicodeError::ToUnicodeMap(_),
            ..
        })
    ));
    let pdf = fixture("/ToUnicode 5 1 R", CMAP, "", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::ToUnicodeStream(ClassicContentError::Object(
                ClassicCatalogError::InvalidReference(PdfObjectReference {
                    object_number: 5,
                    generation: 1
                })
            ))
        })
    );
    let pdf = fixture("/ToUnicode /Identity-H", CMAP, "", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::InvalidToUnicode
        })
    );
}

#[test]
fn cmap_resource_rejects_external_and_inherited_maps() {
    let pdf = fixture("/ToUnicode 5 0 R", CMAP, "/F /external", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::ToUnicodeStream(ClassicContentError::ExternalStream(
                PdfObjectReference {
                    object_number: 5,
                    generation: 0
                }
            ))
        })
    );
    let pdf = fixture("/ToUnicode 5 0 R", CMAP, "/UseCMap /Identity-H", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::ToUnicodeUnsupported
        })
    );
}

#[test]
fn cmap_resource_bounds_raw_and_decompressed_output() {
    let large = vec![b' '; 256 * 1024 + 1];
    let pdf = fixture("/ToUnicode 5 0 R", &large, "", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::ToUnicodeMap(ToUnicodeError::InputLimit)
        })
    );
    let map = compressed(&large);
    let pdf = fixture("/ToUnicode 5 0 R", &map, "/Filter /FlateDecode", CONTENT);
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            font_index: 0,
            error: FontUnicodeError::ToUnicodeFilter(ContentFilterError::OutputLimit)
        })
    );
}

#[test]
fn cmap_filter_error_does_not_fall_back() {
    let pdf = fixture(
        "/ToUnicode 5 0 R",
        b"not zlib",
        "/Filter /FlateDecode",
        CONTENT,
    );
    assert!(matches!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::Font {
            error: FontUnicodeError::ToUnicodeFilter(_),
            ..
        })
    ));
}
