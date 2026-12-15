// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_outline_tests.rs
// Amac: TrueType kontur ve Bezier donusumunun geometrisini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic on/off-curve contours and exact degree elevation
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{
    PdfPathSegment, PdfPoint, build_truetype_simple_outline, parse_truetype_simple_glyph,
};

fn p(x: f64, y: f64) -> PdfPoint {
    PdfPoint { x, y }
}

fn outline(contours: &[&[(i16, i16, bool)]]) -> Vec<PdfPathSegment> {
    let mut bytes = i16::try_from(contours.len())
        .unwrap()
        .to_be_bytes()
        .to_vec();
    for value in [-1000i16, -1000, 1000, 1000] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    let mut count = 0;
    for contour in contours {
        count += contour.len();
        bytes.extend_from_slice(&u16::try_from(count - 1).unwrap().to_be_bytes());
    }
    bytes.extend_from_slice(&[0, 0]);
    let points: Vec<_> = contours
        .iter()
        .flat_map(|contour| contour.iter().copied())
        .collect();
    for &(_, _, on) in &points {
        bytes.push(u8::from(on));
    }
    for axis in 0..2 {
        let mut previous = 0i16;
        for &(x, y, _) in &points {
            let coordinate = if axis == 0 { x } else { y };
            bytes.extend_from_slice(&(coordinate - previous).to_be_bytes());
            previous = coordinate;
        }
    }
    build_truetype_simple_outline(&parse_truetype_simple_glyph(&bytes).unwrap())
}

fn cubic(control1: PdfPoint, control2: PdfPoint, end: PdfPoint) -> PdfPathSegment {
    PdfPathSegment::Cubic {
        control1,
        control2,
        end,
    }
}

#[test]
fn outline_preserves_linear_contour_and_winding() {
    let segments = outline(&[&[(0, 0, true), (30, 0, true), (30, 30, true)]]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(0.0, 0.0)),
            PdfPathSegment::Line(p(30.0, 0.0)),
            PdfPathSegment::Line(p(30.0, 30.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_elevates_quadratic_to_equivalent_cubic() {
    let segments = outline(&[&[(0, 0, true), (15, 30, false), (30, 0, true)]]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(0.0, 0.0)),
            cubic(p(10.0, 20.0), p(20.0, 20.0), p(30.0, 0.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_uses_implied_midpoint_between_consecutive_controls() {
    let segments = outline(&[&[(0, 0, true), (0, 30, false), (30, 30, false), (30, 0, true)]]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(0.0, 0.0)),
            cubic(p(0.0, 20.0), p(5.0, 30.0), p(15.0, 30.0)),
            cubic(p(25.0, 30.0), p(30.0, 20.0), p(30.0, 0.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_first_off_curve_rotates_to_last_on_curve() {
    let segments = outline(&[&[(0, 30, false), (30, 30, true), (30, 0, true)]]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(30.0, 0.0)),
            cubic(p(10.0, 20.0), p(10.0, 30.0), p(30.0, 30.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_closes_last_control_to_first_point() {
    let segments = outline(&[&[(0, 0, true), (30, 0, true), (15, 30, false)]]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(0.0, 0.0)),
            PdfPathSegment::Line(p(30.0, 0.0)),
            cubic(p(20.0, 20.0), p(10.0, 20.0), p(0.0, 0.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_all_off_curve_retains_fractional_cyclic_midpoints() {
    let segments = outline(&[&[(-3, -1, false), (2, 4, false), (4, -2, false)]]);
    assert_eq!(segments[0], PdfPathSegment::Move(p(0.5, -1.5)));
    let ends: Vec<_> = segments
        .iter()
        .filter_map(|segment| {
            if let PdfPathSegment::Cubic { end, .. } = segment {
                Some(*end)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(ends, [p(-0.5, 1.5), p(3.0, 1.0), p(0.5, -1.5)]);
    assert_eq!(segments.last(), Some(&PdfPathSegment::Close));
}

#[test]
fn outline_preserves_separate_contours_including_degenerate_points() {
    let segments = outline(&[
        &[(0, 0, true)],
        &[(5, 5, false)],
        &[(0, 0, true), (0, 30, true), (30, 0, true)],
    ]);
    assert_eq!(
        segments,
        [
            PdfPathSegment::Move(p(0.0, 0.0)),
            PdfPathSegment::Close,
            PdfPathSegment::Move(p(5.0, 5.0)),
            cubic(p(5.0, 5.0), p(5.0, 5.0), p(5.0, 5.0)),
            PdfPathSegment::Close,
            PdfPathSegment::Move(p(0.0, 0.0)),
            PdfPathSegment::Line(p(0.0, 30.0)),
            PdfPathSegment::Line(p(30.0, 0.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn outline_empty_glyph_has_no_geometry() {
    let glyph = parse_truetype_simple_glyph(&[]).unwrap();
    assert!(build_truetype_simple_outline(&glyph).is_empty());
    assert!(outline(&[]).is_empty());
}
