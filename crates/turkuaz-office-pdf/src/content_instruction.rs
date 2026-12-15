// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/content_instruction.rs
// Amac: PDF sayfa icerik komutlarini sinirli ve tipli olarak ayristirir
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Allow-listed operators and validated operand shapes
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_CONTENT_INSTRUCTIONS, MAX_CONTENT_OPERAND_BYTES, MAX_CONTENT_OPERAND_NODES,
    MAX_CONTENT_OPERANDS,
};
use crate::content_filter::{ClassicDecodeError, decode_classic_page_contents};
use crate::direct_value::{DirectValueError, read_content_operand, skip_space, token};
use crate::model::{
    ClassicContentInstruction, ClassicPageInstructions, PdfEnvelope, PdfObjectReference, PdfValue,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentSyntaxError {
    Operand(DirectValueError),
    OperandByteLimit,
    OperandNodeLimit,
    OperandCountLimit,
    InstructionLimit,
    UnsupportedOperator,
    InvalidOperands,
    DanglingOperands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicInstructionError {
    Decode(ClassicDecodeError),
    Syntax {
        stream: PdfObjectReference,
        byte_offset: usize,
        error: ContentSyntaxError,
    },
}

fn is_number(value: &PdfValue) -> bool {
    matches!(value, PdfValue::Integer(_) | PdfValue::Real(_))
}

fn is_string(value: &PdfValue) -> bool {
    matches!(value, PdfValue::LiteralString(_) | PdfValue::HexString(_))
}

fn is_name(value: &PdfValue) -> bool {
    matches!(value, PdfValue::Name(_))
}

fn numbers(values: &[PdfValue], count: usize) -> bool {
    values.len() == count && values.iter().all(is_number)
}

// @dev-id TO-PDF-INSTRUCTION-001
// Static operator spellings; no untrusted keyword is ever executed.
// Unknown operators (including inline images) fail closed.
fn operator(raw: &[u8], values: &[PdfValue]) -> Result<&'static str, ContentSyntaxError> {
    let (name, valid) = match raw {
        b"q" => ("q", values.is_empty()),
        b"Q" => ("Q", values.is_empty()),
        b"BT" => ("BT", values.is_empty()),
        b"ET" => ("ET", values.is_empty()),
        b"cm" => ("cm", numbers(values, 6)),
        b"Tm" => ("Tm", numbers(values, 6)),
        b"m" => ("m", numbers(values, 2)),
        b"l" => ("l", numbers(values, 2)),
        b"c" => ("c", numbers(values, 6)),
        b"v" => ("v", numbers(values, 4)),
        b"y" => ("y", numbers(values, 4)),
        b"re" => ("re", numbers(values, 4)),
        b"h" => ("h", values.is_empty()),
        b"S" => ("S", values.is_empty()),
        b"s" => ("s", values.is_empty()),
        b"f" => ("f", values.is_empty()),
        b"F" => ("F", values.is_empty()),
        b"f*" => ("f*", values.is_empty()),
        b"B" => ("B", values.is_empty()),
        b"B*" => ("B*", values.is_empty()),
        b"b" => ("b", values.is_empty()),
        b"b*" => ("b*", values.is_empty()),
        b"n" => ("n", values.is_empty()),
        b"W" => ("W", values.is_empty()),
        b"W*" => ("W*", values.is_empty()),
        b"w" => ("w", numbers(values, 1)),
        b"J" => ("J", matches!(values, [PdfValue::Integer(0..=2)])),
        b"j" => ("j", matches!(values, [PdfValue::Integer(0..=2)])),
        b"M" => ("M", numbers(values, 1)),
        b"d" => (
            "d",
            matches!(values, [PdfValue::Array(items), phase] if items.iter().all(is_number) && is_number(phase)),
        ),
        b"g" => ("g", numbers(values, 1)),
        b"G" => ("G", numbers(values, 1)),
        b"rg" => ("rg", numbers(values, 3)),
        b"RG" => ("RG", numbers(values, 3)),
        b"k" => ("k", numbers(values, 4)),
        b"K" => ("K", numbers(values, 4)),
        b"Tf" => (
            "Tf",
            matches!(values, [font, size] if is_name(font) && is_number(size)),
        ),
        b"Tj" => ("Tj", matches!(values, [text] if is_string(text))),
        b"TJ" => (
            "TJ",
            matches!(values, [PdfValue::Array(items)] if items.iter().all(|item| is_number(item) || is_string(item))),
        ),
        b"Tc" => ("Tc", numbers(values, 1)),
        b"Tw" => ("Tw", numbers(values, 1)),
        b"Tz" => ("Tz", numbers(values, 1)),
        b"TL" => ("TL", numbers(values, 1)),
        b"Tr" => ("Tr", matches!(values, [PdfValue::Integer(0..=7)])),
        b"Ts" => ("Ts", numbers(values, 1)),
        b"Td" => ("Td", numbers(values, 2)),
        b"TD" => ("TD", numbers(values, 2)),
        b"T*" => ("T*", values.is_empty()),
        b"'" => ("'", matches!(values, [text] if is_string(text))),
        b"\"" => (
            "\"",
            matches!(values, [word, character, text] if is_number(word) && is_number(character) && is_string(text)),
        ),
        b"Do" => ("Do", matches!(values, [name] if is_name(name))),
        b"gs" => ("gs", matches!(values, [name] if is_name(name))),
        _ => return Err(ContentSyntaxError::UnsupportedOperator),
    };
    if valid {
        Ok(name)
    } else {
        Err(ContentSyntaxError::InvalidOperands)
    }
}

fn starts_operand(input: &[u8]) -> bool {
    match input.first() {
        Some(b'/' | b'(' | b'<' | b'[' | b'+' | b'-' | b'.' | b'0'..=b'9') => true,
        _ => matches!(token(input).0, b"true" | b"false" | b"null"),
    }
}

fn parse_stream(
    stream: PdfObjectReference,
    bytes: &[u8],
    instructions: &mut Vec<ClassicContentInstruction>,
    remaining_nodes: &mut usize,
) -> Result<(), ClassicInstructionError> {
    let mut input = bytes;
    let mut operands = Vec::new();
    loop {
        input = skip_space(input);
        let offset = bytes.len() - input.len();
        let error = |error| ClassicInstructionError::Syntax {
            stream,
            byte_offset: offset,
            error,
        };
        if input.is_empty() {
            return if operands.is_empty() {
                Ok(())
            } else {
                Err(error(ContentSyntaxError::DanglingOperands))
            };
        }
        if starts_operand(input) {
            if operands.len() >= MAX_CONTENT_OPERANDS {
                return Err(error(ContentSyntaxError::OperandCountLimit));
            }
            // One extra byte distinguishes a complete token at the size
            // limit from a prefix truncated inside an untrusted value.
            let prefix = &input[..input.len().min(MAX_CONTENT_OPERAND_BYTES + 1)];
            let (value, rest, nodes) = read_content_operand(prefix)
                .map_err(|cause| error(ContentSyntaxError::Operand(cause)))?;
            let consumed = prefix.len() - rest.len();
            if consumed == 0 || consumed > MAX_CONTENT_OPERAND_BYTES {
                return Err(error(ContentSyntaxError::OperandByteLimit));
            }
            *remaining_nodes = remaining_nodes
                .checked_sub(nodes)
                .ok_or_else(|| error(ContentSyntaxError::OperandNodeLimit))?;
            operands.push(value);
            input = &input[consumed..];
        } else {
            let (raw, rest) = token(input);
            let name = operator(raw, &operands).map_err(error)?;
            if instructions.len() >= MAX_CONTENT_INSTRUCTIONS {
                return Err(error(ContentSyntaxError::InstructionLimit));
            }
            instructions.push(ClassicContentInstruction {
                stream,
                byte_offset: offset,
                operator: name,
                operands: std::mem::take(&mut operands),
            });
            input = rest;
        }
    }
}

/// Parses a restricted set of graphics/text instructions, without execution.
/// Each content stream must end at an instruction boundary. State semantics
/// across streams, inline images and resource resolution are not implemented.
///
/// # Errors
/// Returns decoding errors or a stream-specific syntax/budget error. No
/// partial instruction list is returned on failure.
pub fn read_classic_page_instructions(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicPageInstructions, ClassicInstructionError> {
    let decoded = decode_classic_page_contents(envelope, page_index)
        .map_err(ClassicInstructionError::Decode)?;
    let mut instructions = Vec::new();
    let mut remaining_nodes = MAX_CONTENT_OPERAND_NODES;
    for stream in decoded.streams {
        parse_stream(
            stream.reference,
            &stream.bytes,
            &mut instructions,
            &mut remaining_nodes,
        )?;
    }
    Ok(ClassicPageInstructions {
        page: decoded.page,
        instructions,
    })
}
