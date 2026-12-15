// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_metrics_tests.rs
// Amac: TrueType yatay metrik ve tablo sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic hhea/hmtx and integrated sfnt fixtures
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    TrueTypeHorizontalMetric, TrueTypeMetricsError, parse_truetype_horizontal_metrics,
    read_truetype_face, read_truetype_horizontal_metrics,
};

fn header(count: u16, max: u16) -> [u8; 36] {
    let mut bytes = [0; 36];
    bytes[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&800i16.to_be_bytes());
    bytes[6..8].copy_from_slice(&(-200i16).to_be_bytes());
    bytes[8..10].copy_from_slice(&(-20i16).to_be_bytes());
    bytes[10..12].copy_from_slice(&max.to_be_bytes());
    bytes[12..14].copy_from_slice(&(-30i16).to_be_bytes());
    bytes[18..20].copy_from_slice(&1i16.to_be_bytes());
    bytes[34..36].copy_from_slice(&count.to_be_bytes());
    bytes
}

fn table() -> [u8; 12] {
    // Two explicit records and two trailing signed bearings.
    [0x01, 0xf4, 0xff, 0xe2, 0x02, 0x58, 0, 20, 0xff, 0xff, 0, 0]
}

#[test]
fn horizontal_metrics_preserve_signed_header_and_bearings() {
    let bytes = table();
    let metrics = parse_truetype_horizontal_metrics(&header(2, 600), &bytes, 4).unwrap();
    let h = metrics.header();
    assert_eq!((h.ascender, h.descender, h.line_gap), (800, -200, -20));
    assert_eq!(h.min_left_side_bearing, -30);
    assert_eq!(h.caret_slope_rise, 1);
    assert_eq!(metrics.glyph_count(), 4);
    assert_eq!(
        metrics.glyph_metric(0).unwrap(),
        TrueTypeHorizontalMetric {
            advance_width: 500,
            left_side_bearing: -30
        }
    );
    assert_eq!(
        metrics.glyph_metric(1).unwrap(),
        TrueTypeHorizontalMetric {
            advance_width: 600,
            left_side_bearing: 20
        }
    );
}

#[test]
fn horizontal_metrics_reuse_last_advance_without_reusing_bearing() {
    let bytes = table();
    let metrics = parse_truetype_horizontal_metrics(&header(2, 600), &bytes, 4).unwrap();
    assert_eq!(
        metrics.glyph_metric(2).unwrap(),
        TrueTypeHorizontalMetric {
            advance_width: 600,
            left_side_bearing: -1
        }
    );
    assert_eq!(
        metrics.glyph_metric(3).unwrap(),
        TrueTypeHorizontalMetric {
            advance_width: 600,
            left_side_bearing: 0
        }
    );
    assert_eq!(
        metrics.glyph_metric(4),
        Err(TrueTypeMetricsError::GlyphOutOfRange)
    );
    assert_eq!(
        metrics.glyph_metric(u16::MAX),
        Err(TrueTypeMetricsError::GlyphOutOfRange)
    );
}

#[test]
fn horizontal_metrics_allow_zero_width_and_all_explicit_records() {
    let bytes = [0, 0, 0, 0, 0, 42, 0xff, 0xff];
    let metrics = parse_truetype_horizontal_metrics(&header(2, 42), &bytes, 2).unwrap();
    assert_eq!(metrics.glyph_metric(0).unwrap().advance_width, 0);
    assert_eq!(metrics.glyph_metric(1).unwrap().advance_width, 42);
    assert_eq!(metrics.glyph_metric(1).unwrap().left_side_bearing, -1);
}

#[test]
fn horizontal_metrics_reject_invalid_header_shape_and_format() {
    let bytes = table();
    assert_eq!(
        parse_truetype_horizontal_metrics(&header(2, 600)[..35], &bytes, 4),
        Err(TrueTypeMetricsError::InvalidHeaderLength)
    );
    let mut h = header(2, 600);
    h[3] = 1;
    assert_eq!(
        parse_truetype_horizontal_metrics(&h, &bytes, 4),
        Err(TrueTypeMetricsError::UnsupportedVersion)
    );
    h[3] = 0;
    h[31] = 1;
    assert_eq!(
        parse_truetype_horizontal_metrics(&h, &bytes, 4),
        Err(TrueTypeMetricsError::InvalidReservedField)
    );
    h[31] = 0;
    h[33] = 1;
    assert_eq!(
        parse_truetype_horizontal_metrics(&h, &bytes, 4),
        Err(TrueTypeMetricsError::UnsupportedMetricFormat)
    );
}

#[test]
fn horizontal_metrics_reject_inconsistent_counts_and_table_lengths() {
    let bytes = table();
    assert_eq!(
        parse_truetype_horizontal_metrics(&header(2, 600), &bytes, 0),
        Err(TrueTypeMetricsError::InvalidGlyphCount)
    );
    for count in [0, 5, u16::MAX] {
        assert_eq!(
            parse_truetype_horizontal_metrics(&header(count, 600), &bytes, 4),
            Err(TrueTypeMetricsError::InvalidMetricCount)
        );
    }
    for length in [0, 11, 13] {
        assert_eq!(
            parse_truetype_horizontal_metrics(&header(2, 600), &vec![0; length], 4),
            Err(TrueTypeMetricsError::InvalidMetricsLength)
        );
    }
}

#[test]
fn horizontal_metrics_check_maximum_advance() {
    for max in [599, 601] {
        assert_eq!(
            parse_truetype_horizontal_metrics(&header(2, max), &table(), 4),
            Err(TrueTypeMetricsError::InvalidAdvanceMaximum)
        );
    }
}

fn sfnt(include_metrics: bool) -> Vec<u8> {
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut maxp = vec![0; 32];
    maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&4u16.to_be_bytes());
    let mut tables = vec![(*b"glyf", vec![]), (*b"head", head)];
    if include_metrics {
        tables.push((*b"hhea", header(2, 600).to_vec()));
        tables.push((*b"hmtx", table().to_vec()));
    }
    tables.push((*b"loca", vec![0; 10]));
    tables.push((*b"maxp", maxp));
    let mut bytes = vec![0; 12 + 16 * tables.len()];
    bytes[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&u16::try_from(tables.len()).unwrap().to_be_bytes());
    for (index, (tag, data)) in tables.into_iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let start = 12 + index * 16;
        let offset = u32::try_from(bytes.len()).unwrap();
        bytes[start..start + 4].copy_from_slice(&tag);
        bytes[start + 8..start + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[start + 12..start + 16]
            .copy_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        bytes.extend_from_slice(&data);
    }
    bytes
}

#[test]
fn horizontal_metrics_use_same_face_glyph_count() {
    let bytes = sfnt(true);
    let face = read_truetype_face(&bytes).unwrap();
    let metrics = read_truetype_horizontal_metrics(&face).unwrap();
    assert_eq!(metrics.glyph_count(), face.profile().glyph_count);
    assert_eq!(metrics.glyph_metric(3).unwrap().advance_width, 600);
}

#[test]
fn horizontal_metrics_reject_missing_tables_without_guessing() {
    let bytes = sfnt(false);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(
        read_truetype_horizontal_metrics(&face),
        Err(TrueTypeMetricsError::MissingTable(*b"hhea"))
    );
}
