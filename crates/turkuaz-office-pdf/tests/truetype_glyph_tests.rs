// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_glyph_tests.rs
// Amac: TrueType basit glif veri ayrismasini ve guvenlik sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic contours, flag runs and signed deltas
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    TrueTypeBounds, TrueTypeFaceError, TrueTypeGlyphError, TrueTypeGlyphPoint,
    parse_truetype_simple_glyph, read_truetype_face, read_truetype_simple_glyph,
};

fn header(count: i16, bounds: [i16; 4]) -> Vec<u8> {
    let mut bytes = count.to_be_bytes().to_vec();
    for value in bounds {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes
}

fn glyph() -> Vec<u8> {
    let mut bytes = header(2, [-10, 0, 100, 50]);
    // Contour 1 contains three points; contour 2 contains one point.
    bytes.extend_from_slice(&[0, 2, 0, 3, 0, 2, 0xff, 0x00]);
    // (0,0), (100,50) off-curve, (90,50), (-10,0).
    bytes.extend_from_slice(&[0x31, 0x36, 0x23, 0x05]);
    bytes.extend_from_slice(&[100, 10, 0xff, 0x9c]); // x deltas
    bytes.extend_from_slice(&[50, 50]); // y deltas
    bytes
}

fn point(x: i16, y: i16, on_curve: bool) -> TrueTypeGlyphPoint {
    TrueTypeGlyphPoint { x, y, on_curve }
}

#[test]
fn simple_glyph_decodes_contours_signed_deltas_and_off_curve_points() {
    let glyph = parse_truetype_simple_glyph(&glyph()).unwrap();
    assert_eq!(
        glyph.bounds(),
        Some(TrueTypeBounds {
            x_min: -10,
            y_min: 0,
            x_max: 100,
            y_max: 50,
        })
    );
    assert_eq!(glyph.contour_ends(), &[2, 3]);
    assert_eq!(
        glyph.points(),
        &[
            point(0, 0, true),
            point(100, 50, false),
            point(90, 50, true),
            point(-10, 0, true),
        ]
    );
    assert_eq!(glyph.instruction_length(), 2);
    assert!(!glyph.overlap());
}

#[test]
fn simple_glyph_expands_repeat_flags_and_keeps_overlap_metadata() {
    let mut bytes = header(1, [0, 0, 30, 0]);
    bytes.extend_from_slice(&[0, 2, 0, 0, 0x7b, 2, 10, 10, 10]);
    let glyph = parse_truetype_simple_glyph(&bytes).unwrap();
    assert!(glyph.overlap());
    assert_eq!(
        glyph.points(),
        &[point(10, 0, true), point(20, 0, true), point(30, 0, true)]
    );
}

#[test]
fn simple_glyph_accepts_empty_records_and_zero_contour_instructions() {
    let empty = parse_truetype_simple_glyph(&[]).unwrap();
    assert_eq!(empty.bounds(), None);
    assert!(empty.points().is_empty());
    let mut bytes = header(0, [0; 4]);
    assert!(
        parse_truetype_simple_glyph(&bytes)
            .unwrap()
            .points()
            .is_empty()
    );
    bytes.extend_from_slice(&[0, 2, 0xaa, 0xbb, 0, 0]);
    assert_eq!(
        parse_truetype_simple_glyph(&bytes)
            .unwrap()
            .instruction_length(),
        2
    );
}

#[test]
fn simple_glyph_rejects_composite_headers_and_inverted_bounds() {
    assert_eq!(
        parse_truetype_simple_glyph(&header(-1, [0; 4])),
        Err(TrueTypeGlyphError::CompositeUnsupported)
    );
    assert_eq!(
        parse_truetype_simple_glyph(&header(0, [2, 0, 1, 0])),
        Err(TrueTypeGlyphError::InvalidBounds)
    );
}

#[test]
fn simple_glyph_rejects_every_truncation_of_nonempty_fixture() {
    let bytes = glyph();
    for len in 1..bytes.len() {
        assert!(
            parse_truetype_simple_glyph(&bytes[..len]).is_err(),
            "length {len}"
        );
    }
}

#[test]
fn simple_glyph_bounds_contours_points_and_instructions() {
    assert_eq!(
        parse_truetype_simple_glyph(&header(4097, [0; 4])),
        Err(TrueTypeGlyphError::ContourLimit)
    );
    let mut bytes = header(1, [0; 4]);
    bytes.extend_from_slice(&16384u16.to_be_bytes());
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::PointLimit)
    );
    let mut bytes = glyph();
    bytes[12..14].copy_from_slice(&2u16.to_be_bytes());
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidContourEnds)
    );
    let mut bytes = glyph();
    bytes[14..16].copy_from_slice(&32769u16.to_be_bytes());
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InstructionLimit)
    );
    assert_eq!(
        parse_truetype_simple_glyph(&vec![0; 256 * 1024 + 1]),
        Err(TrueTypeGlyphError::InputLimit)
    );
}

#[test]
fn simple_glyph_rejects_reserved_flags_misplaced_overlap_and_repeat_overrun() {
    let mut bytes = glyph();
    bytes[18] |= 0x80;
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidFlags)
    );
    let mut bytes = glyph();
    bytes[19] |= 0x40;
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidFlags)
    );
    let mut bytes = header(1, [0; 4]);
    bytes.extend_from_slice(&[0, 0, 0, 0, 0x39, 1]);
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidRepeat)
    );
}

#[test]
fn simple_glyph_rejects_overflow_outside_bounds_and_nonzero_padding() {
    let mut bytes = header(1, [i16::MIN, 0, i16::MAX, 0]);
    bytes.extend_from_slice(&[0, 1, 0, 0, 0x21, 0x33, 0x7f, 0xff, 1]);
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::CoordinateOverflow)
    );
    let mut bytes = glyph();
    bytes[6..8].copy_from_slice(&99i16.to_be_bytes());
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::PointOutsideBounds)
    );
    let mut bytes = glyph();
    bytes.extend_from_slice(&[0, 0, 0]);
    assert!(parse_truetype_simple_glyph(&bytes).is_ok());
    bytes.push(0);
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidPadding)
    );
    let mut bytes = glyph();
    bytes.push(1);
    assert_eq!(
        parse_truetype_simple_glyph(&bytes),
        Err(TrueTypeGlyphError::InvalidPadding)
    );
}

#[test]
fn simple_glyph_reads_exact_validated_face_slice() {
    let glyf = glyph();
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut maxp = vec![0; 32];
    maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&2u16.to_be_bytes());
    let mut loca = vec![0; 8];
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
    let tables = [
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"loca", loca),
        (*b"maxp", maxp),
    ];
    let mut bytes = vec![0; 76];
    bytes[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&4u16.to_be_bytes());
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
    let face = read_truetype_face(&bytes).unwrap();
    assert!(
        read_truetype_simple_glyph(&face, 0)
            .unwrap()
            .points()
            .is_empty()
    );
    assert_eq!(
        read_truetype_simple_glyph(&face, 1).unwrap().points()[1],
        point(100, 50, false)
    );
    assert_eq!(
        read_truetype_simple_glyph(&face, 2),
        Err(TrueTypeGlyphError::Face(TrueTypeFaceError::GlyphOutOfRange))
    );
}
