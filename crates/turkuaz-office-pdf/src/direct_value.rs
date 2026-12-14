// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/direct_value.rs
// Amac: Sinirli PDF direct value syntax'ini okur
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Dictionary, array, name, integer, reference ve hex string subset
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_DIRECT_VALUE_DEPTH, MAX_DIRECT_VALUE_NODES, MAX_REAL_TOKEN_BYTES};
use crate::model::{PdfDictionary, PdfObjectReference, PdfValue};
use crate::service::is_pdf_whitespace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectValueError {
    InvalidSyntax,
    UnsupportedValue,
    DuplicateKey,
    DepthLimit,
    NodeLimit,
    TrailingData,
}

pub(crate) fn read_dictionary(input: &[u8]) -> Result<PdfDictionary, DirectValueError> {
    read_dictionary_with_end(input, false)
}

pub(crate) fn read_indirect_dictionary(input: &[u8]) -> Result<PdfDictionary, DirectValueError> {
    read_dictionary_with_end(input, true)
}

pub(crate) fn read_dictionary_prefix(
    input: &[u8],
) -> Result<(PdfDictionary, &[u8]), DirectValueError> {
    let mut parser = Parser {
        input,
        nodes: 0,
        content: false,
    };
    let PdfValue::Dictionary(dictionary) = parser.value(0)? else {
        return Err(DirectValueError::InvalidSyntax);
    };
    parser.skip_space();
    Ok((dictionary, parser.input))
}

pub(crate) fn read_indirect_integer(input: &[u8]) -> Result<i64, DirectValueError> {
    let mut parser = Parser {
        input,
        nodes: 0,
        content: false,
    };
    let PdfValue::Integer(value) = parser.value(0)? else {
        return Err(DirectValueError::InvalidSyntax);
    };
    let (keyword, rest) = token(skip_space(parser.input));
    if keyword != b"endobj" {
        return Err(DirectValueError::InvalidSyntax);
    }
    if !skip_space(rest).is_empty() {
        return Err(DirectValueError::TrailingData);
    }
    Ok(value)
}

pub(crate) fn read_content_operand(
    input: &[u8],
) -> Result<(PdfValue, &[u8], usize), DirectValueError> {
    let mut parser = Parser {
        input,
        nodes: 0,
        content: true,
    };
    let value = parser.value(0)?;
    Ok((value, parser.input, parser.nodes))
}

fn read_dictionary_with_end(
    input: &[u8],
    indirect: bool,
) -> Result<PdfDictionary, DirectValueError> {
    let mut parser = Parser {
        input,
        nodes: 0,
        content: false,
    };
    let PdfValue::Dictionary(dictionary) = parser.value(0)? else {
        return Err(DirectValueError::InvalidSyntax);
    };
    parser.skip_space();
    if indirect {
        let (keyword, rest) = token(parser.input);
        if keyword != b"endobj" {
            return Err(DirectValueError::InvalidSyntax);
        }
        parser.input = rest;
        parser.skip_space();
    }
    if !parser.input.is_empty() {
        return Err(DirectValueError::TrailingData);
    }
    Ok(dictionary)
}

struct Parser<'a> {
    input: &'a [u8],
    nodes: usize,
    content: bool,
}

fn boundary(byte: u8) -> bool {
    is_pdf_whitespace(byte) || b"()<>[]{}/%".contains(&byte)
}

pub(crate) fn skip_space(mut input: &[u8]) -> &[u8] {
    loop {
        let count = input
            .iter()
            .take_while(|&&byte| is_pdf_whitespace(byte))
            .count();
        input = &input[count..];
        if input.first() != Some(&b'%') {
            return input;
        }
        let end = input
            .iter()
            .position(|&byte| matches!(byte, b'\r' | b'\n'))
            .unwrap_or(input.len());
        input = &input[end..];
    }
}

pub(crate) fn token(input: &[u8]) -> (&[u8], &[u8]) {
    let end = input
        .iter()
        .position(|&byte| boundary(byte))
        .unwrap_or(input.len());
    input.split_at(end)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn integer(bytes: &[u8]) -> Option<i64> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

// @dev-id TO-PDF-NUMBER-001
// A PDF real is a signed decimal, never exponent notation or a special float.
fn real(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_REAL_TOKEN_BYTES {
        return None;
    }
    let digits = match bytes.first() {
        Some(b'+' | b'-') => &bytes[1..],
        _ => bytes,
    };
    let mut dot = false;
    let mut has_digit = false;
    for &byte in digits {
        if byte.is_ascii_digit() {
            has_digit = true;
        } else if byte == b'.' && !dot {
            dot = true;
        } else {
            return None;
        }
    }
    if !dot || !has_digit {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn reference(number: i64, input: &[u8]) -> Option<(PdfObjectReference, &[u8])> {
    let (generation, rest) = token(skip_space(input));
    let (marker, rest) = token(skip_space(rest));
    if marker != b"R" {
        return None;
    }
    let object_number = u32::try_from(number).ok()?;
    if object_number == 0 {
        return None;
    }
    Some((
        PdfObjectReference {
            object_number,
            generation: u16::try_from(integer(generation)?).ok()?,
        },
        rest,
    ))
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        self.input = skip_space(self.input);
    }

    fn value(&mut self, depth: usize) -> Result<PdfValue, DirectValueError> {
        if depth > MAX_DIRECT_VALUE_DEPTH {
            return Err(DirectValueError::DepthLimit);
        }
        self.nodes += 1;
        if self.nodes > MAX_DIRECT_VALUE_NODES {
            return Err(DirectValueError::NodeLimit);
        }
        self.skip_space();
        match self.input.first() {
            Some(b'<') if self.input.starts_with(b"<<") => self.dictionary(depth),
            Some(b'<') => self.hex_string(),
            Some(b'[') => self.array(depth),
            Some(b'/') => self.name().map(PdfValue::Name),
            Some(b'(') if self.content => self.literal_string(),
            Some(b'(') => Err(DirectValueError::UnsupportedValue),
            Some(_) => self.scalar(),
            None => Err(DirectValueError::InvalidSyntax),
        }
    }

    fn name(&mut self) -> Result<Vec<u8>, DirectValueError> {
        let input = self
            .input
            .strip_prefix(b"/")
            .ok_or(DirectValueError::InvalidSyntax)?;
        let (raw, rest) = token(input);
        let mut decoded = Vec::new();
        let mut index = 0;
        while index < raw.len() {
            let byte = if raw[index] == b'#' {
                let hi = raw.get(index + 1).copied().and_then(hex_digit);
                let lo = raw.get(index + 2).copied().and_then(hex_digit);
                index += 3;
                hi.zip(lo)
                    .map(|(hi, lo)| hi * 16 + lo)
                    .ok_or(DirectValueError::InvalidSyntax)?
            } else {
                let byte = raw[index];
                index += 1;
                byte
            };
            if byte == 0 {
                return Err(DirectValueError::InvalidSyntax);
            }
            decoded.push(byte);
        }
        self.input = rest;
        Ok(decoded)
    }

    fn dictionary(&mut self, depth: usize) -> Result<PdfValue, DirectValueError> {
        self.input = &self.input[2..];
        let mut result = PdfDictionary::new();
        loop {
            self.skip_space();
            if let Some(rest) = self.input.strip_prefix(b">>") {
                self.input = rest;
                return Ok(PdfValue::Dictionary(result));
            }
            let name = self.name()?;
            let value = self.value(depth + 1)?;
            if result.insert(name, value).is_some() {
                return Err(DirectValueError::DuplicateKey);
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<PdfValue, DirectValueError> {
        self.input = &self.input[1..];
        let mut result = Vec::new();
        loop {
            self.skip_space();
            if let Some(rest) = self.input.strip_prefix(b"]") {
                self.input = rest;
                return Ok(PdfValue::Array(result));
            }
            result.push(self.value(depth + 1)?);
        }
    }

    fn hex_string(&mut self) -> Result<PdfValue, DirectValueError> {
        let mut result = Vec::new();
        let mut high = None;
        for (index, &byte) in self.input[1..].iter().enumerate() {
            if byte == b'>' {
                if let Some(value) = high {
                    result.push(value * 16);
                }
                self.input = &self.input[index + 2..];
                return Ok(PdfValue::HexString(result));
            }
            if is_pdf_whitespace(byte) {
                continue;
            }
            let nibble = hex_digit(byte).ok_or(DirectValueError::InvalidSyntax)?;
            if let Some(value) = high.take() {
                result.push(value * 16 + nibble);
            } else {
                high = Some(nibble);
            }
        }
        Err(DirectValueError::InvalidSyntax)
    }

    // @dev-id TO-PDF-CONTENT-STRING-001
    // Decode PDF string escapes as bytes, not Unicode. Nested parentheses
    // are bounded separately from the recursive direct-value depth.
    fn literal_string(&mut self) -> Result<PdfValue, DirectValueError> {
        let mut input = &self.input[1..];
        let mut depth = 1usize;
        let mut bytes = Vec::new();
        while let Some((&byte, rest)) = input.split_first() {
            input = rest;
            match byte {
                b'(' => {
                    depth += 1;
                    if depth > MAX_DIRECT_VALUE_DEPTH {
                        return Err(DirectValueError::DepthLimit);
                    }
                    bytes.push(byte);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        self.input = input;
                        return Ok(PdfValue::LiteralString(bytes));
                    }
                    bytes.push(byte);
                }
                b'\\' => {
                    let (&escaped, rest) =
                        input.split_first().ok_or(DirectValueError::InvalidSyntax)?;
                    input = rest;
                    match escaped {
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'b' => bytes.push(8),
                        b'f' => bytes.push(12),
                        b'\n' => {}
                        b'\r' => {
                            input = input.strip_prefix(b"\n").unwrap_or(input);
                        }
                        b'0'..=b'7' => {
                            let mut value = escaped - b'0';
                            for _ in 0..2 {
                                let Some((&digit, rest)) = input.split_first()
                                else {
                                    break;
                                };
                                if !(b'0'..=b'7').contains(&digit) {
                                    break;
                                }
                                value = value.wrapping_mul(8).wrapping_add(digit - b'0');
                                input = rest;
                            }
                            bytes.push(value);
                        }
                        _ => bytes.push(escaped),
                    }
                }
                b'\r' => {
                    input = input.strip_prefix(b"\n").unwrap_or(input);
                    bytes.push(b'\n');
                }
                _ => bytes.push(byte),
            }
        }
        Err(DirectValueError::InvalidSyntax)
    }

    fn scalar(&mut self) -> Result<PdfValue, DirectValueError> {
        let (raw, rest) = token(self.input);
        self.input = rest;
        match raw {
            b"null" => Ok(PdfValue::Null),
            b"true" => Ok(PdfValue::Boolean(true)),
            b"false" => Ok(PdfValue::Boolean(false)),
            b"" => Err(DirectValueError::InvalidSyntax),
            _ => {
                let Some(number) = integer(raw) else {
                    return real(raw)
                        .map(PdfValue::Real)
                        .ok_or(DirectValueError::UnsupportedValue);
                };
                if !self.content
                    && let Some((value, remaining)) = reference(number, rest)
                {
                    self.input = remaining;
                    Ok(PdfValue::Reference(value))
                } else {
                    Ok(PdfValue::Integer(number))
                }
            }
        }
    }
}
