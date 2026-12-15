// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_cmap_tests.rs
// Amac: Unicode TrueType cmap esleme ve sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic format 4 and format 12 tables
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{TrueTypeCmapError, TrueTypeCmapFormat, parse_truetype_cmap};

fn push16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn table(records: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = vec![0; 4 + 8 * records.len()];
    bytes[2..4].copy_from_slice(&u16::try_from(records.len()).unwrap().to_be_bytes());
    for (index, (platform, encoding, subtable)) in records.iter().enumerate() {
        let start = 4 + index * 8;
        let offset = u32::try_from(bytes.len()).unwrap();
        bytes[start..start + 2].copy_from_slice(&platform.to_be_bytes());
        bytes[start + 2..start + 4].copy_from_slice(&encoding.to_be_bytes());
        bytes[start + 4..start + 8].copy_from_slice(&offset.to_be_bytes());
        bytes.extend_from_slice(subtable);
    }
    bytes
}

fn bmp() -> Vec<u8> {
    // A..C -> 1..3; Turkish Gbreve through glyph array -> 7, missing.
    // Sentinel -> 0. Range offset is relative to its own word.
    let mut bytes = Vec::new();
    for value in [
        4, 44, 0, 6, 0, 0, 0, 67, 0x011f, 0xffff, 0, 65, 0x011e, 0xffff, 0xffc0, 2, 1, 0, 4, 0, 5,
        0,
    ] {
        push16(&mut bytes, value);
    }
    bytes
}

fn full(groups: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    push16(&mut bytes, 12);
    push16(&mut bytes, 0);
    push32(&mut bytes, u32::try_from(16 + groups.len() * 12).unwrap());
    push32(&mut bytes, 0);
    push32(&mut bytes, u32::try_from(groups.len()).unwrap());
    for &(first, last, glyph) in groups {
        push32(&mut bytes, first);
        push32(&mut bytes, last);
        push32(&mut bytes, glyph);
    }
    bytes
}

#[test]
fn format4_maps_delta_and_relative_array_offsets() {
    let bytes = table(&[(3, 1, bmp())]);
    let map = parse_truetype_cmap(&bytes, 10).unwrap();
    assert_eq!(map.format(), TrueTypeCmapFormat::Bmp);
    assert_eq!(map.glyph_id('A'), Some(1));
    assert_eq!(map.glyph_id('C'), Some(3));
    assert_eq!(map.glyph_id('Ğ'), Some(7));
    assert_eq!(map.glyph_id('ğ'), None);
    assert_eq!(map.glyph_id('D'), None);
    assert_eq!(map.glyph_id('\u{ffff}'), None);
    assert_eq!(map.glyph_id('\u{1f600}'), None);
}

#[test]
fn format12_maps_bmp_and_supplementary_ranges() {
    let bytes = table(&[(3, 10, full(&[(0x130, 0x131, 4), (0x1f600, 0x1f602, 7)]))]);
    let map = parse_truetype_cmap(&bytes, 10).unwrap();
    assert_eq!(map.format(), TrueTypeCmapFormat::FullUnicode);
    assert_eq!(map.glyph_id('İ'), Some(4));
    assert_eq!(map.glyph_id('ı'), Some(5));
    assert_eq!(map.glyph_id('\u{1f602}'), Some(9));
    assert_eq!(map.glyph_id('A'), None);
}

#[test]
fn full_unicode_has_precedence_without_silent_fallback() {
    let bytes = table(&[(3, 1, bmp()), (0, 4, full(&[(65, 65, 8)]))]);
    let map = parse_truetype_cmap(&bytes, 10).unwrap();
    assert_eq!(map.glyph_id('A'), Some(8));
    assert_eq!(map.glyph_id('B'), None);
    let bytes = table(&[(3, 1, bmp()), (3, 10, full(&[(65, 65, 10)]))]);
    assert_eq!(
        parse_truetype_cmap(&bytes, 10),
        Err(TrueTypeCmapError::InvalidGlyphId)
    );
}

#[test]
fn format4_rejects_nonmonotonic_segments_and_missing_sentinel() {
    let mut bytes = bmp();
    bytes[24..26].copy_from_slice(&66u16.to_be_bytes());
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 1, bytes)]), 10),
        Err(TrueTypeCmapError::InvalidSegment)
    );
    let mut bytes = bmp();
    bytes[26..28].copy_from_slice(&0xfffeu16.to_be_bytes());
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 1, bytes)]), 10),
        Err(TrueTypeCmapError::InvalidSegment)
    );
}

#[test]
fn format4_rejects_invalid_relative_offsets_and_glyph_ids() {
    for offset in [1u16, 2, 0xfffe] {
        let mut bytes = bmp();
        bytes[36..38].copy_from_slice(&offset.to_be_bytes());
        assert_eq!(
            parse_truetype_cmap(&table(&[(3, 1, bytes)]), 10),
            Err(TrueTypeCmapError::InvalidRangeOffset)
        );
    }
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 1, bmp())]), 7),
        Err(TrueTypeCmapError::InvalidGlyphId)
    );
}

#[test]
fn format12_rejects_invalid_scalars_and_overlapping_groups() {
    for groups in [
        vec![(10, 9, 1)],
        vec![(0xd7ff, 0xd800, 1)],
        vec![(0x110000, 0x110000, 1)],
        vec![(65, 66, 1), (66, 67, 3)],
    ] {
        let bytes = table(&[(0, 4, full(&groups))]);
        assert_eq!(
            parse_truetype_cmap(&bytes, 10),
            Err(TrueTypeCmapError::InvalidGroup)
        );
    }
    let bytes = table(&[(3, 10, full(&[(65, 66, u32::MAX)]))]);
    assert_eq!(
        parse_truetype_cmap(&bytes, 10),
        Err(TrueTypeCmapError::InvalidGlyphId)
    );
}

#[test]
fn cmap_rejects_invalid_records_unsupported_encodings_and_limits() {
    let mut bytes = table(&[(3, 1, bmp())]);
    bytes[8..12].copy_from_slice(&4u32.to_be_bytes());
    assert_eq!(
        parse_truetype_cmap(&bytes, 10),
        Err(TrueTypeCmapError::InvalidOffset)
    );
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 0, bmp())]), 10),
        Err(TrueTypeCmapError::UnsupportedEncoding)
    );
    assert_eq!(
        parse_truetype_cmap(&[0, 0, 1, 1], 10),
        Err(TrueTypeCmapError::RecordLimit)
    );
    let mut bytes = full(&[]);
    bytes[12..16].copy_from_slice(&65_537u32.to_be_bytes());
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 10, bytes)]), 10),
        Err(TrueTypeCmapError::GroupLimit)
    );
}

#[test]
fn cmap_rejects_truncated_subtables_and_zero_count() {
    let mut bytes = bmp();
    bytes.pop();
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 1, bytes)]), 10),
        Err(TrueTypeCmapError::InvalidLength)
    );
    let mut bytes = full(&[(65, 65, 1)]);
    bytes.pop();
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 10, bytes)]), 10),
        Err(TrueTypeCmapError::InvalidLength)
    );
    assert_eq!(
        parse_truetype_cmap(&table(&[(3, 1, bmp())]), 0),
        Err(TrueTypeCmapError::InvalidHeader)
    );
}
