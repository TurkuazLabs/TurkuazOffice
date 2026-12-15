// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/font_metrics_tests.rs
// Amac: Basit font metriklerini ve yatay ilerleme kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Explicit widths, zero widths, missing widths and reference validation
// Bagimli Oldugu Katman: Test -> Service

use std::fmt::Write;

use turkuaz_office_pdf::{
    ClassicCatalogError, ClassicFontResource, FontMetricsError, PdfDictionary, PdfObjectReference,
    PdfValue, read_classic_page_font_metrics, read_pdf_envelope, read_simple_font_metrics,
};

fn font(first: i64, last: i64, widths: Vec<PdfValue>) -> ClassicFontResource {
    ClassicFontResource {
        name: b"F1".to_vec(),
        reference: None,
        subtype: b"Type1".to_vec(),
        base_font: None,
        dictionary: PdfDictionary::from([
            (b"FirstChar".to_vec(), PdfValue::Integer(first)),
            (b"LastChar".to_vec(), PdfValue::Integer(last)),
            (b"Widths".to_vec(), PdfValue::Array(widths)),
        ]),
    }
}

fn descriptor(font: &mut ClassicFontResource, width: PdfValue) {
    font.dictionary.insert(
        b"FontDescriptor".to_vec(),
        PdfValue::Dictionary(PdfDictionary::from([(b"MissingWidth".to_vec(), width)])),
    );
}

#[test]
fn metrics_preserve_explicit_zero_fractional_and_missing_widths() {
    let mut font = font(
        65,
        67,
        vec![
            PdfValue::Integer(600),
            PdfValue::Integer(0),
            PdfValue::Real("512.5".into()),
        ],
    );
    descriptor(&mut font, PdfValue::Integer(250));
    let metrics = read_simple_font_metrics(&font).unwrap();
    assert_eq!(metrics.explicit_width(65), Some(600.0));
    assert_eq!(metrics.explicit_width(66), Some(0.0));
    assert_eq!(metrics.explicit_width(67), Some(512.5));
    assert_eq!(metrics.explicit_width(64), None);
    assert_eq!(metrics.width(64), 250.0);
    assert_eq!(metrics.width(66), 0.0);
    assert_eq!(metrics.missing_width(), 250.0);
}

#[test]
fn metrics_default_missing_width_to_zero_and_accept_boundary_codes() {
    let font = font(255, 255, vec![PdfValue::Integer(800)]);
    let metrics = read_simple_font_metrics(&font).unwrap();
    assert_eq!(metrics.width(255), 800.0);
    assert_eq!(metrics.width(0), 0.0);
}

#[test]
fn metrics_reject_invalid_ranges_and_array_lengths() {
    for (first, last, expected) in [
        (-1, 1, FontMetricsError::InvalidRange),
        (0, 256, FontMetricsError::InvalidRange),
        (2, 1, FontMetricsError::InvalidRange),
        (0, 1, FontMetricsError::InvalidWidths),
    ] {
        let font = font(first, last, vec![PdfValue::Integer(600)]);
        assert_eq!(read_simple_font_metrics(&font), Err(expected));
    }
    let font = font(0, 0, vec![PdfValue::Integer(600), PdfValue::Integer(600)]);
    assert_eq!(
        read_simple_font_metrics(&font),
        Err(FontMetricsError::InvalidWidths)
    );
}

#[test]
fn metrics_reject_negative_non_numeric_and_excessive_values() {
    for value in [
        PdfValue::Integer(-1),
        PdfValue::Integer(1_000_000_001),
        PdfValue::Real("NaN".into()),
        PdfValue::Null,
    ] {
        let font = font(65, 65, vec![value]);
        assert_eq!(
            read_simple_font_metrics(&font),
            Err(FontMetricsError::InvalidMetric)
        );
    }
    let mut font = font(65, 65, vec![PdfValue::Integer(500)]);
    descriptor(&mut font, PdfValue::Integer(-1));
    assert_eq!(
        read_simple_font_metrics(&font),
        Err(FontMetricsError::InvalidMetric)
    );
}

#[test]
fn metrics_advance_applies_character_word_spacing_and_scaling() {
    let mut font = font(32, 32, vec![PdfValue::Integer(500)]);
    descriptor(&mut font, PdfValue::Integer(500));
    let metrics = read_simple_font_metrics(&font).unwrap();
    assert_eq!(
        metrics.horizontal_advance(32, 20.0, 1.0, 3.0, 50.0),
        Ok(7.0)
    );
    assert_eq!(
        metrics.horizontal_advance(65, 20.0, 1.0, 3.0, 50.0),
        Ok(5.5)
    );
    assert_eq!(
        metrics.horizontal_advance(160, 20.0, 1.0, 3.0, 50.0),
        Ok(5.5)
    );
    assert_eq!(
        metrics.horizontal_advance(32, 20.0, 1.0, 3.0, -100.0),
        Ok(-14.0)
    );
    assert_eq!(
        metrics.horizontal_advance(32, f64::NAN, 0.0, 0.0, 100.0),
        Err(FontMetricsError::NumericLimit)
    );
    assert_eq!(
        metrics.horizontal_advance(32, 1.0e9, 0.0, 0.0, 1.0e9),
        Err(FontMetricsError::NumericLimit)
    );
}

#[test]
fn metrics_reject_implicit_widths_and_unsupported_font_subtypes() {
    let mut font = font(65, 65, vec![PdfValue::Integer(600)]);
    let _ = font.dictionary.remove(b"Widths".as_slice());
    assert_eq!(
        read_simple_font_metrics(&font),
        Err(FontMetricsError::MissingWidths)
    );
    font.subtype = b"Type0".to_vec();
    assert_eq!(
        read_simple_font_metrics(&font),
        Err(FontMetricsError::UnsupportedFont)
    );
}

fn fixture(generation: u16) -> Vec<u8> {
    let font = format!(
        "<< /Type /Font /Subtype /TrueType /FirstChar 65 /LastChar 65 /Widths [600] /FontDescriptor 5 {generation} R >>\nendobj\n"
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n",
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> >>\nendobj\n",
        &font,
        "<< /Type /FontDescriptor /MissingWidth 300 >>\nendobj\n",
    ];
    let mut body = String::from("%PDF-1.7\n");
    let mut xref = String::from("0 6\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(xref, "{:010} 00000 n ", body.len()).unwrap();
        writeln!(body, "{} 0 obj", index + 1).unwrap();
        body.push_str(object);
    }
    let offset = body.len();
    write!(
        body,
        "xref\n{xref}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n"
    )
    .unwrap();
    body.into_bytes()
}

#[test]
fn page_metrics_resolve_indirect_descriptor_in_same_envelope() {
    let bytes = fixture(0);
    let pdf = read_pdf_envelope(bytes.as_slice()).unwrap();
    let metrics = read_classic_page_font_metrics(&pdf, 0, b"F1").unwrap();
    assert_eq!(metrics.width(65), 600.0);
    assert_eq!(metrics.width(66), 300.0);
    assert_eq!(
        read_classic_page_font_metrics(&pdf, 0, b"F2"),
        Err(FontMetricsError::UnknownFont)
    );
    let fonts = turkuaz_office_pdf::read_classic_page_fonts(&pdf, 0).unwrap();
    assert_eq!(
        read_simple_font_metrics(&fonts.fonts[0]),
        Err(FontMetricsError::UnsupportedDescriptor)
    );
}

#[test]
fn page_metrics_reject_descriptor_generation_mismatch() {
    let bytes = fixture(1);
    let pdf = read_pdf_envelope(bytes.as_slice()).unwrap();
    assert_eq!(
        read_classic_page_font_metrics(&pdf, 0, b"F1"),
        Err(FontMetricsError::Object(
            ClassicCatalogError::InvalidReference(PdfObjectReference {
                object_number: 5,
                generation: 1
            })
        ))
    );
}
