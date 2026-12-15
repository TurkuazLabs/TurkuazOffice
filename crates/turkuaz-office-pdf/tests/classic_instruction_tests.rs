// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_instruction_tests.rs
// Amac: Sayfa icerik komutlari ve guvenlik sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Classic PDF fixtures; syntax-only instruction contract
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicGraphicsError, ClassicGraphicsState, ClassicInstructionError, ContentSyntaxError,
    GraphicsStateError, MAX_CONTENT_INSTRUCTIONS, MAX_CONTENT_OPERANDS, MAX_GRAPHICS_STATE_DEPTH,
    PdfAffineMatrix, PdfDeviceColor, PdfEnvelope, PdfObjectReference, PdfValue,
    read_classic_graphics_state, read_classic_page_instructions, read_pdf_envelope,
};

fn fixture(payloads: &[&[u8]]) -> PdfEnvelope {
    fixture_with_geometry(payloads, "")
}

fn fixture_with_geometry(payloads: &[&[u8]], geometry: &str) -> PdfEnvelope {
    use std::fmt::Write;
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut references = String::new();
    for index in 0..payloads.len() {
        write!(&mut references, "{} 0 R ", index + 4).unwrap();
    }
    let page =
        format!("<< /Type /Page /Parent 2 0 R /Contents [{references}] {geometry} >>\nendobj\n");
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n".to_vec(),
        page.into_bytes(),
    ];
    for payload in payloads {
        let mut stream = format!("<< /Length {} >>\nstream\n", payload.len()).into_bytes();
        stream.extend_from_slice(payload);
        stream.extend_from_slice(b"\nendstream\nendobj\n");
        objects.push(stream);
    }
    let size = objects.len() + 1;
    let mut records = format!("0 {size}\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(&mut records, "{:010} 00000 n ", body.len()).unwrap();
        body.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let xref = body.len();
    body.extend_from_slice(
        format!(
            "xref\n{records}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .as_bytes(),
    );
    read_pdf_envelope(body.as_slice()).unwrap()
}

fn reference(object_number: u32) -> PdfObjectReference {
    PdfObjectReference {
        object_number,
        generation: 0,
    }
}

#[test]
fn reads_graphics_and_text_instructions_with_exact_offsets() {
    let payload = b"q 1 0 0 1 5.5 7 cm\n0 0 10 20 re f Q\nBT /F#31 12 Tf (Hello) Tj ET";
    let pdf = fixture(&[payload]);
    let result = read_classic_page_instructions(&pdf, 0).unwrap();
    let names: Vec<_> = result
        .instructions
        .iter()
        .map(|item| item.operator)
        .collect();
    assert_eq!(names, ["q", "cm", "re", "f", "Q", "BT", "Tf", "Tj", "ET"]);
    assert_eq!(
        result.instructions[1].operands[4],
        PdfValue::Real("5.5".into())
    );
    assert_eq!(
        result.instructions[6].operands[0],
        PdfValue::Name(b"F1".to_vec())
    );
    assert_eq!(
        result.instructions[7].operands[0],
        PdfValue::LiteralString(b"Hello".to_vec())
    );
    assert_eq!(result.instructions[1].byte_offset, 16);
    assert_eq!(result.instructions[1].stream, reference(4));
}

#[test]
fn parses_literal_escapes_nested_strings_and_hex_arrays() {
    let pdf = fixture(&[b"[(A\\nB\\050C\\051(D)\\377\\\r\nZ) -120 <4f2>] TJ"]);
    let result = read_classic_page_instructions(&pdf, 0).unwrap();
    assert_eq!(
        result.instructions[0].operands,
        [PdfValue::Array(vec![
            PdfValue::LiteralString(b"A\nB(C)(D)\xffZ".to_vec()),
            PdfValue::Integer(-120),
            PdfValue::HexString(vec![0x4f, 0x20]),
        ])]
    );
}

#[test]
fn keeps_stream_order_and_ignores_comments() {
    let pdf = fixture(&[b"% fake BT\nq", b"Q % trailing"]);
    let result = read_classic_page_instructions(&pdf, 0).unwrap();
    assert_eq!(result.instructions.len(), 2);
    assert_eq!(result.instructions[0].stream, reference(4));
    assert_eq!(result.instructions[1].stream, reference(5));
}

#[test]
fn rejects_unknown_operators_inline_images_and_wrong_shapes() {
    for (bytes, expected) in [
        (
            b"BI /W 1 ID x EI".as_slice(),
            ContentSyntaxError::UnsupportedOperator,
        ),
        (b"1 0 R".as_slice(), ContentSyntaxError::UnsupportedOperator),
        (b"1 2 re".as_slice(), ContentSyntaxError::InvalidOperands),
        (b"12 /F1 Tf".as_slice(), ContentSyntaxError::InvalidOperands),
        (
            b"[(x) /Bad] TJ".as_slice(),
            ContentSyntaxError::InvalidOperands,
        ),
        (b"1 2".as_slice(), ContentSyntaxError::DanglingOperands),
    ] {
        let pdf = fixture(&[bytes]);
        assert!(matches!(
            read_classic_page_instructions(&pdf, 0),
            Err(ClassicInstructionError::Syntax { error, .. }) if error == expected
        ));
    }
}

#[test]
fn rejects_unterminated_and_cross_stream_operands() {
    let pdf = fixture(&[b"(unterminated Tj"]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax {
            error: ContentSyntaxError::Operand(_),
            ..
        })
    ));
    let pdf = fixture(&[b"1 2", b"m"]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax {
            error: ContentSyntaxError::DanglingOperands,
            ..
        })
    ));
}

#[test]
fn bounds_operand_and_instruction_counts() {
    let many = b"1 ".repeat(MAX_CONTENT_OPERANDS + 1);
    let pdf = fixture(&[&many]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax {
            error: ContentSyntaxError::OperandCountLimit,
            ..
        })
    ));
    let many = b"q ".repeat(MAX_CONTENT_INSTRUCTIONS + 1);
    let pdf = fixture(&[&many]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax {
            error: ContentSyntaxError::InstructionLimit,
            ..
        })
    ));
}

#[test]
fn accepts_empty_page_without_instructions() {
    let pdf = fixture(&[]);
    assert!(
        read_classic_page_instructions(&pdf, 0)
            .unwrap()
            .instructions
            .is_empty()
    );
}

#[test]
fn graphics_state_defaults_and_empty_page() {
    let pdf = fixture(&[]);
    let state = read_classic_graphics_state(&pdf, 0).unwrap();
    assert_eq!(state.state, ClassicGraphicsState::default());
    assert_eq!(state.maximum_stack_depth, 0);
}

#[test]
fn graphics_state_composes_noncommuting_matrices() {
    let pdf = fixture(&[b"1 0 0 1 10 20 cm 2 0 0 3 4 5 cm"]);
    let result = read_classic_graphics_state(&pdf, 0).unwrap();
    assert_eq!(
        result.state.matrix,
        PdfAffineMatrix([2.0, 0.0, 0.0, 3.0, 14.0, 25.0])
    );
}

#[test]
fn graphics_state_saves_and_restores_all_parameters_across_streams() {
    let pdf = fixture(&[
        b"2 w 1 J 2 j 5 M [3 4] 1 d 1 0 0 rg .5 G q",
        b"3 w 2 J 1 j 8 M [] 0 d 0 0 1 rg 1 0 0 0 K 2 0 0 2 0 0 cm q",
        b"4 w Q Q",
    ]);
    let result = read_classic_graphics_state(&pdf, 0).unwrap();
    let expected = ClassicGraphicsState {
        line_width: 2.0,
        line_cap: 1,
        line_join: 2,
        miter_limit: 5.0,
        dash_pattern: vec![3.0, 4.0],
        dash_phase: 1.0,
        fill: PdfDeviceColor::Rgb([1.0, 0.0, 0.0]),
        stroke: PdfDeviceColor::Gray(0.5),
        ..ClassicGraphicsState::default()
    };
    assert_eq!(result.state, expected);
    assert_eq!(result.maximum_stack_depth, 2);
}

#[test]
fn graphics_state_clips_device_colors_without_conversion() {
    let pdf = fixture(&[b"-1 .5 2 rg 0 .25 .75 1 K"]);
    let state = read_classic_graphics_state(&pdf, 0).unwrap().state;
    assert_eq!(state.fill, PdfDeviceColor::Rgb([0.0, 0.5, 1.0]));
    assert_eq!(state.stroke, PdfDeviceColor::Cmyk([0.0, 0.25, 0.75, 1.0]));
}

#[test]
fn graphics_state_rejects_invalid_values_and_matrix_amplification() {
    for (bytes, expected) in [
        (b"-1 w".as_slice(), GraphicsStateError::InvalidOperand),
        (b"0 M".as_slice(), GraphicsStateError::InvalidOperand),
        (b"[0 0] 0 d".as_slice(), GraphicsStateError::InvalidOperand),
        (b"[1 -1] 0 d".as_slice(), GraphicsStateError::InvalidOperand),
        (b"[1] -1 d".as_slice(), GraphicsStateError::InvalidOperand),
        (b"1000000001 w".as_slice(), GraphicsStateError::NumericLimit),
        (
            b"1000000000 0 0 1 0 0 cm 2 0 0 1 0 0 cm".as_slice(),
            GraphicsStateError::NumericLimit,
        ),
    ] {
        let pdf = fixture(&[bytes]);
        assert!(matches!(
            read_classic_graphics_state(&pdf, 0),
            Err(ClassicGraphicsError::State { error, .. }) if error == expected
        ));
    }
}

#[test]
fn graphics_state_rejects_unbalanced_and_excessive_stack() {
    let pdf = fixture(&[b"Q"]);
    assert!(matches!(
        read_classic_graphics_state(&pdf, 0),
        Err(ClassicGraphicsError::State {
            error: GraphicsStateError::StackUnderflow,
            ..
        })
    ));
    let pdf = fixture(&[b"q"]);
    assert_eq!(
        read_classic_graphics_state(&pdf, 0),
        Err(ClassicGraphicsError::UnbalancedStack)
    );
    let bytes = b"q ".repeat(MAX_GRAPHICS_STATE_DEPTH + 1);
    let pdf = fixture(&[&bytes]);
    assert!(matches!(
        read_classic_graphics_state(&pdf, 0),
        Err(ClassicGraphicsError::State {
            error: GraphicsStateError::StackLimit,
            ..
        })
    ));
}

#[test]
fn graphics_state_rejects_unimplemented_commands_instead_of_ignoring_them() {
    for bytes in [b"/X Do".as_slice(), b"/G gs", b"0 0 5 5 re", b"BT", b"W"] {
        let pdf = fixture(&[bytes]);
        assert!(matches!(
            read_classic_graphics_state(&pdf, 0),
            Err(ClassicGraphicsError::State {
                error: GraphicsStateError::UnsupportedInstruction,
                ..
            })
        ));
    }
}

fn vector_point(x: f64, y: f64) -> turkuaz_office_pdf::PdfPoint {
    turkuaz_office_pdf::PdfPoint { x, y }
}

#[test]
fn vector_path_expands_negative_rectangle_and_preserves_fill_rule() {
    use turkuaz_office_pdf::{PdfFillRule, PdfPaintMode, PdfPathSegment, read_classic_vector_page};

    let pdf = fixture(&[b"10 20 -3 4 re f*"]);
    let page = read_classic_vector_page(&pdf, 0).unwrap();
    assert_eq!(page.paints.len(), 1);
    assert_eq!(
        page.paints[0].mode,
        PdfPaintMode::Fill(PdfFillRule::EvenOdd)
    );
    assert_eq!(
        page.paints[0].segments,
        [
            PdfPathSegment::Move(vector_point(10.0, 20.0)),
            PdfPathSegment::Line(vector_point(7.0, 20.0)),
            PdfPathSegment::Line(vector_point(7.0, 24.0)),
            PdfPathSegment::Line(vector_point(10.0, 24.0)),
            PdfPathSegment::Close,
        ]
    );
}

#[test]
fn vector_path_expands_cubic_shorthand_and_close_continuation() {
    use turkuaz_office_pdf::{PdfPathSegment, read_classic_vector_page};

    let pdf = fixture(&[b"1 2 m 3 4 5 6 v 7 8 9 10 y h 11 12 l S"]);
    let page = read_classic_vector_page(&pdf, 0).unwrap();
    assert_eq!(
        page.paints[0].segments,
        [
            PdfPathSegment::Move(vector_point(1.0, 2.0)),
            PdfPathSegment::Cubic {
                control1: vector_point(1.0, 2.0),
                control2: vector_point(3.0, 4.0),
                end: vector_point(5.0, 6.0),
            },
            PdfPathSegment::Cubic {
                control1: vector_point(7.0, 8.0),
                control2: vector_point(9.0, 10.0),
                end: vector_point(9.0, 10.0),
            },
            PdfPathSegment::Close,
            PdfPathSegment::Move(vector_point(1.0, 2.0)),
            PdfPathSegment::Line(vector_point(11.0, 12.0)),
        ]
    );
}

#[test]
fn vector_path_preserves_open_fill_stroke_and_explicit_close() {
    use turkuaz_office_pdf::{PdfFillRule, PdfPaintMode, PdfPathSegment, read_classic_vector_page};

    let pdf = fixture(&[b"0 0 m 1 2 l B 0 0 m 1 2 l b*"]);
    let page = read_classic_vector_page(&pdf, 0).unwrap();
    assert_eq!(
        page.paints[0].mode,
        PdfPaintMode::FillStroke(PdfFillRule::NonZero)
    );
    assert_eq!(page.paints[0].segments.len(), 2);
    assert_eq!(
        page.paints[1].mode,
        PdfPaintMode::FillStroke(PdfFillRule::EvenOdd)
    );
    assert_eq!(page.paints[1].segments.last(), Some(&PdfPathSegment::Close));
}

#[test]
fn vector_path_snapshots_state_and_carries_paths_across_streams() {
    use turkuaz_office_pdf::read_classic_vector_page;

    let pdf = fixture(&[
        b"q 2 w 1 0 0 rg 2 0 0 2 4 5 cm 0 0 m",
        b"2 3 l S Q 0 0 1 1 re f",
    ]);
    let page = read_classic_vector_page(&pdf, 0).unwrap();
    assert_eq!(page.paints[0].stream, reference(5));
    assert_eq!(
        page.paints[0].state.matrix,
        PdfAffineMatrix([2.0, 0.0, 0.0, 2.0, 4.0, 5.0])
    );
    assert_eq!(
        page.paints[0].state.fill,
        PdfDeviceColor::Rgb([1.0, 0.0, 0.0])
    );
    assert_eq!(page.paints[1].state, ClassicGraphicsState::default());
}

#[test]
fn vector_path_discards_n_and_empty_paints() {
    use turkuaz_office_pdf::read_classic_vector_page;

    let pdf = fixture(&[b"n S f 0 0 1 1 re n"]);
    assert!(read_classic_vector_page(&pdf, 0).unwrap().paints.is_empty());
}

#[test]
fn vector_path_rejects_missing_points_and_state_inside_paths() {
    use turkuaz_office_pdf::{ClassicVectorError, VectorPathError, read_classic_vector_page};

    for (bytes, expected) in [
        (b"1 2 l S".as_slice(), VectorPathError::MissingCurrentPoint),
        (b"h".as_slice(), VectorPathError::MissingCurrentPoint),
        (b"0 0 m q".as_slice(), VectorPathError::StateInsidePath),
        (
            b"0 0 1 1 re W n".as_slice(),
            VectorPathError::UnsupportedClipping,
        ),
        (
            b"1000000000 0 1 1 re f".as_slice(),
            VectorPathError::State(GraphicsStateError::NumericLimit),
        ),
    ] {
        let pdf = fixture(&[bytes]);
        assert!(matches!(
            read_classic_vector_page(&pdf, 0),
            Err(ClassicVectorError::Path { error, .. }) if error == expected
        ));
    }
}

#[test]
fn vector_path_rejects_incomplete_path_or_stack() {
    use turkuaz_office_pdf::{ClassicVectorError, read_classic_vector_page};

    let pdf = fixture(&[b"0 0 m"]);
    assert_eq!(
        read_classic_vector_page(&pdf, 0),
        Err(ClassicVectorError::IncompletePath)
    );
    let pdf = fixture(&[b"q"]);
    assert_eq!(
        read_classic_vector_page(&pdf, 0),
        Err(ClassicVectorError::UnbalancedStack)
    );
}

#[test]
fn vector_path_bounds_aggregate_segments_and_paint_snapshots() {
    use turkuaz_office_pdf::{
        ClassicVectorError, MAX_VECTOR_PAINTS, MAX_VECTOR_SEGMENTS, VectorPathError,
        read_classic_vector_page,
    };

    let bytes = b"0 0 1 1 re n ".repeat(MAX_VECTOR_SEGMENTS / 5 + 1);
    let pdf = fixture(&[&bytes]);
    assert!(matches!(
        read_classic_vector_page(&pdf, 0),
        Err(ClassicVectorError::Path {
            error: VectorPathError::SegmentLimit,
            ..
        })
    ));
    let bytes = b"0 0 m S ".repeat(MAX_VECTOR_PAINTS + 1);
    let pdf = fixture(&[&bytes]);
    assert!(matches!(
        read_classic_vector_page(&pdf, 0),
        Err(ClassicVectorError::Path {
            error: VectorPathError::PaintLimit,
            ..
        })
    ));
}

fn raster_rgb(red: u8, green: u8, blue: u8) -> turkuaz_office_pdf::PdfRgb8 {
    turkuaz_office_pdf::PdfRgb8 { red, green, blue }
}

#[test]
fn raster_fill_draws_rectangle_and_preserves_white_background() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(&[b"1 0 0 rg 1 1 2 2 re f"], "/MediaBox [0 0 4 4]");
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.dimensions(), (4, 4));
    for y in 0..4 {
        for x in 0..4 {
            let expected = if (1..3).contains(&x) && (1..3).contains(&y) {
                raster_rgb(255, 0, 0)
            } else {
                raster_rgb(255, 255, 255)
            };
            assert_eq!(image.pixel(x, y), Some(expected));
        }
    }
    assert_eq!(image.pixel(4, 0), None);
    assert_eq!(image.pixels().len(), 16);
}

#[test]
fn raster_fill_distinguishes_even_odd_and_nonzero() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    for (operator, expected) in [("f*", 255), ("f", 0)] {
        let content = format!("0 0 6 6 re 2 2 2 2 re {operator}");
        let pdf = fixture_with_geometry(&[content.as_bytes()], "/MediaBox [0 0 6 6]");
        let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
        assert_eq!(image.pixel(0, 0), Some(raster_rgb(0, 0, 0)));
        assert_eq!(
            image.pixel(2, 2),
            Some(raster_rgb(expected, expected, expected))
        );
    }
}

#[test]
fn raster_fill_closes_open_triangle_and_overpaints_in_order() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(
        &[b"1 0 0 rg 0 0 4 4 re f 0 0 1 rg 0 0 m 4 0 l 0 4 l f"],
        "/MediaBox [0 0 4 4]",
    );
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(0, 3), Some(raster_rgb(0, 0, 255)));
    assert_eq!(image.pixel(3, 0), Some(raster_rgb(255, 0, 0)));
}

#[test]
fn raster_fill_applies_ctm_crop_rotation_and_clipping() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(
        &[b"1 0 0 1 11 21 cm 0 0 2 1 re f"],
        "/MediaBox [10 20 14 23] /Rotate 90",
    );
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.dimensions(), (3, 4));
    assert_eq!(image.pixel(1, 1), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(1, 2), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(2, 1), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_fill_handles_offpage_and_fractional_crop() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(&[b"-100 -100 200 200 re f"], "/MediaBox [0 0 2.25 2.25]");
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.dimensions(), (3, 3));
    assert_eq!(image.pixel(1, 1), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(2, 1), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(1, 2), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_fill_rejects_stroke_without_partial_output() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_fill_page};

    let pdf = fixture_with_geometry(&[b"0 0 1 1 re S"], "/MediaBox [0 0 4 4]");
    assert!(matches!(
        rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::UnsupportedPaintMode,
            ..
        })
    ));
}

#[test]
fn raster_fill_rejects_allocation_and_work_amplification() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_fill_page};

    let pdf = fixture_with_geometry(&[], "/MediaBox [0 0 5000 5000]");
    assert_eq!(
        rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Raster(RasterError::AllocationLimit))
    );
    let mut bytes = b"0 0 1 1000 re ".repeat(5000);
    bytes.extend_from_slice(b"f");
    let pdf = fixture_with_geometry(&[&bytes], "/MediaBox [0 0 2 1000]");
    assert!(matches!(
        rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::WorkLimit,
            ..
        })
    ));
}

#[test]
fn raster_cubic_fill_draws_curved_cap() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(&[b"0 0 m 0 8 8 8 8 0 c f"], "/MediaBox [0 0 8 8]");
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(3, 3), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(3, 0), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(0, 2), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_cubic_fill_preserves_coincident_endpoint_loop() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let pdf = fixture_with_geometry(&[b"4 1 m 0 9 8 9 4 1 c f"], "/MediaBox [0 0 8 8]");
    let image = rasterize_classic_fill_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(3, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(0, 0), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_cubic_flat_segment_matches_polygon() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let curved = fixture_with_geometry(
        &[b"0 0 m 1 0 3 0 4 0 c 4 4 l 0 4 l f"],
        "/MediaBox [0 0 4 4]",
    );
    let straight = fixture_with_geometry(&[b"0 0 4 4 re f"], "/MediaBox [0 0 4 4]");
    assert_eq!(
        rasterize_classic_fill_page(&curved, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_fill_page(&straight, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_cubic_subdivision_uses_projected_scale() {
    use turkuaz_office_pdf::rasterize_classic_fill_page;

    let scaled = fixture_with_geometry(
        &[b"2 0 0 2 0 0 cm 0 0 m 0 4 4 4 4 0 c f"],
        "/MediaBox [0 0 8 8]",
    );
    let direct = fixture_with_geometry(&[b"0 0 m 0 8 8 8 8 0 c f"], "/MediaBox [0 0 8 8]");
    assert_eq!(
        rasterize_classic_fill_page(&scaled, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_fill_page(&direct, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_cubic_rejects_excessive_subdivision() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_fill_page};

    let pdf = fixture_with_geometry(
        &[b"0 0 m 0 750000000 750000000 750000000 750000000 0 c f"],
        "/MediaBox [0 0 1 1]",
    );
    assert!(matches!(
        rasterize_classic_fill_page(&pdf, 0, 1200.0, 64.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::CurveSubdivisionLimit
                | RasterError::EdgeLimit
                | RasterError::WorkLimit,
            ..
        })
    ));
}

#[test]
fn raster_stroke_butt_and_square_caps() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    for (cap, expected) in [(0, 255), (2, 0)] {
        let bytes = format!("2 w {cap} J 2 3 m 5 3 l S");
        let pdf = fixture_with_geometry(&[bytes.as_bytes()], "/MediaBox [0 0 7 6]");
        let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
        assert_eq!(image.pixel(3, 2), Some(raster_rgb(0, 0, 0)));
        assert_eq!(
            image.pixel(1, 2),
            Some(raster_rgb(expected, expected, expected))
        );
        assert_eq!(
            image.pixel(5, 3),
            Some(raster_rgb(expected, expected, expected))
        );
        assert_eq!(image.pixel(3, 1), Some(raster_rgb(255, 255, 255)));
    }
}

#[test]
fn raster_stroke_miter_and_bevel_joins() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    for (join, limit, expected) in [(0, 10, 0), (0, 1, 255), (2, 10, 255)] {
        let bytes = format!("4 w {join} j {limit} M 2 4 m 6 4 l 6 8 l S");
        let pdf = fixture_with_geometry(&[bytes.as_bytes()], "/MediaBox [0 0 10 10]");
        let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
        assert_eq!(
            image.pixel(7, 7),
            Some(raster_rgb(expected, expected, expected))
        );
        assert_eq!(image.pixel(5, 5), Some(raster_rgb(0, 0, 0)));
    }
}

#[test]
fn raster_stroke_closed_rectangle_and_fill_then_stroke() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"1 0 0 rg 0 0 1 RG 2 w 2 2 4 4 re B"],
        "/MediaBox [0 0 8 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(3, 3), Some(raster_rgb(255, 0, 0)));
    assert_eq!(image.pixel(1, 1), Some(raster_rgb(0, 0, 255)));
    assert_eq!(image.pixel(2, 3), Some(raster_rgb(0, 0, 255)));
    assert_eq!(image.pixel(0, 0), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_stroke_outline_is_transformed_in_user_space() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 0 0 3 0 0 cm 2 w 1 1 m 3 1 l S"],
        "/MediaBox [0 0 8 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(2, 2), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(5, 7), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(1, 4), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(3, 1), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_stroke_rejects_unsupported_styles_and_curves() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    for (bytes, expected) in [
        (
            b"[0 1] 0 d 1 1 m 3 3 l S".as_slice(),
            RasterError::UnsupportedStroke,
        ),
        (b"1 1 m 1 1 l S".as_slice(), RasterError::UnsupportedStroke),
        (
            b"1 1 m 1 2 3 2 3 3 c S".as_slice(),
            RasterError::UnsupportedCurve,
        ),
    ] {
        let pdf = fixture_with_geometry(&[bytes], "/MediaBox [0 0 4 4]");
        assert!(matches!(
            rasterize_classic_path_page(&pdf, 0, 72.0, 1.0),
            Err(ClassicRasterError::Paint { error, .. }) if error == expected
        ));
    }
}

#[test]
fn raster_stroke_round_caps_exclude_square_corners() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"4 w 1 J 3 4 m 7 4 l S"], "/MediaBox [0 0 10 8]");
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(1, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(8, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(1, 5), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(8, 5), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_stroke_round_join_extends_beyond_bevel_without_miter_tip() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    for (join, expected) in [(1, 0), (2, 255)] {
        let bytes = format!("8 w {join} j 2 6 m 8 6 l 8 12 l S");
        let pdf = fixture_with_geometry(&[bytes.as_bytes()], "/MediaBox [0 0 16 16]");
        let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
        assert_eq!(
            image.pixel(11, 11),
            Some(raster_rgb(expected, expected, expected))
        );
        assert_eq!(image.pixel(11, 13), Some(raster_rgb(255, 255, 255)));
    }
}

#[test]
fn raster_stroke_round_cap_uses_anisotropic_transform() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 0 0 1 0 0 cm 4 w 1 J 3 4 m 5 4 l S"],
        "/MediaBox [0 0 16 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(2, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(13, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(2, 5), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_stroke_round_subdivision_is_bounded() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(&[b"1000000000 w 1 J 1 1 m 2 2 l S"], "/MediaBox [0 0 4 4]");
    assert!(matches!(
        rasterize_classic_path_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::RoundSubdivisionLimit,
            ..
        })
    ));
}

#[test]
fn raster_dash_draws_alternating_intervals() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"2 w [2 2] 0 d 1 3 m 11 3 l S"], "/MediaBox [0 0 12 6]");
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    for (x, expected) in [(1, 0), (2, 0), (3, 255), (4, 255), (5, 0), (7, 255), (9, 0)] {
        assert_eq!(
            image.pixel(x, 2),
            Some(raster_rgb(expected, expected, expected))
        );
    }
}

#[test]
fn raster_dash_repeats_odd_arrays_and_normalizes_phase() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"2 w [2 1 1] 0 d 0 3 m 8 3 l S"], "/MediaBox [0 0 8 6]");
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    for (x, expected) in [0, 0, 255, 0, 255, 255, 0, 255].into_iter().enumerate() {
        assert_eq!(
            image.pixel(u32::try_from(x).unwrap(), 2),
            Some(raster_rgb(expected, expected, expected))
        );
    }
    let a = fixture_with_geometry(&[b"2 w [2 1 1] 9 d 0 3 m 8 3 l S"], "/MediaBox [0 0 8 6]");
    let b = fixture_with_geometry(&[b"2 w [2 1 1] 1 d 0 3 m 8 3 l S"], "/MediaBox [0 0 8 6]");
    let shifted = rasterize_classic_path_page(&a, 0, 72.0, 1.0).unwrap();
    assert_eq!(
        shifted,
        rasterize_classic_path_page(&b, 0, 72.0, 1.0).unwrap()
    );
    assert_eq!(shifted.pixel(0, 2), Some(raster_rgb(0, 0, 0)));
    assert_eq!(shifted.pixel(1, 2), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_dash_preserves_join_across_original_vertex() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 w [8 2] 0 d 2 2 m 6 2 l 6 6 l S"],
        "/MediaBox [0 0 8 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(6, 6), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(6, 1), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_dash_restarts_phase_on_each_subpath() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 w [2 2] 0 d 1 2 m 4 2 l 1 5 m 4 5 l S"],
        "/MediaBox [0 0 6 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    for y in [3, 6] {
        assert_eq!(image.pixel(1, y), Some(raster_rgb(0, 0, 0)));
        assert_eq!(image.pixel(3, y), Some(raster_rgb(255, 255, 255)));
    }
}

#[test]
fn raster_dash_caps_extend_each_visible_run() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 w 2 J [2 4] 0 d 2 3 m 10 3 l S"],
        "/MediaBox [0 0 12 6]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(1, 2), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(4, 2), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(5, 2), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_dash_rejects_zero_entries_and_amplification() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    for (bytes, expected) in [
        (
            b"[0 2] 0 d 1 1 m 5 1 l S".as_slice(),
            RasterError::UnsupportedStroke,
        ),
        (
            b"[.000001 .000001] 0 d 0 1 m 1000 1 l S".as_slice(),
            RasterError::DashLimit,
        ),
    ] {
        let pdf = fixture_with_geometry(&[bytes], "/MediaBox [0 0 8 8]");
        assert!(matches!(
            rasterize_classic_path_page(&pdf, 0, 72.0, 1.0),
            Err(ClassicRasterError::Paint { error, .. }) if error == expected
        ));
    }
}

#[test]
fn raster_stroke_round_cubic_draws_arch_not_chord() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 w 1 J 1 j 2 2 m 2 10 10 10 10 2 c S"],
        "/MediaBox [0 0 12 12]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(5, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(5, 9), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(1, 9), Some(raster_rgb(0, 0, 0)));
}

#[test]
fn raster_stroke_flat_round_cubic_matches_line() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let curve = fixture_with_geometry(
        &[b"2 w 1 J 1 j 2 3 m 3 3 5 3 6 3 c S"],
        "/MediaBox [0 0 8 6]",
    );
    let line = fixture_with_geometry(&[b"2 w 1 J 1 j 2 3 m 6 3 l S"], "/MediaBox [0 0 8 6]");
    assert_eq!(
        rasterize_classic_path_page(&curve, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_path_page(&line, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_stroke_round_cubic_preserves_anisotropic_ctm() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 0 0 1 0 0 cm 2 w 1 J 1 j 1 2 m 1 10 5 10 5 2 c S"],
        "/MediaBox [0 0 12 12]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(5, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(0, 9), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(5, 9), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_stroke_round_cubic_rejects_dashed_curves() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(
        &[b"1 J 1 j [2 2] 0 d 1 1 m 1 2 3 2 3 3 c S"],
        "/MediaBox [0 0 4 4]",
    );
    assert!(matches!(
        rasterize_classic_path_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::UnsupportedCurve,
            ..
        })
    ));
}

#[test]
fn raster_stroke_round_cubic_bounds_subdivision() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(
        &[b"1 J 1 j 0 0 m 0 750000000 750000000 750000000 750000000 0 c S"],
        "/MediaBox [0 0 1 1]",
    );
    assert!(matches!(
        rasterize_classic_path_page(&pdf, 0, 1200.0, 64.0),
        Err(ClassicRasterError::Paint {
            error: RasterError::CurveSubdivisionLimit
                | RasterError::EdgeLimit
                | RasterError::WorkLimit,
            ..
        })
    ));
}

#[test]
fn raster_dash_closed_seam_joins_first_and_last_runs() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"2 w [6 4] 0 d 2 2 4 4 re S"], "/MediaBox [0 0 8 8]");
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    // Both painted runs meet at the original bottom-left corner.
    assert_eq!(image.pixel(1, 6), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(6, 2), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(3, 3), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_dash_closed_seam_does_not_join_across_initial_gap() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"2 w [6 4] 6 d 2 2 4 4 re S"], "/MediaBox [0 0 8 8]");
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(1, 6), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(1, 5), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(3, 6), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_dash_fully_painted_closed_loop_matches_solid() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let dashed = fixture_with_geometry(&[b"2 w [20 2] 0 d 2 2 4 4 re S"], "/MediaBox [0 0 8 8]");
    let solid = fixture_with_geometry(&[b"2 w 2 2 4 4 re S"], "/MediaBox [0 0 8 8]");
    assert_eq!(
        rasterize_classic_path_page(&dashed, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_path_page(&solid, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_dash_explicit_return_before_close_matches_rectangle() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let explicit = fixture_with_geometry(
        &[b"2 w [6 4] 0 d 2 2 m 6 2 l 6 6 l 2 6 l 2 2 l h S"],
        "/MediaBox [0 0 8 8]",
    );
    let rectangle = fixture_with_geometry(&[b"2 w [6 4] 0 d 2 2 4 4 re S"], "/MediaBox [0 0 8 8]");
    assert_eq!(
        rasterize_classic_path_page(&explicit, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_path_page(&rectangle, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_dash_closed_subpaths_restart_independently() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 w [6 4] 0 d 2 2 4 4 re 10 2 4 4 re S"],
        "/MediaBox [0 0 16 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(1, 6), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(9, 6), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(6, 2), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(14, 2), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_hairline_is_one_pixel_at_identity_and_zoom() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(&[b"0 w 1 2 m 5 2 l S"], "/MediaBox [0 0 6 6]");
    for (zoom, x, row) in [(1.0, 2, 3), (2.0, 4, 7)] {
        let image = rasterize_classic_path_page(&pdf, 0, 72.0, zoom).unwrap();
        assert_eq!(image.pixel(x, row), Some(raster_rgb(0, 0, 0)));
        assert_eq!(image.pixel(x, row - 1), Some(raster_rgb(255, 255, 255)));
        assert_eq!(image.pixel(x, row + 1), Some(raster_rgb(255, 255, 255)));
    }
}

#[test]
fn raster_hairline_width_ignores_anisotropic_ctm() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 0 0 3 0 0 cm 0 w 1 1 m 3 1 l S"],
        "/MediaBox [0 0 8 8]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(3, 4), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(3, 3), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(3, 5), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_hairline_dash_lengths_are_resolved_before_projection() {
    use turkuaz_office_pdf::rasterize_classic_path_page;

    let pdf = fixture_with_geometry(
        &[b"2 0 0 1 0 0 cm 0 w [1 1] 0 d 0 2 m 4 2 l S"],
        "/MediaBox [0 0 8 4]",
    );
    let image = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    for (x, expected) in [(0, 0), (1, 0), (2, 255), (3, 255), (4, 0)] {
        assert_eq!(
            image.pixel(x, 1),
            Some(raster_rgb(expected, expected, expected))
        );
        assert_eq!(image.pixel(x, 2), Some(raster_rgb(255, 255, 255)));
    }
}

#[test]
fn raster_hairline_rejects_collapsed_and_curved_paths() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_path_page};

    for (bytes, expected) in [
        (
            b"0 0 0 0 0 0 cm 0 w 1 1 m 3 3 l S".as_slice(),
            RasterError::UnsupportedStroke,
        ),
        (
            b"0 w 1 J 1 j 1 1 m 1 2 3 2 3 3 c S".as_slice(),
            RasterError::UnsupportedCurve,
        ),
    ] {
        let pdf = fixture_with_geometry(&[bytes], "/MediaBox [0 0 4 4]");
        assert!(matches!(
            rasterize_classic_path_page(&pdf, 0, 72.0, 1.0),
            Err(ClassicRasterError::Paint { error, .. }) if error == expected
        ));
    }
}

#[test]
fn raster_aa_preserves_integer_aligned_fill() {
    use turkuaz_office_pdf::{rasterize_classic_antialiased_page, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(&[b"1 0 0 rg 1 1 2 2 re f"], "/MediaBox [0 0 4 4]");
    assert_eq!(
        rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap(),
        rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap()
    );
}

#[test]
fn raster_aa_averages_partial_pixel_coverage() {
    use turkuaz_office_pdf::rasterize_classic_antialiased_page;

    let pdf = fixture_with_geometry(&[b"0 0 .5 1 re f"], "/MediaBox [0 0 2 1]");
    let image = rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.dimensions(), (2, 1));
    assert_eq!(image.pixel(0, 0), Some(raster_rgb(128, 128, 128)));
    assert_eq!(image.pixel(1, 0), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_aa_resolves_paint_order_at_sample_resolution() {
    use turkuaz_office_pdf::rasterize_classic_antialiased_page;

    let pdf = fixture_with_geometry(
        &[b"1 0 0 rg 0 0 1 1 re f 0 0 1 rg 0 0 .5 1 re f"],
        "/MediaBox [0 0 1 1]",
    );
    let image = rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(0, 0), Some(raster_rgb(128, 0, 128)));
}

#[test]
fn raster_aa_preserves_fractional_crop_and_output_dimensions() {
    use turkuaz_office_pdf::rasterize_classic_antialiased_page;

    let pdf = fixture_with_geometry(&[b"0 0 2 2 re f"], "/MediaBox [0 0 1.5 1.5]");
    let image = rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.dimensions(), (2, 2));
    assert_eq!(image.pixel(0, 0), Some(raster_rgb(0, 0, 0)));
    assert_eq!(image.pixel(1, 0), Some(raster_rgb(128, 128, 128)));
    assert_eq!(image.pixel(0, 1), Some(raster_rgb(128, 128, 128)));
    assert_eq!(image.pixel(1, 1), Some(raster_rgb(191, 191, 191)));
}

#[test]
fn raster_aa_preserves_nominal_hairline_width() {
    use turkuaz_office_pdf::rasterize_classic_antialiased_page;

    let pdf = fixture_with_geometry(&[b"0 w 1 2 m 5 2 l S"], "/MediaBox [0 0 6 6]");
    let image = rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap();
    assert_eq!(image.pixel(2, 3), Some(raster_rgb(128, 128, 128)));
    assert_eq!(image.pixel(2, 4), Some(raster_rgb(128, 128, 128)));
    assert_eq!(image.pixel(2, 2), Some(raster_rgb(255, 255, 255)));
    assert_eq!(image.pixel(2, 5), Some(raster_rgb(255, 255, 255)));
}

#[test]
fn raster_aa_enforces_sample_buffer_limit() {
    use turkuaz_office_pdf::{ClassicRasterError, RasterError, rasterize_classic_antialiased_page};

    let pdf = fixture_with_geometry(&[], "/MediaBox [0 0 3000 3000]");
    assert_eq!(
        rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0),
        Err(ClassicRasterError::Raster(RasterError::AllocationLimit))
    );
}

fn decode_test_png(png: &[u8]) -> ((u32, u32), Vec<u8>) {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    fn word(bytes: &[u8]) -> u32 {
        u32::from_be_bytes(bytes.try_into().unwrap())
    }
    // Independent bit-at-a-time CRC, unlike the encoder table.
    fn crc(bytes: &[u8]) -> u32 {
        let mut value = u32::MAX;
        for &byte in bytes {
            value ^= u32::from(byte);
            for _ in 0..8 {
                value = (value >> 1) ^ if value & 1 == 1 { 0xedb8_8320 } else { 0 };
            }
        }
        !value
    }

    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut offset = 8;
    let mut dimensions = (0, 0);
    let mut raw = Vec::new();
    for kind in [b"IHDR", b"IDAT", b"IEND"] {
        let length = usize::try_from(word(&png[offset..offset + 4])).unwrap();
        let start = offset + 4;
        let end = start + 4 + length;
        assert_eq!(&png[start..start + 4], kind);
        assert_eq!(word(&png[end..end + 4]), crc(&png[start..end]));
        let data = &png[start + 4..end];
        match kind {
            b"IHDR" => {
                assert_eq!(length, 13);
                dimensions = (word(&data[..4]), word(&data[4..8]));
                assert_eq!(&data[8..], &[8, 2, 0, 0, 0]);
            }
            b"IDAT" => {
                ZlibDecoder::new(data).read_to_end(&mut raw).unwrap();
            }
            b"IEND" => assert!(data.is_empty()),
            _ => unreachable!(),
        }
        offset = end + 4;
    }
    assert_eq!(offset, png.len());
    (dimensions, raw)
}

#[test]
fn raster_png_encodes_rgb8_rows_and_chunk_integrity() {
    use turkuaz_office_pdf::{encode_raster_png, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(
        &[b"1 0 0 rg 0 1 1 1 re f 0 1 0 rg 1 1 1 1 re f 0 0 1 rg 0 0 1 1 re f"],
        "/MediaBox [0 0 2 2]",
    );
    let page = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    let png = encode_raster_png(&page).unwrap();
    let (dimensions, raw) = decode_test_png(&png);
    assert_eq!(dimensions, (2, 2));
    assert_eq!(raw, [0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255]);
}

#[test]
fn raster_png_preserves_antialiased_pixel_values() {
    use turkuaz_office_pdf::{encode_raster_png, rasterize_classic_antialiased_page};

    let pdf = fixture_with_geometry(&[b"0 0 .5 1 re f"], "/MediaBox [0 0 2 1]");
    let page = rasterize_classic_antialiased_page(&pdf, 0, 72.0, 1.0).unwrap();
    let (dimensions, raw) = decode_test_png(&encode_raster_png(&page).unwrap());
    assert_eq!(dimensions, (2, 1));
    assert_eq!(raw, [0, 128, 128, 128, 255, 255, 255]);
}

#[test]
fn raster_png_is_deterministic_and_preserves_white_page() {
    use turkuaz_office_pdf::{encode_raster_png, rasterize_classic_path_page};

    let pdf = fixture_with_geometry(&[], "/MediaBox [0 0 3 2]");
    let page = rasterize_classic_path_page(&pdf, 0, 72.0, 1.0).unwrap();
    let first = encode_raster_png(&page).unwrap();
    assert_eq!(first, encode_raster_png(&page).unwrap());
    let (dimensions, raw) = decode_test_png(&first);
    assert_eq!(dimensions, (3, 2));
    assert_eq!(
        raw,
        [0, 255, 255, 255, 255, 255, 255, 255, 255, 255].repeat(2)
    );
}

fn text_fixture(payloads: &[&[u8]]) -> PdfEnvelope {
    fixture_with_geometry(
        payloads,
        "/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /FirstChar 65 /LastChar 66 /Widths [500 600] /FontDescriptor << /MissingWidth 250 >> >> >> >>",
    )
}

#[test]
fn text_layout_positions_codes_with_character_and_word_spacing() {
    use turkuaz_office_pdf::read_classic_text_page;

    let pdf = text_fixture(&[b"BT /F1 20 Tf 1 Tc 3 Tw 50 Tz 10 20 Td (A B) Tj ET"]);
    let page = read_classic_text_page(&pdf, 0).unwrap();
    assert_eq!(page.font_names, vec![b"F1".to_vec()]);
    assert_eq!(
        page.glyphs.iter().map(|g| g.code).collect::<Vec<_>>(),
        b"A B"
    );
    let g = &page.glyphs;
    assert_eq!(g[0].matrix.0, [10.0, 0.0, 0.0, 20.0, 10.0, 20.0]);
    assert_eq!(g[0].advance, 5.5);
    assert_eq!(g[1].matrix.0[4], 15.5);
    assert_eq!(g[1].advance, 4.5);
    assert_eq!(g[2].matrix.0[4], 20.0);
    assert_eq!(g[2].advance, 6.5);
}

#[test]
fn text_layout_tj_adjustments_are_scaled_and_signed() {
    use turkuaz_office_pdf::read_classic_text_page;

    let pdf = text_fixture(&[b"BT /F1 20 Tf 50 Tz [(A) 100 <42> -200 (A)] TJ ET"]);
    let page = read_classic_text_page(&pdf, 0).unwrap();
    let g = &page.glyphs;
    assert_eq!(g.len(), 3);
    assert_eq!(g[0].matrix.0[4], 0.0);
    assert_eq!(g[1].matrix.0[4], 4.0);
    assert_eq!(g[2].matrix.0[4], 12.0);
}

#[test]
fn text_layout_line_moves_use_line_matrix_and_quote_operators() {
    use turkuaz_office_pdf::read_classic_text_page;

    let pdf = text_fixture(&[
        b"BT /F1 10 Tf 5 50 Td 12 TL (A) Tj (B) ' 2 1 ( A) \" 3 -8 TD (B) Tj T* (A) Tj ET",
    ]);
    let page = read_classic_text_page(&pdf, 0).unwrap();
    let g = &page.glyphs;
    let origins: Vec<_> = g.iter().map(|g| (g.matrix.0[4], g.matrix.0[5])).collect();
    assert_eq!(
        origins,
        [
            (5.0, 50.0),
            (5.0, 38.0),
            (5.0, 26.0),
            (10.5, 26.0),
            (8.0, 18.0),
            (8.0, 10.0)
        ]
    );
}

#[test]
fn text_layout_combines_ctm_rotation_and_rise() {
    use turkuaz_office_pdf::read_classic_text_page;

    let pdf = text_fixture(&[
        b"q 2 0 0 3 4 5 cm 1 0 0 rg BT /F1 10 Tf 2 Ts 0 1 -1 0 10 20 Tm (AB) Tj ET Q",
    ]);
    let page = read_classic_text_page(&pdf, 0).unwrap();
    let g = &page.glyphs;
    assert_eq!(g[0].matrix.0, [0.0, 30.0, -20.0, 0.0, 20.0, 65.0]);
    assert_eq!(g[1].matrix.0, [0.0, 30.0, -20.0, 0.0, 20.0, 80.0]);
    assert_eq!(g[0].fill, PdfDeviceColor::Rgb([1.0, 0.0, 0.0]));
}

#[test]
fn text_layout_preserves_text_state_across_objects_and_streams_and_restores_q() {
    use turkuaz_office_pdf::read_classic_text_page;

    let pdf = text_fixture(&[
        b"/F1 10 Tf 2 Tc BT (A) Tj ET q",
        b"4 Tc BT (A) Tj ET Q BT (AA) Tj ET",
    ]);
    let page = read_classic_text_page(&pdf, 0).unwrap();
    let g = &page.glyphs;
    assert_eq!(
        g.iter().map(|g| g.advance).collect::<Vec<_>>(),
        [7.0, 9.0, 7.0, 7.0]
    );
    assert_eq!(g[2].matrix.0[4], 0.0);
    assert_eq!(g[3].matrix.0[4], 7.0);
    assert_eq!(g[0].stream, reference(4));
    assert_eq!(g[1].stream, reference(5));
}

#[test]
fn text_layout_retains_nonpainting_mode_and_rejects_clip_modes() {
    use turkuaz_office_pdf::{ClassicTextError, TextLayoutError, read_classic_text_page};

    let pdf = text_fixture(&[b"BT /F1 10 Tf 3 Tr (A) Tj ET"]);
    assert_eq!(
        read_classic_text_page(&pdf, 0).unwrap().glyphs[0].render_mode,
        3
    );
    let pdf = text_fixture(&[b"BT 4 Tr ET"]);
    assert!(matches!(
        read_classic_text_page(&pdf, 0),
        Err(ClassicTextError::State {
            error: TextLayoutError::UnsupportedRenderMode,
            ..
        })
    ));
}

#[test]
fn text_layout_rejects_invalid_state_transitions_and_mixed_path_programs() {
    use turkuaz_office_pdf::{ClassicTextError, TextLayoutError, read_classic_text_page};

    for (payload, expected) in [
        (b"BT BT ET".as_slice(), TextLayoutError::NestedText),
        (b"ET".as_slice(), TextLayoutError::OutsideText),
        (b"(A) Tj".as_slice(), TextLayoutError::OutsideText),
        (b"BT (A) Tj ET".as_slice(), TextLayoutError::MissingFont),
        (
            b"BT /Unknown 12 Tf ET".as_slice(),
            TextLayoutError::UnknownFont,
        ),
        (
            b"0 0 1 1 re f".as_slice(),
            TextLayoutError::UnsupportedInstruction,
        ),
    ] {
        let pdf = text_fixture(&[payload]);
        assert!(
            matches!(read_classic_text_page(&pdf, 0), Err(ClassicTextError::State { error, .. }) if error == expected)
        );
    }
    assert_eq!(
        read_classic_text_page(&text_fixture(&[b"BT"]), 0),
        Err(ClassicTextError::UnclosedText)
    );
    assert_eq!(
        read_classic_text_page(&text_fixture(&[b"q"]), 0),
        Err(ClassicTextError::UnbalancedStack)
    );
}

#[test]
fn text_layout_enforces_aggregate_glyph_and_numeric_limits() {
    use turkuaz_office_pdf::{ClassicTextError, TextLayoutError, read_classic_text_page};

    let mut payload = b"BT /F1 1 Tf ".to_vec();
    for _ in 0..3 {
        payload.push(b'(');
        payload.extend(std::iter::repeat_n(b'A', 40_000));
        payload.extend_from_slice(b") Tj ");
    }
    payload.extend_from_slice(b"ET");
    let pdf = text_fixture(&[&payload]);
    assert!(matches!(
        read_classic_text_page(&pdf, 0),
        Err(ClassicTextError::State {
            error: TextLayoutError::GlyphLimit,
            ..
        })
    ));
    let pdf = text_fixture(&[b"BT /F1 1000000000 Tf 1000000000 Tz (A) Tj ET"]);
    assert!(matches!(
        read_classic_text_page(&pdf, 0),
        Err(ClassicTextError::State {
            error: TextLayoutError::Graphics(GraphicsStateError::NumericLimit),
            ..
        })
    ));
}

#[test]
fn unicode_page_extracts_turkish_and_keeps_glyph_byte_ranges() {
    use turkuaz_office_pdf::read_classic_unicode_page;

    let pdf = fixture_with_geometry(
        &[b"BT /F1 12 Tf <41424344454647> Tj ET"],
        "/Resources << /Font << /F1 << /Subtype /Type1 /FirstChar 65 /LastChar 71 /Widths [500 500 500 500 500 500 500] /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /Gbreve /gbreve /Idotaccent /dotlessi /Scedilla /scedilla /f_i] >> >> >> >>",
    );
    let page = read_classic_unicode_page(&pdf, 0).unwrap();
    assert_eq!(page.text, "ĞğİıŞşfi");
    assert_eq!(page.layout.glyphs.len(), 7);
    assert_eq!(
        page.utf8_ranges,
        [0..2, 2..4, 4..6, 6..8, 8..10, 10..12, 12..14]
    );
    assert_eq!(&page.text[page.utf8_ranges[6].clone()], "fi");
    assert_eq!(page.layout.glyphs[6].matrix.0[4], 36.0);
}

#[test]
fn unicode_page_rejects_unmapped_code_instead_of_guessing() {
    use turkuaz_office_pdf::{UnicodePageError, read_classic_unicode_page};

    let pdf = fixture_with_geometry(
        &[b"BT /F1 10 Tf <4100> Tj ET"],
        "/Resources << /Font << /F1 << /Subtype /Type1 /FirstChar 65 /LastChar 65 /Widths [500] /Encoding /WinAnsiEncoding >> >> >>",
    );
    assert_eq!(
        read_classic_unicode_page(&pdf, 0),
        Err(UnicodePageError::UnmappedCode {
            glyph_index: 1,
            code: 0
        })
    );
}
