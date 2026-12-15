// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_face_tests.rs
// Amac: TrueType head, maxp ve loca kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic geometry metadata and exact glyph slices
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    TrueTypeBounds, TrueTypeFaceError, TrueTypeLocationFormat, read_truetype_face,
};

fn fixture(format: i16, offsets: &[u32]) -> Vec<u8> {
    let mut head = vec![0; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
    head[18..20].copy_from_slice(&2048u16.to_be_bytes());
    head[36..38].copy_from_slice(&(-100i16).to_be_bytes());
    head[38..40].copy_from_slice(&(-200i16).to_be_bytes());
    head[40..42].copy_from_slice(&1000i16.to_be_bytes());
    head[42..44].copy_from_slice(&1200i16.to_be_bytes());
    head[50..52].copy_from_slice(&format.to_be_bytes());

    let mut maxp = vec![0; 32];
    maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&3u16.to_be_bytes());
    maxp[6..8].copy_from_slice(&10u16.to_be_bytes());
    maxp[14..16].copy_from_slice(&1u16.to_be_bytes());
    maxp[26..28].copy_from_slice(&20u16.to_be_bytes());
    maxp[30..32].copy_from_slice(&2u16.to_be_bytes());

    let mut loca = Vec::new();
    for &offset in offsets {
        if format == 0 {
            loca.extend_from_slice(&u16::try_from(offset / 2).unwrap().to_be_bytes());
        } else {
            loca.extend_from_slice(&offset.to_be_bytes());
        }
    }
    let tables = [
        (*b"glyf", vec![1, 2, 3, 4, 5, 6, 7, 8]),
        (*b"head", head),
        (*b"loca", loca),
        (*b"maxp", maxp),
    ];
    let mut bytes = vec![0; 12 + tables.len() * 16];
    bytes[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&u16::try_from(tables.len()).unwrap().to_be_bytes());
    for (index, (tag, table)) in tables.into_iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let offset = u32::try_from(bytes.len()).unwrap();
        let length = u32::try_from(table.len()).unwrap();
        let start = 12 + index * 16;
        bytes[start..start + 4].copy_from_slice(&tag);
        bytes[start + 8..start + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[start + 12..start + 16].copy_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(&table);
    }
    bytes
}

fn table_offset(font: &[u8], index: usize) -> usize {
    let start = 12 + index * 16 + 8;
    usize::try_from(u32::from_be_bytes(
        font[start..start + 4].try_into().unwrap(),
    ))
    .unwrap()
}

#[test]
fn face_short_locations_preserve_empty_glyphs_and_metadata() {
    let bytes = fixture(0, &[0, 0, 4, 8]);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(face.head().units_per_em, 2048);
    assert_eq!(face.head().location_format, TrueTypeLocationFormat::Short);
    assert_eq!(
        face.head().bounds,
        TrueTypeBounds {
            x_min: -100,
            y_min: -200,
            x_max: 1000,
            y_max: 1200
        }
    );
    assert_eq!(face.profile().glyph_count, 3);
    assert_eq!(face.profile().max_points, 10);
    assert_eq!(face.profile().max_instruction_bytes, 20);
    assert_eq!(face.profile().max_component_depth, 2);
    assert_eq!(face.glyph_data(0).unwrap(), &[]);
    assert_eq!(face.glyph_data(1).unwrap(), &[1, 2, 3, 4]);
    assert_eq!(face.glyph_data(2).unwrap(), &[5, 6, 7, 8]);
    assert_eq!(face.glyph_data(3), Err(TrueTypeFaceError::GlyphOutOfRange));
}

#[test]
fn face_long_locations_are_byte_offsets_and_can_leave_trailing_bytes() {
    let bytes = fixture(1, &[0, 3, 3, 7]);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(face.head().location_format, TrueTypeLocationFormat::Long);
    assert_eq!(face.glyph_data(0).unwrap(), &[1, 2, 3]);
    assert_eq!(face.glyph_data(1).unwrap(), &[]);
    assert_eq!(face.glyph_data(2).unwrap(), &[4, 5, 6, 7]);
}

#[test]
fn face_rejects_head_version_magic_and_units() {
    for (field, value, error) in [
        (0, 0u32, TrueTypeFaceError::InvalidHeadVersion),
        (12, 0u32, TrueTypeFaceError::InvalidHeadMagic),
    ] {
        let mut bytes = fixture(0, &[0, 0, 4, 8]);
        let start = table_offset(&bytes, 1) + field;
        bytes[start..start + 4].copy_from_slice(&value.to_be_bytes());
        assert_eq!(read_truetype_face(&bytes), Err(error));
    }
    for units in [0u16, 15, 16_385] {
        let mut bytes = fixture(0, &[0, 0, 4, 8]);
        let start = table_offset(&bytes, 1) + 18;
        bytes[start..start + 2].copy_from_slice(&units.to_be_bytes());
        assert_eq!(
            read_truetype_face(&bytes),
            Err(TrueTypeFaceError::InvalidUnitsPerEm)
        );
    }
}

#[test]
fn face_rejects_inverted_bounds_and_unsupported_formats() {
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    let start = table_offset(&bytes, 1);
    bytes[start + 36..start + 38].copy_from_slice(&2000i16.to_be_bytes());
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::InvalidBounds)
    );
    let bytes = fixture(2, &[0, 0, 4, 8]);
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::UnsupportedLocationFormat)
    );
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    let start = table_offset(&bytes, 1);
    bytes[start + 52..start + 54].copy_from_slice(&1i16.to_be_bytes());
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::UnsupportedGlyphFormat)
    );
}

#[test]
fn face_rejects_missing_or_truncated_required_tables() {
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    bytes[12..16].copy_from_slice(b"aaaa");
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::MissingTable(*b"glyf"))
    );
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    bytes[40..44].copy_from_slice(&53u32.to_be_bytes());
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::InvalidHeadLength)
    );
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    let start = table_offset(&bytes, 3);
    bytes[start..start + 4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::InvalidMaxProfile)
    );
}

#[test]
fn face_rejects_zero_glyph_count_and_wrong_location_count() {
    let mut bytes = fixture(0, &[0, 0, 4, 8]);
    let start = table_offset(&bytes, 3) + 4;
    bytes[start..start + 2].fill(0);
    assert_eq!(
        read_truetype_face(&bytes),
        Err(TrueTypeFaceError::InvalidGlyphCount)
    );
    for offsets in [&[0, 4, 8][..], &[0, 0, 4, 8, 8][..]] {
        let bytes = fixture(0, offsets);
        assert_eq!(
            read_truetype_face(&bytes),
            Err(TrueTypeFaceError::InvalidLocationLength)
        );
    }
}

#[test]
fn face_rejects_descending_out_of_bounds_and_nonzero_initial_offsets() {
    for (offsets, error) in [
        ([0, 6, 4, 8], TrueTypeFaceError::DescendingLocation),
        ([0, 0, 4, 10], TrueTypeFaceError::InvalidLocationOffset),
        ([2, 2, 4, 8], TrueTypeFaceError::InvalidLocationOffset),
        (
            [0, 0, 4, u32::MAX],
            TrueTypeFaceError::InvalidLocationOffset,
        ),
    ] {
        let bytes = fixture(1, &offsets);
        assert_eq!(read_truetype_face(&bytes), Err(error));
    }
}

#[test]
fn face_allows_zero_length_outlines_without_guessing_glyph_headers() {
    let bytes = fixture(0, &[0, 0, 0, 0]);
    let face = read_truetype_face(&bytes).unwrap();
    for id in 0..3 {
        assert!(face.glyph_data(id).unwrap().is_empty());
    }
}
