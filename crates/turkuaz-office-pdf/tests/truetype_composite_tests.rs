// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_composite_tests.rs
// Amac: Bilesik glif geometri donusumlerini ve kaynak sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic sfnt composite fixtures
// Bagimli Oldugu Katman: Test -> Service

use std::fmt::Write as _;
use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};
use turkuaz_office_pdf::{
    ClassicContentError, ClassicPageGeometry, ContentFilterError, EmbeddedTrueTypeError,
    FontEncodingError, PdfEnvelope, PdfObjectReference, PdfPathSegment, PdfPoint, PdfRectangle,
    PdfRgb8, PdfViewport, RasterError, TrueTypeCmapError, TrueTypeCodeError,
    TrueTypeCompositeError, TrueTypeFaceError, TrueTypeHorizontalMetric, TrueTypeMetricsError,
    TrueTypeRasterError, rasterize_truetype_glyph, read_classic_embedded_truetype,
    read_classic_mapped_truetype, read_pdf_envelope, read_truetype_face,
    read_truetype_measured_outline, read_truetype_outline,
};

use turkuaz_office_pdf::{
    ClassicTextRasterError, TextGlyphRasterError, rasterize_classic_antialiased_page,
    rasterize_classic_mixed_page, rasterize_classic_text_page,
};

fn header(count: i16) -> Vec<u8> {
    let mut bytes = count.to_be_bytes().to_vec();
    for value in [-1000i16, -1000, 1000, 1000] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes
}

fn simple() -> Vec<u8> {
    let mut bytes = header(1);
    bytes.extend_from_slice(&[0, 1, 0, 0, 0x31, 0x37, 20, 10]);
    bytes
}

fn component(bytes: &mut Vec<u8>, flags: u16, id: u16, args: &[u8], factors: &[i16]) {
    bytes.extend_from_slice(&flags.to_be_bytes());
    bytes.extend_from_slice(&id.to_be_bytes());
    bytes.extend_from_slice(args);
    for factor in factors {
        bytes.extend_from_slice(&factor.to_be_bytes());
    }
}

fn translated(id: u16, x: u8, y: u8) -> Vec<u8> {
    let mut bytes = header(-1);
    component(&mut bytes, 2, id, &[x, y], &[]);
    bytes
}

fn fixture(glyphs: &[Vec<u8>]) -> Vec<u8> {
    fixture_with_metrics(glyphs, false)
}

fn fixture_with_metrics(glyphs: &[Vec<u8>], include_metrics: bool) -> Vec<u8> {
    fixture_with_cmap(glyphs, include_metrics, None)
}

fn fixture_with_cmap(glyphs: &[Vec<u8>], include_metrics: bool, cmap: Option<Vec<u8>>) -> Vec<u8> {
    let mut glyf = Vec::new();
    let mut loca = vec![0; 4];
    for glyph in glyphs {
        glyf.extend_from_slice(glyph);
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
    }
    let mut head = vec![0; 54];
    head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut maxp = vec![0; 32];
    maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&u16::try_from(glyphs.len()).unwrap().to_be_bytes());
    let mut tables = vec![
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"loca", loca),
        (*b"maxp", maxp),
    ];
    if include_metrics {
        let count = u16::try_from(glyphs.len()).unwrap();
        let mut hhea = vec![0; 36];
        hhea[..2].copy_from_slice(&1u16.to_be_bytes());
        hhea[10..12].copy_from_slice(&(400 + count * 100).to_be_bytes());
        hhea[34..36].copy_from_slice(&count.to_be_bytes());
        let mut hmtx = Vec::new();
        for id in 0..count {
            hmtx.extend_from_slice(&(500 + id * 100).to_be_bytes());
            hmtx.extend_from_slice(&(-10 - i16::try_from(id).unwrap()).to_be_bytes());
        }
        tables.push((*b"hhea", hhea));
        tables.push((*b"hmtx", hmtx));
    }
    if let Some(cmap) = cmap {
        tables.push((*b"cmap", cmap));
    }
    tables.sort_by_key(|(tag, _)| *tag);
    let mut bytes = vec![0; 12 + 16 * tables.len()];
    bytes[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&u16::try_from(tables.len()).unwrap().to_be_bytes());
    for (index, (tag, data)) in tables.into_iter().enumerate() {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        let start = 12 + 16 * index;
        let offset = u32::try_from(bytes.len()).unwrap();
        bytes[start..start + 4].copy_from_slice(&tag);
        bytes[start + 8..start + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[start + 12..start + 16]
            .copy_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        bytes.extend_from_slice(&data);
    }
    bytes
}

fn outline(glyphs: &[Vec<u8>], id: u16) -> Result<Vec<PdfPathSegment>, TrueTypeCompositeError> {
    let bytes = fixture(glyphs);
    let face = read_truetype_face(&bytes).unwrap();
    read_truetype_outline(&face, id)
}

fn path(x: f64, y: f64, end_x: f64, end_y: f64) -> [PdfPathSegment; 3] {
    [
        PdfPathSegment::Move(PdfPoint { x, y }),
        PdfPathSegment::Line(PdfPoint { x: end_x, y: end_y }),
        PdfPathSegment::Close,
    ]
}

#[test]
fn composite_combines_repeated_components_with_signed_offsets() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x22, 0, &[10, 20], &[]);
    component(&mut glyph, 0x03, 0, &[0xff, 0xf6, 0, 40], &[]);
    let segments = outline(&[simple(), glyph], 1).unwrap();
    assert_eq!(&segments[..3], &path(10.0, 20.0, 30.0, 30.0));
    assert_eq!(&segments[3..], &path(-10.0, 40.0, 10.0, 50.0));
}

#[test]
fn composite_uniform_scale_distinguishes_scaled_and_unscaled_offset() {
    for (flags, expected) in [
        (0x080a, path(5.0, 10.0, 15.0, 15.0)),
        (0x100a, path(10.0, 20.0, 20.0, 25.0)),
        (0x000a, path(10.0, 20.0, 20.0, 25.0)),
    ] {
        let mut glyph = header(-1);
        component(&mut glyph, flags, 0, &[10, 20], &[8192]);
        assert_eq!(outline(&[simple(), glyph], 1).unwrap(), expected);
    }
}

#[test]
fn composite_axis_scale_and_matrix_preserve_fractional_geometry() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x42, 0, &[0, 0], &[8192, -16384]);
    assert_eq!(
        outline(&[simple(), glyph], 1).unwrap(),
        path(0.0, 0.0, 10.0, -10.0)
    );
    let mut glyph = header(-1);
    component(&mut glyph, 0x82, 0, &[0, 0], &[0, 16384, -16384, 0]);
    assert_eq!(
        outline(&[simple(), glyph], 1).unwrap(),
        path(0.0, 0.0, -10.0, 20.0)
    );
}

#[test]
fn composite_nested_transforms_are_applied_in_child_first_order() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x0a, 1, &[2, 4], &[8192]);
    assert_eq!(
        outline(&[simple(), translated(0, 10, 20), glyph], 2).unwrap(),
        path(7.0, 14.0, 17.0, 19.0)
    );
}

#[test]
fn composite_skips_instructions_and_rejects_trailing_nonzero_data() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x0102, 0, &[0, 0], &[]);
    glyph.extend_from_slice(&[0, 2, 0xff, 0x01, 0]);
    assert_eq!(
        outline(&[simple(), glyph.clone()], 1).unwrap(),
        path(0.0, 0.0, 20.0, 10.0)
    );
    glyph.push(1);
    assert_eq!(
        outline(&[simple(), glyph], 1),
        Err(TrueTypeCompositeError::InvalidPadding)
    );
}

#[test]
fn composite_rejects_cycles_invalid_ids_and_unsupported_attachments() {
    assert_eq!(
        outline(&[translated(0, 0, 0)], 0),
        Err(TrueTypeCompositeError::Cycle)
    );
    assert_eq!(
        outline(&[translated(1, 0, 0), translated(0, 0, 0)], 0),
        Err(TrueTypeCompositeError::Cycle)
    );
    assert_eq!(
        outline(&[translated(7, 0, 0)], 0),
        Err(TrueTypeCompositeError::Face(
            TrueTypeFaceError::GlyphOutOfRange
        ))
    );
    let mut glyph = header(-1);
    component(&mut glyph, 0, 0, &[0, 0], &[]);
    assert_eq!(
        outline(&[simple(), glyph], 1),
        Err(TrueTypeCompositeError::PointAttachmentUnsupported)
    );
}

#[test]
fn composite_rejects_conflicting_flags_and_truncated_records() {
    for flags in [0x1802, 0x004a, 0x8002, 0x0012] {
        let mut glyph = header(-1);
        component(&mut glyph, flags, 0, &[0, 0], &[]);
        assert_eq!(
            outline(&[simple(), glyph], 1),
            Err(TrueTypeCompositeError::InvalidFlags)
        );
    }
    let glyph = translated(0, 0, 0);
    for length in 2..glyph.len() {
        assert!(outline(&[simple(), glyph[..length].to_vec()], 1).is_err());
    }
}

#[test]
fn composite_enforces_depth_and_repeated_empty_component_budget() {
    let mut glyphs = vec![simple()];
    for id in 0..16 {
        glyphs.push(translated(id, 0, 0));
    }
    assert_eq!(
        outline(&glyphs, 16),
        Err(TrueTypeCompositeError::DepthLimit)
    );
    let mut glyph = header(-1);
    for index in 0..1024 {
        component(
            &mut glyph,
            if index == 1023 { 2 } else { 0x22 },
            0,
            &[0, 0],
            &[],
        );
    }
    assert_eq!(
        outline(&[vec![], glyph], 1),
        Err(TrueTypeCompositeError::ComponentLimit)
    );
}

#[test]
fn composite_aligns_original_contour_points_after_transform() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x22, 0, &[10, 20], &[]);
    component(&mut glyph, 0x08, 0, &[1, 1], &[8192]);
    let segments = outline(&[simple(), glyph], 1).unwrap();
    assert_eq!(&segments[..3], &path(10.0, 20.0, 30.0, 30.0));
    assert_eq!(&segments[3..], &path(20.0, 25.0, 30.0, 30.0));
}

#[test]
fn composite_point_attachments_use_unsigned_word_indices() {
    let mut glyph = header(-1);
    for _ in 0..130 {
        component(&mut glyph, 0x22, 0, &[10, 20], &[]);
    }
    component(&mut glyph, 1, 0, &[1, 3, 0, 0], &[]);
    let segments = outline(&[simple(), glyph], 1).unwrap();
    assert_eq!(&segments[390..], &path(30.0, 30.0, 50.0, 40.0));
}

#[test]
fn composite_point_attachments_are_local_to_nested_parent() {
    let mut inner = header(-1);
    component(&mut inner, 0x22, 0, &[4, 6], &[]);
    component(&mut inner, 0, 0, &[1, 0], &[]);
    let mut outer = header(-1);
    component(&mut outer, 0x22, 0, &[80, 80], &[]);
    component(&mut outer, 2, 1, &[10, 20], &[]);
    let segments = outline(&[simple(), inner, outer], 2).unwrap();
    assert_eq!(&segments[3..6], &path(14.0, 26.0, 34.0, 36.0));
    assert_eq!(&segments[6..], &path(34.0, 36.0, 54.0, 46.0));
}

#[test]
fn composite_point_attachments_can_target_nested_child_points() {
    let mut inner = header(-1);
    component(&mut inner, 0x22, 0, &[4, 6], &[]);
    component(&mut inner, 0, 0, &[1, 0], &[]);
    let mut outer = header(-1);
    component(&mut outer, 0x22, 0, &[10, 20], &[]);
    component(&mut outer, 0, 1, &[1, 3], &[]);
    let segments = outline(&[simple(), inner, outer], 2).unwrap();
    assert_eq!(&segments[3..6], &path(-10.0, 10.0, 10.0, 20.0));
    assert_eq!(&segments[6..], &path(10.0, 20.0, 30.0, 30.0));
}

#[test]
fn composite_attachment_rejects_missing_parent_or_child_contour_points() {
    for (parent, child, expected) in [
        (2, 0, TrueTypeCompositeError::InvalidParentPoint),
        (0, 2, TrueTypeCompositeError::InvalidChildPoint),
        (255, 0, TrueTypeCompositeError::InvalidParentPoint),
    ] {
        let mut glyph = header(-1);
        component(&mut glyph, 0x22, 0, &[10, 20], &[]);
        component(&mut glyph, 0, 0, &[parent, child], &[]);
        assert_eq!(outline(&[simple(), glyph], 1), Err(expected));
    }
    let mut glyph = header(-1);
    component(&mut glyph, 0x22, 0, &[0, 0], &[]);
    component(&mut glyph, 0, 1, &[0, 0], &[]);
    assert_eq!(
        outline(&[simple(), vec![], glyph], 2),
        Err(TrueTypeCompositeError::InvalidChildPoint)
    );
}

#[test]
fn composite_attachment_uses_off_curve_point_not_generated_cubic_control() {
    let mut curve = header(1);
    // Explicit points (0,0), (15,30) off-curve, (30,0).
    curve.extend_from_slice(&[0, 2, 0, 0, 0x31, 0x36, 0x17, 15, 15, 30, 30]);
    let mut glyph = header(-1);
    component(&mut glyph, 0x22, 0, &[0, 0], &[]);
    component(&mut glyph, 0, 1, &[1, 0], &[]);
    let segments = outline(&[curve, simple(), glyph], 2).unwrap();
    assert_eq!(&segments[3..], &path(15.0, 30.0, 35.0, 40.0));
}

#[test]
fn measured_outline_uses_own_metrics_without_inheritance() {
    let bytes = fixture_with_metrics(&[simple(), translated(0, 10, 20)], true);
    let face = read_truetype_face(&bytes).unwrap();
    for (id, advance, bearing) in [(0, 500, -10), (1, 600, -11)] {
        let measured = read_truetype_measured_outline(&face, id).unwrap();
        assert_eq!(measured.metric_source, id);
        assert_eq!(
            measured.metric,
            TrueTypeHorizontalMetric {
                advance_width: advance,
                left_side_bearing: bearing,
            }
        );
        assert_eq!(measured.segments, read_truetype_outline(&face, id).unwrap());
    }
}

#[test]
fn measured_outline_inherits_design_metrics_without_scaling_or_offset() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x020a, 0, &[10, 20], &[8192]);
    let bytes = fixture_with_metrics(&[simple(), glyph], true);
    let face = read_truetype_face(&bytes).unwrap();
    let measured = read_truetype_measured_outline(&face, 1).unwrap();
    assert_eq!(measured.metric_source, 0);
    assert_eq!(measured.metric.advance_width, 500);
    assert_eq!(measured.metric.left_side_bearing, -10);
    assert_eq!(measured.segments, path(10.0, 20.0, 20.0, 25.0));
}

#[test]
fn measured_outline_follows_nested_inheritance_only_when_designated() {
    let mut inner = header(-1);
    component(&mut inner, 0x0202, 0, &[0, 0], &[]);
    let mut outer = header(-1);
    component(&mut outer, 0x0202, 1, &[0, 0], &[]);
    let bytes = fixture_with_metrics(&[simple(), inner, outer, translated(1, 0, 0)], true);
    let face = read_truetype_face(&bytes).unwrap();
    let inherited = read_truetype_measured_outline(&face, 2).unwrap();
    assert_eq!(inherited.metric_source, 0);
    assert_eq!(inherited.metric.advance_width, 500);
    let own = read_truetype_measured_outline(&face, 3).unwrap();
    assert_eq!(own.metric_source, 3);
    assert_eq!(own.metric.advance_width, 800);
}

#[test]
fn measured_outline_can_inherit_from_point_attached_component() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x22, 0, &[10, 20], &[]);
    component(&mut glyph, 0x0200, 1, &[1, 0], &[]);
    let bytes = fixture_with_metrics(&[simple(), simple(), glyph], true);
    let face = read_truetype_face(&bytes).unwrap();
    let measured = read_truetype_measured_outline(&face, 2).unwrap();
    assert_eq!(measured.metric_source, 1);
    assert_eq!(measured.metric.advance_width, 600);
    assert_eq!(&measured.segments[3..], &path(30.0, 30.0, 50.0, 40.0));
}

#[test]
fn measured_outline_rejects_multiple_metric_sources_without_breaking_geometry() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x0222, 0, &[0, 0], &[]);
    component(&mut glyph, 0x0202, 0, &[10, 0], &[]);
    let bytes = fixture_with_metrics(&[simple(), glyph], true);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(
        read_truetype_measured_outline(&face, 1),
        Err(TrueTypeCompositeError::MultipleMetricSources)
    );
    assert!(read_truetype_outline(&face, 1).is_ok());
}

#[test]
fn measured_outline_rejects_undefined_metric_transform_without_breaking_geometry() {
    let mut glyph = header(-1);
    component(&mut glyph, 0x0282, 0, &[0, 0], &[0, 16384, -16384, 0]);
    let bytes = fixture_with_metrics(&[simple(), glyph], true);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(
        read_truetype_measured_outline(&face, 1),
        Err(TrueTypeCompositeError::UnsupportedMetricTransform)
    );
    assert!(read_truetype_outline(&face, 1).is_ok());
}

#[test]
fn measured_outline_requires_metrics_and_preserves_cycle_checks() {
    let bytes = fixture(&[simple()]);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(
        read_truetype_measured_outline(&face, 0),
        Err(TrueTypeCompositeError::Metrics(
            TrueTypeMetricsError::MissingTable(*b"hhea")
        ))
    );
    let bytes = fixture_with_metrics(&[translated(0, 0, 0)], true);
    let face = read_truetype_face(&bytes).unwrap();
    assert_eq!(
        read_truetype_measured_outline(&face, 0),
        Err(TrueTypeCompositeError::Cycle)
    );
}

fn rectangle_glyph() -> Vec<u8> {
    let mut glyph = header(1);
    // Four on-curve points: (0,0), (20,0), (20,10), (0,10).
    glyph.extend_from_slice(&[0, 3, 0, 0, 0x31, 0x33, 0x35, 0x23, 20, 20, 10]);
    glyph
}

fn glyph_viewport(width: f64, height: f64, rotation: u16, dpi: f64) -> PdfViewport {
    let bounds = PdfRectangle {
        left: 0.0,
        bottom: 0.0,
        right: width,
        top: height,
    };
    let geometry = ClassicPageGeometry {
        page: PdfObjectReference {
            object_number: 1,
            generation: 0,
        },
        media_box: bounds,
        crop_box: bounds,
        rotation_degrees: rotation,
        user_unit: 1.0,
        width_points: width,
        height_points: height,
    };
    PdfViewport::new(&geometry, dpi, 1.0).unwrap()
}

fn gray(value: u8) -> PdfRgb8 {
    PdfRgb8 {
        red: value,
        green: value,
        blue: value,
    }
}

#[test]
fn glyph_raster_maps_design_units_to_pixels_at_baseline() {
    let bytes = fixture(&[rectangle_glyph()]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 72.0);
    let raster =
        rasterize_truetype_glyph(&face, 0, &viewport, 1000.0, PdfPoint { x: 4.0, y: 4.0 }).unwrap();
    assert_eq!(raster.dimensions(), (32, 24));
    assert_eq!(raster.page, viewport.page());
    assert_eq!(raster.pixel(4, 10), Some(gray(0)));
    assert_eq!(raster.pixel(23, 19), Some(gray(0)));
    assert_eq!(raster.pixel(24, 19), Some(gray(255)));
    assert_eq!(raster.pixel(4, 20), Some(gray(255)));
    assert_eq!(
        raster.pixels().iter().filter(|&&p| p == gray(0)).count(),
        200
    );
}

#[test]
fn glyph_raster_antialiases_fractional_baseline_offsets() {
    let bytes = fixture(&[rectangle_glyph()]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 72.0);
    let raster =
        rasterize_truetype_glyph(&face, 0, &viewport, 1000.0, PdfPoint { x: 4.5, y: 4.0 }).unwrap();
    assert_eq!(raster.pixel(4, 10), Some(gray(128)));
    assert_eq!(raster.pixel(5, 10), Some(gray(0)));
    assert_eq!(raster.pixel(24, 10), Some(gray(128)));
    assert_eq!(raster.pixel(25, 10), Some(gray(255)));
}

#[test]
fn glyph_raster_respects_font_size_and_viewport_dpi() {
    let bytes = fixture(&[rectangle_glyph()]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 144.0);
    let raster =
        rasterize_truetype_glyph(&face, 0, &viewport, 500.0, PdfPoint { x: 2.0, y: 2.0 }).unwrap();
    assert_eq!(raster.dimensions(), (64, 48));
    assert_eq!(raster.pixel(4, 34), Some(gray(0)));
    assert_eq!(raster.pixel(23, 43), Some(gray(0)));
    assert_eq!(raster.pixel(24, 43), Some(gray(255)));
}

#[test]
fn glyph_raster_reuses_composite_geometry_and_viewport_rotation() {
    let bytes = fixture(&[rectangle_glyph(), translated(0, 10, 5)]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(40.0, 24.0, 90, 72.0);
    let raster =
        rasterize_truetype_glyph(&face, 1, &viewport, 1000.0, PdfPoint { x: 0.0, y: 0.0 }).unwrap();
    assert_eq!(raster.dimensions(), (24, 40));
    assert_eq!(raster.pixel(5, 10), Some(gray(0)));
    assert_eq!(raster.pixel(14, 29), Some(gray(0)));
    assert_eq!(raster.pixel(15, 29), Some(gray(255)));
}

#[test]
fn glyph_raster_handles_empty_and_partially_clipped_glyphs() {
    let bytes = fixture(&[vec![], rectangle_glyph()]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(12.0, 12.0, 0, 72.0);
    let origin = PdfPoint { x: -5.0, y: -5.0 };
    let empty = rasterize_truetype_glyph(&face, 0, &viewport, 1000.0, origin).unwrap();
    assert!(empty.pixels().iter().all(|&pixel| pixel == gray(255)));
    let clipped = rasterize_truetype_glyph(&face, 1, &viewport, 1000.0, origin).unwrap();
    assert_eq!(clipped.pixel(0, 7), Some(gray(0)));
    assert_eq!(clipped.pixel(11, 11), Some(gray(0)));
    assert_eq!(clipped.pixel(0, 6), Some(gray(255)));
    assert_eq!(
        clipped.pixels().iter().filter(|&&p| p == gray(0)).count(),
        60
    );
}

#[test]
fn glyph_raster_rejects_invalid_sizes_placement_and_outline() {
    let bytes = fixture(&[vec![], translated(1, 0, 0)]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 72.0);
    let origin = PdfPoint { x: 0.0, y: 0.0 };
    for size in [0.0, -1.0, f64::NAN, f64::INFINITY, 1.0e12] {
        assert_eq!(
            rasterize_truetype_glyph(&face, 0, &viewport, size, origin),
            Err(TrueTypeRasterError::InvalidFontSize)
        );
    }
    assert!(matches!(
        rasterize_truetype_glyph(
            &face,
            0,
            &viewport,
            1000.0,
            PdfPoint {
                x: f64::NAN,
                y: 0.0,
            },
        ),
        Err(TrueTypeRasterError::Raster(RasterError::Projection(_)))
    ));
    assert_eq!(
        rasterize_truetype_glyph(&face, 1, &viewport, 1000.0, origin),
        Err(TrueTypeRasterError::Outline(TrueTypeCompositeError::Cycle))
    );
}

#[test]
fn glyph_raster_rejects_sample_allocation_before_rendering() {
    let bytes = fixture(&[rectangle_glyph()]);
    let face = read_truetype_face(&bytes).unwrap();
    let viewport = glyph_viewport(3000.0, 3000.0, 0, 72.0);
    assert_eq!(
        rasterize_truetype_glyph(&face, 0, &viewport, 1000.0, PdfPoint { x: 0.0, y: 0.0 }),
        Err(TrueTypeRasterError::Raster(RasterError::AllocationLimit))
    );
}

fn embedded_pdf(
    subtype: &str,
    descriptor: &str,
    descriptor_object: &str,
    payload: &[u8],
    stream_entries: &str,
) -> PdfEnvelope {
    embedded_pdf_with_content(
        subtype,
        descriptor,
        descriptor_object,
        payload,
        stream_entries,
        b"",
    )
}

fn embedded_pdf_with_content(
    subtype: &str,
    descriptor: &str,
    descriptor_object: &str,
    payload: &[u8],
    stream_entries: &str,
    content: &[u8],
) -> PdfEnvelope {
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 64 48] /Contents 6 0 R /Resources << /Font << /F1 << /Subtype /{subtype} {descriptor} >> >> >> >>\nendobj\n"
    );
    let mut stream =
        format!("<< /Length {} {stream_entries} >>\nstream\n", payload.len()).into_bytes();
    stream.extend_from_slice(payload);
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    let mut content_stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    content_stream.extend_from_slice(content);
    content_stream.extend_from_slice(b"\nendstream\nendobj\n");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n".to_vec(),
        page.into_bytes(),
        format!("{descriptor_object}\nendobj\n").into_bytes(),
        stream,
        content_stream,
    ];
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut records = String::from("0 7\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(records, "{:010} 00000 n ", body.len()).unwrap();
        body.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let offset = body.len();
    body.extend_from_slice(
        format!("xref\n{records}trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n")
            .as_bytes(),
    );
    read_pdf_envelope(body.as_slice()).unwrap()
}

const DESCRIPTOR: &str = "<< /Type /FontDescriptor /FontFile2 5 0 R >>";

#[test]
fn embedded_truetype_resolves_indirect_descriptor_and_rasterizes() {
    let bytes = fixture(&[rectangle_glyph()]);
    let pdf = embedded_pdf(
        "TrueType",
        "/FontDescriptor 4 0 R",
        DESCRIPTOR,
        &bytes,
        &format!("/Length1 {}", bytes.len()),
    );
    let font = read_classic_embedded_truetype(&pdf, 0, b"F1").unwrap();
    assert_eq!(font.bytes(), bytes);
    assert_eq!(font.reference.object_number, 5);
    let face = font.face().unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 72.0);
    let raster =
        rasterize_truetype_glyph(&face, 0, &viewport, 1000.0, PdfPoint { x: 4.0, y: 4.0 }).unwrap();
    assert_eq!(raster.pixel(4, 10), Some(gray(0)));
}

#[test]
fn embedded_truetype_resolves_direct_descriptor_and_flate() {
    let bytes = fixture(&[rectangle_glyph()]);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&bytes).unwrap();
    let compressed = encoder.finish().unwrap();
    let pdf = embedded_pdf(
        "TrueType",
        &format!("/FontDescriptor {DESCRIPTOR}"),
        "<< >>",
        &compressed,
        &format!("/Length1 {} /Filter /FlateDecode", bytes.len()),
    );
    let font = read_classic_embedded_truetype(&pdf, 0, b"F1").unwrap();
    assert_eq!(font.bytes(), bytes);
    assert_eq!(font.face().unwrap().profile().glyph_count, 1);
}

#[test]
fn embedded_truetype_rejects_missing_resource_or_wrong_subtype() {
    let pdf = embedded_pdf(
        "Type1",
        "/FontDescriptor 4 0 R",
        DESCRIPTOR,
        b"",
        "/Length1 1",
    );
    assert_eq!(
        read_classic_embedded_truetype(&pdf, 0, b"F2"),
        Err(EmbeddedTrueTypeError::FontNotFound)
    );
    assert_eq!(
        read_classic_embedded_truetype(&pdf, 0, b"F1"),
        Err(EmbeddedTrueTypeError::UnsupportedSubtype)
    );
}

#[test]
fn embedded_truetype_rejects_invalid_and_conflicting_descriptors() {
    for (descriptor, error) in [
        (
            "<< /Type /Font >>",
            EmbeddedTrueTypeError::InvalidDescriptor,
        ),
        ("<< >>", EmbeddedTrueTypeError::MissingFontProgram),
        (
            "<< /FontFile2 5 >>",
            EmbeddedTrueTypeError::InvalidFontProgram,
        ),
        (
            "<< /FontFile2 5 0 R /FontFile3 5 0 R >>",
            EmbeddedTrueTypeError::ConflictingFontPrograms,
        ),
    ] {
        let pdf = embedded_pdf(
            "TrueType",
            "/FontDescriptor 4 0 R",
            descriptor,
            b"",
            "/Length1 1",
        );
        assert_eq!(read_classic_embedded_truetype(&pdf, 0, b"F1"), Err(error));
    }
}

#[test]
fn embedded_truetype_rejects_invalid_length_and_decode_overrun() {
    let bytes = fixture(&[rectangle_glyph()]);
    for entry in ["", "/Length1 -1", "/Length1 16777217"] {
        let pdf = embedded_pdf(
            "TrueType",
            "/FontDescriptor 4 0 R",
            DESCRIPTOR,
            &bytes,
            entry,
        );
        assert_eq!(
            read_classic_embedded_truetype(&pdf, 0, b"F1"),
            Err(EmbeddedTrueTypeError::InvalidLength1)
        );
    }
    let pdf = embedded_pdf(
        "TrueType",
        "/FontDescriptor 4 0 R",
        DESCRIPTOR,
        &bytes,
        &format!("/Length1 {}", bytes.len() + 1),
    );
    assert_eq!(
        read_classic_embedded_truetype(&pdf, 0, b"F1"),
        Err(EmbeddedTrueTypeError::LengthMismatch)
    );
    let pdf = embedded_pdf(
        "TrueType",
        "/FontDescriptor 4 0 R",
        DESCRIPTOR,
        &bytes,
        "/Length1 1",
    );
    assert_eq!(
        read_classic_embedded_truetype(&pdf, 0, b"F1"),
        Err(EmbeddedTrueTypeError::Filter(
            ContentFilterError::OutputLimit
        ))
    );
}

#[test]
fn embedded_truetype_rejects_external_stream_and_invalid_reference() {
    let pdf = embedded_pdf(
        "TrueType",
        "/FontDescriptor 4 0 R",
        DESCRIPTOR,
        b"abc",
        "/Length1 3 /F /external",
    );
    assert!(matches!(
        read_classic_embedded_truetype(&pdf, 0, b"F1"),
        Err(EmbeddedTrueTypeError::Stream(
            ClassicContentError::ExternalStream(_)
        ))
    ));
    let pdf = embedded_pdf(
        "TrueType",
        "/FontDescriptor 4 0 R",
        "<< /FontFile2 5 1 R >>",
        b"abc",
        "/Length1 3",
    );
    assert!(matches!(
        read_classic_embedded_truetype(&pdf, 0, b"F1"),
        Err(EmbeddedTrueTypeError::Stream(ClassicContentError::Object(
            _
        )))
    ));
}

#[test]
fn embedded_truetype_rejects_malformed_font_and_filter_without_fallback() {
    for (entries, filtered) in [
        ("/Length1 3", false),
        ("/Length1 3 /Filter /FlateDecode", true),
    ] {
        let pdf = embedded_pdf(
            "TrueType",
            "/FontDescriptor 4 0 R",
            DESCRIPTOR,
            b"abc",
            entries,
        );
        let result = read_classic_embedded_truetype(&pdf, 0, b"F1");
        if filtered {
            assert!(matches!(result, Err(EmbeddedTrueTypeError::Filter(_))));
        } else {
            assert!(matches!(result, Err(EmbeddedTrueTypeError::Face(_))));
        }
    }
}

fn mapped_fixture(platform: u16, encoding: u16, malformed: bool) -> Vec<u8> {
    let mut cmap = Vec::new();
    for word in [0u16, 1, platform, encoding, 0, 12] {
        cmap.extend_from_slice(&word.to_be_bytes());
    }
    // Four format 4 segments: A -> 1, Gbreve -> 2, Idotaccent -> 3,
    // and the required sentinel. Delta arithmetic is modulo 65536.
    let a_delta = if malformed {
        100
    } else {
        1u16.wrapping_sub(65)
    };
    for word in [
        4,
        48,
        0,
        8,
        8,
        2,
        0,
        65,
        0x011e,
        0x0130,
        0xffff,
        0,
        65,
        0x011e,
        0x0130,
        0xffff,
        a_delta,
        2u16.wrapping_sub(0x011e),
        3u16.wrapping_sub(0x0130),
        1,
        0,
        0,
        0,
        0,
    ] {
        cmap.extend_from_slice(&word.to_be_bytes());
    }
    fixture_with_cmap(
        &[
            vec![],
            rectangle_glyph(),
            rectangle_glyph(),
            rectangle_glyph(),
        ],
        false,
        Some(cmap),
    )
}

fn mapped_pdf(bytes: &[u8], encoding: &str, flags: &str) -> PdfEnvelope {
    embedded_pdf(
        "TrueType",
        &format!("/FontDescriptor 4 0 R {encoding}"),
        &format!("<< /Type /FontDescriptor /FontFile2 5 0 R {flags} >>"),
        bytes,
        &format!("/Length1 {}", bytes.len()),
    )
}

#[test]
fn mapped_truetype_uses_pdf_encoding_and_actual_cmap_ids() {
    let bytes = mapped_fixture(3, 1, false);
    for encoding in ["/Encoding /WinAnsiEncoding", "/Encoding /MacRomanEncoding"] {
        let pdf = mapped_pdf(&bytes, encoding, "/Flags 32");
        let font = read_classic_mapped_truetype(&pdf, 0, b"F1").unwrap();
        assert_eq!(font.glyph_id(b'A'), Some(1));
        assert_eq!(font.glyph_id(b'B'), None);
        assert_eq!(font.glyph_id(0), None);
    }
}

#[test]
fn mapped_truetype_supports_turkish_differences_and_ignores_tounicode() {
    let bytes = mapped_fixture(3, 1, false);
    let pdf = mapped_pdf(
        &bytes,
        "/Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /Gbreve /Idotaccent] >> /ToUnicode /Invalid",
        "/Flags 32",
    );
    let font = read_classic_mapped_truetype(&pdf, 0, b"F1").unwrap();
    assert_eq!(font.glyph_id(b'A'), Some(2));
    assert_eq!(font.glyph_id(b'B'), Some(3));
    let face = font.program.face().unwrap();
    let viewport = glyph_viewport(32.0, 24.0, 0, 72.0);
    let raster = rasterize_truetype_glyph(
        &face,
        font.glyph_id(b'A').unwrap(),
        &viewport,
        1000.0,
        PdfPoint { x: 4.0, y: 4.0 },
    )
    .unwrap();
    assert_eq!(raster.pixel(4, 10), Some(gray(0)));
}

#[test]
fn mapped_truetype_does_not_guess_unmapped_or_alternate_names() {
    let bytes = mapped_fixture(3, 1, false);
    let pdf = mapped_pdf(
        &bytes,
        "/Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /.notdef /A.alt /A_A /uni00410041 /unknown /uni0041] >>",
        "/Flags 32",
    );
    let font = read_classic_mapped_truetype(&pdf, 0, b"F1").unwrap();
    for code in b'A'..=b'E' {
        assert_eq!(font.glyph_id(code), None);
    }
    assert_eq!(font.glyph_id(b'F'), Some(1));
}

#[test]
fn mapped_truetype_rejects_symbolic_ambiguous_and_missing_flags() {
    let bytes = mapped_fixture(3, 1, false);
    for flags in ["", "/Flags 4", "/Flags 36", "/Flags -1", "/Flags /Bad"] {
        let pdf = mapped_pdf(&bytes, "/Encoding /WinAnsiEncoding", flags);
        assert_eq!(
            read_classic_mapped_truetype(&pdf, 0, b"F1"),
            Err(TrueTypeCodeError::UnsupportedFlags)
        );
    }
}

#[test]
fn mapped_truetype_requires_explicit_supported_encoding() {
    let bytes = mapped_fixture(3, 1, false);
    for (encoding, error) in [
        ("", FontEncodingError::MissingEncoding),
        (
            "/Encoding /MacExpertEncoding",
            FontEncodingError::UnsupportedEncoding,
        ),
    ] {
        let pdf = mapped_pdf(&bytes, encoding, "/Flags 32");
        assert_eq!(
            read_classic_mapped_truetype(&pdf, 0, b"F1"),
            Err(TrueTypeCodeError::Encoding(error))
        );
    }
}

#[test]
fn mapped_truetype_requires_exact_microsoft_unicode_cmap() {
    for (platform, encoding) in [(0, 3), (3, 0)] {
        let bytes = mapped_fixture(platform, encoding, false);
        let pdf = mapped_pdf(&bytes, "/Encoding /WinAnsiEncoding", "/Flags 32");
        assert_eq!(
            read_classic_mapped_truetype(&pdf, 0, b"F1"),
            Err(TrueTypeCodeError::Cmap(
                TrueTypeCmapError::UnsupportedEncoding
            ))
        );
    }
    let bytes = mapped_fixture(3, 1, true);
    let pdf = mapped_pdf(&bytes, "/Encoding /WinAnsiEncoding", "/Flags 32");
    assert_eq!(
        read_classic_mapped_truetype(&pdf, 0, b"F1"),
        Err(TrueTypeCodeError::Cmap(TrueTypeCmapError::InvalidGlyphId))
    );
}

fn text_pdf(content: &[u8]) -> PdfEnvelope {
    let bytes = mapped_fixture(3, 1, false);
    embedded_pdf_with_content(
        "TrueType",
        "/FontDescriptor 4 0 R /Encoding /WinAnsiEncoding /FirstChar 65 /LastChar 66 /Widths [25 30]",
        "<< /Type /FontDescriptor /FontFile2 5 0 R /Flags 32 >>",
        &bytes,
        &format!("/Length1 {}", bytes.len()),
        content,
    )
}

#[test]
fn text_raster_paints_multiple_glyphs_using_pdf_widths() {
    let pdf = text_pdf(b"BT /F1 1000 Tf 4 4 Td (AA) Tj ET");
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(raster.dimensions(), (64, 48));
    assert_eq!(raster.pixel(4, 34), Some(gray(0)));
    assert_eq!(raster.pixel(23, 43), Some(gray(0)));
    assert_eq!(raster.pixel(24, 43), Some(gray(255)));
    assert_eq!(raster.pixel(29, 34), Some(gray(0)));
    assert_eq!(raster.pixel(48, 43), Some(gray(0)));
    assert_eq!(raster.pixel(49, 43), Some(gray(255)));
}

#[test]
fn text_raster_preserves_fill_colors_and_source_order() {
    let pdf = text_pdf(
        b"1 0 0 rg BT /F1 1000 Tf 4 4 Td (A) Tj ET 0 0 1 rg BT /F1 1000 Tf 14 4 Td (A) Tj ET",
    );
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(
        raster.pixel(4, 34),
        Some(PdfRgb8 {
            red: 255,
            green: 0,
            blue: 0
        })
    );
    assert_eq!(
        raster.pixel(14, 34),
        Some(PdfRgb8 {
            red: 0,
            green: 0,
            blue: 255
        })
    );
}

#[test]
fn text_raster_respects_horizontal_scaling_and_rise() {
    let pdf = text_pdf(b"BT /F1 500 Tf 200 Tz 4 Ts 4 4 Td (A) Tj ET");
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(raster.pixel(4, 35), Some(gray(0)));
    assert_eq!(raster.pixel(23, 39), Some(gray(0)));
    assert_eq!(raster.pixel(24, 39), Some(gray(255)));
    assert_eq!(raster.pixel(4, 40), Some(gray(255)));
}

#[test]
fn text_raster_invisible_text_advances_without_mapping() {
    let pdf = text_pdf(b"BT /F1 1000 Tf 4 4 Td 3 Tr (B) Tj 0 Tr (A) Tj ET");
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(raster.pixel(4, 34), Some(gray(255)));
    assert_eq!(raster.pixel(34, 34), Some(gray(0)));
}

#[test]
fn text_raster_rejects_visible_unmapped_and_stroke_text() {
    let pdf = text_pdf(b"BT /F1 1000 Tf 4 4 Td (AB) Tj ET");
    assert!(matches!(
        rasterize_classic_text_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Glyph {
            glyph_index: 1,
            error: TextGlyphRasterError::UnmappedCode(b'B'),
            ..
        })
    ));
    let pdf = text_pdf(b"BT /F1 1000 Tf 1 Tr (A) Tj ET");
    assert!(matches!(
        rasterize_classic_text_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Glyph {
            error: TextGlyphRasterError::UnsupportedRenderMode,
            ..
        })
    ));
}

#[test]
fn text_raster_rejects_mixed_paths_without_partial_output() {
    let pdf = text_pdf(b"0 0 10 10 re f BT /F1 1000 Tf (A) Tj ET");
    assert!(matches!(
        rasterize_classic_text_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Layout(_))
    ));
}

#[test]
fn text_raster_empty_page_and_fractional_antialias() {
    let pdf = text_pdf(b"");
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert!(raster.pixels().iter().all(|&pixel| pixel == gray(255)));
    let pdf = text_pdf(b"BT /F1 1000 Tf 4.5 4 Td (A) Tj ET");
    let raster = rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(raster.pixel(4, 34), Some(gray(128)));
    assert_eq!(raster.pixel(5, 34), Some(gray(0)));
}

#[test]
fn mixed_raster_preserves_vector_text_vector_source_order() {
    let pdf = text_pdf(
        b"1 0 0 rg 0 0 64 48 re f 0 0 1 rg BT /F1 1000 Tf 4 4 Td (A) Tj ET 0 1 0 rg 14 4 5 10 re f",
    );
    let raster = rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(
        raster.pixel(0, 0),
        Some(PdfRgb8 {
            red: 255,
            green: 0,
            blue: 0,
        })
    );
    assert_eq!(
        raster.pixel(4, 34),
        Some(PdfRgb8 {
            red: 0,
            green: 0,
            blue: 255,
        })
    );
    assert_eq!(
        raster.pixel(14, 34),
        Some(PdfRgb8 {
            red: 0,
            green: 255,
            blue: 0,
        })
    );
}

#[test]
fn mixed_raster_shares_transform_color_and_stack_restoration() {
    let pdf = text_pdf(
        b"q 1 0 0 1 10 0 cm 1 0 0 rg 0 0 4 4 re f BT /F1 1000 Tf 4 4 Td (A) Tj ET Q 0 0 4 4 re f BT /F1 1000 Tf 4 4 Td (A) Tj ET",
    );
    let raster = rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(raster.pixel(0, 47), Some(gray(0)));
    assert_eq!(
        raster.pixel(10, 47),
        Some(PdfRgb8 {
            red: 255,
            green: 0,
            blue: 0,
        })
    );
    assert_eq!(raster.pixel(4, 34), Some(gray(0)));
    assert_eq!(
        raster.pixel(30, 34),
        Some(PdfRgb8 {
            red: 255,
            green: 0,
            blue: 0,
        })
    );
}

#[test]
fn mixed_raster_matches_existing_vector_and_text_profiles() {
    let pdf = text_pdf(b"1 0 0 rg 0 0 12 12 re f 0 G 2 w 4 20 m 20 20 l S");
    assert_eq!(
        rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap()
    );
    let pdf = text_pdf(b"BT /F1 1000 Tf 4.5 4 Td (AA) Tj ET");
    assert_eq!(
        rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_text_page(&pdf, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn mixed_raster_rejects_interleaved_construction_objects() {
    let pdf = text_pdf(b"0 0 m BT /F1 1000 Tf (A) Tj ET");
    assert!(matches!(
        rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Vector(_))
    ));
    let pdf = text_pdf(b"BT /F1 1000 Tf 0 0 10 10 re f ET");
    assert!(matches!(
        rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Layout(_))
    ));
}

#[test]
fn mixed_raster_rejects_unsupported_late_paints_and_unbalanced_stack() {
    for content in [
        b"0 0 4 4 re f BT /F1 1000 Tf (B) Tj ET".as_slice(),
        b"BT /F1 1000 Tf (A) Tj ET 0 0 10 10 re W n".as_slice(),
        b"q 0 0 4 4 re f BT /F1 1000 Tf (A) Tj ET".as_slice(),
    ] {
        let pdf = text_pdf(content);
        assert!(rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).is_err());
    }
}

#[test]
fn mixed_raster_composites_fractional_text_before_resolving_samples() {
    let pdf = text_pdf(
        b"1 0 0 rg 0 0 64 48 re f 0 0 1 rg BT /F1 1000 Tf 4.5 4 Td (A) Tj ET",
    );
    let raster = rasterize_classic_mixed_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(
        raster.pixel(4, 34),
        Some(PdfRgb8 {
            red: 128,
            green: 0,
            blue: 128,
        })
    );
}
