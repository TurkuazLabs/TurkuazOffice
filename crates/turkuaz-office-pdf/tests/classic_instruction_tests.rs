// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_instruction_tests.rs
// Amac: Sayfa icerik komutlari ve guvenlik sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Classic PDF fixtures; syntax-only instruction contract
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicGraphicsError, ClassicGraphicsState, GraphicsStateError, PdfDeviceColor,
    PdfAffineMatrix, MAX_GRAPHICS_STATE_DEPTH, read_classic_graphics_state,
    ClassicInstructionError, ContentSyntaxError, MAX_CONTENT_INSTRUCTIONS,
    MAX_CONTENT_OPERANDS, PdfEnvelope, PdfObjectReference, PdfValue,
    read_classic_page_instructions, read_pdf_envelope,
};

fn fixture(payloads: &[&[u8]]) -> PdfEnvelope {
    use std::fmt::Write;
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut references = String::new();
    for index in 0..payloads.len() {
        write!(&mut references, "{} 0 R ", index + 4).unwrap();
    }
    let page = format!("<< /Type /Page /Parent 2 0 R /Contents [{references}] >>\nendobj\n");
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
        format!("xref\n{records}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    read_pdf_envelope(&body).unwrap()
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
    let names: Vec<_> = result.instructions.iter().map(|item| item.operator).collect();
    assert_eq!(names, ["q", "cm", "re", "f", "Q", "BT", "Tf", "Tj", "ET"]);
    assert_eq!(result.instructions[1].operands[4], PdfValue::Real("5.5".into()));
    assert_eq!(result.instructions[6].operands[0], PdfValue::Name(b"F1".to_vec()));
    assert_eq!(result.instructions[7].operands[0], PdfValue::LiteralString(b"Hello".to_vec()));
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
        (b"BI /W 1 ID x EI".as_slice(), ContentSyntaxError::UnsupportedOperator),
        (b"1 0 R".as_slice(), ContentSyntaxError::UnsupportedOperator),
        (b"1 2 re".as_slice(), ContentSyntaxError::InvalidOperands),
        (b"12 /F1 Tf".as_slice(), ContentSyntaxError::InvalidOperands),
        (b"[(x) /Bad] TJ".as_slice(), ContentSyntaxError::InvalidOperands),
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
        Err(ClassicInstructionError::Syntax { error: ContentSyntaxError::Operand(_), .. })
    ));
    let pdf = fixture(&[b"1 2", b"m"]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax { error: ContentSyntaxError::DanglingOperands, .. })
    ));
}

#[test]
fn bounds_operand_and_instruction_counts() {
    let many = b"1 ".repeat(MAX_CONTENT_OPERANDS + 1);
    let pdf = fixture(&[&many]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax { error: ContentSyntaxError::OperandCountLimit, .. })
    ));
    let many = b"q ".repeat(MAX_CONTENT_INSTRUCTIONS + 1);
    let pdf = fixture(&[&many]);
    assert!(matches!(
        read_classic_page_instructions(&pdf, 0),
        Err(ClassicInstructionError::Syntax { error: ContentSyntaxError::InstructionLimit, .. })
    ));
}

#[test]
fn accepts_empty_page_without_instructions() {
    let pdf = fixture(&[]);
    assert!(read_classic_page_instructions(&pdf, 0).unwrap().instructions.is_empty());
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
    assert_eq!(result.state.matrix, PdfAffineMatrix([2.0, 0.0, 0.0, 3.0, 14.0, 25.0]));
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
        (b"1000000000 0 0 1 0 0 cm 2 0 0 1 0 0 cm".as_slice(), GraphicsStateError::NumericLimit),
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
        Err(ClassicGraphicsError::State { error: GraphicsStateError::StackUnderflow, .. })
    ));
    let pdf = fixture(&[b"q"]);
    assert_eq!(read_classic_graphics_state(&pdf, 0), Err(ClassicGraphicsError::UnbalancedStack));
    let bytes = b"q ".repeat(MAX_GRAPHICS_STATE_DEPTH + 1);
    let pdf = fixture(&[&bytes]);
    assert!(matches!(
        read_classic_graphics_state(&pdf, 0),
        Err(ClassicGraphicsError::State { error: GraphicsStateError::StackLimit, .. })
    ));
}

#[test]
fn graphics_state_rejects_unimplemented_commands_instead_of_ignoring_them() {
    for bytes in [b"/X Do".as_slice(), b"/G gs", b"0 0 5 5 re", b"BT", b"W"] {
        let pdf = fixture(&[bytes]);
        assert!(matches!(
            read_classic_graphics_state(&pdf, 0),
            Err(ClassicGraphicsError::State { error: GraphicsStateError::UnsupportedInstruction, .. })
        ));
    }
}
