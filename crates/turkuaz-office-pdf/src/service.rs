// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/service.rs
// Amac: Sinirli PDF girdisini salt okunur preflight eder
// Modul - FileType: Service - Rust
// Version: 0.2.1
// Aciklama: Read cap, header, trailer ve offset validation; object parsing yapmaz
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::io::{self, Read};

use crate::config::{END_MARKER, MAX_PDF_INPUT_BYTES, MAX_TRAILER_BYTES, PDF_HEADER, START_XREF};
use crate::model::{PdfEnvelope, PdfHeaderVersion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfInputError {
    InputTooLarge,
    Io(io::ErrorKind),
    InvalidHeader,
    UnsupportedVersion,
    InvalidTrailer,
    InvalidXrefOffset,
}

/// Reads at most the configured input limit plus one byte and checks the
/// strict PDF envelope. This does not parse PDF objects, establish validity,
/// detect encryption, decompress streams, or authorize rendering.
///
/// # Errors
/// Returns a typed IO, size, header, trailer, or offset failure.
pub fn read_pdf_envelope(reader: impl Read) -> Result<PdfEnvelope, PdfInputError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_PDF_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| PdfInputError::Io(error.kind()))?;
    if bytes.len() > MAX_PDF_INPUT_BYTES {
        return Err(PdfInputError::InputTooLarge);
    }
    let version = parse_header(&bytes)?;
    let (start_xref, final_trailer_boundary) = parse_trailer(&bytes)?;
    Ok(PdfEnvelope {
        bytes,
        version,
        start_xref,
        final_trailer_boundary,
    })
}

fn is_eol(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

pub(crate) fn is_pdf_whitespace(byte: u8) -> bool {
    matches!(byte, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ')
}

fn trim_pdf_whitespace(mut bytes: &[u8]) -> &[u8] {
    while bytes.last().copied().is_some_and(is_pdf_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    while bytes.first().copied().is_some_and(is_pdf_whitespace) {
        bytes = &bytes[1..];
    }
    bytes
}

fn parse_header(bytes: &[u8]) -> Result<PdfHeaderVersion, PdfInputError> {
    let rest = bytes
        .strip_prefix(PDF_HEADER)
        .ok_or(PdfInputError::InvalidHeader)?;
    if rest.len() < 4 || !is_eol(rest[3]) {
        return Err(PdfInputError::InvalidHeader);
    }
    match &rest[..3] {
        [b'1', b'.', minor @ b'0'..=b'7'] => Ok(PdfHeaderVersion::V1(*minor - b'0')),
        b"2.0" => Ok(PdfHeaderVersion::V2_0),
        [b'0'..=b'9', b'.', b'0'..=b'9'] => Err(PdfInputError::UnsupportedVersion),
        _ => Err(PdfInputError::InvalidHeader),
    }
}

fn previous_line(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let index = bytes.iter().rposition(|byte| is_eol(*byte))?;
    let line = &bytes[index + 1..];
    let mut prefix = &bytes[..index];
    if bytes[index] == b'\n' && prefix.last() == Some(&b'\r') {
        prefix = &prefix[..prefix.len() - 1];
    }
    Some((prefix, line))
}

fn parse_trailer(bytes: &[u8]) -> Result<(usize, usize), PdfInputError> {
    let tail_start = bytes.len().saturating_sub(MAX_TRAILER_BYTES);
    let tail = &bytes[tail_start..];
    // Permit trailing whitespace but require the three trailer lines.
    let end = tail
        .iter()
        .rposition(|byte| !is_pdf_whitespace(*byte))
        .ok_or(PdfInputError::InvalidTrailer)?;
    let (prefix, marker) = previous_line(&tail[..=end]).ok_or(PdfInputError::InvalidTrailer)?;
    if trim_pdf_whitespace(marker) != END_MARKER {
        return Err(PdfInputError::InvalidTrailer);
    }
    let (prefix, offset) = previous_line(prefix).ok_or(PdfInputError::InvalidTrailer)?;
    let (body, keyword) = previous_line(prefix).ok_or(PdfInputError::InvalidTrailer)?;
    if trim_pdf_whitespace(keyword) != START_XREF {
        return Err(PdfInputError::InvalidTrailer);
    }
    let digits = trim_pdf_whitespace(offset);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(PdfInputError::InvalidXrefOffset);
    }
    let mut value = 0usize;
    for &digit in digits {
        value = value
            .checked_mul(10)
            .and_then(|current| current.checked_add(usize::from(digit - b'0')))
            .ok_or(PdfInputError::InvalidXrefOffset)?;
    }
    // Both classic xref tables and xref-stream indirect objects may occur.
    // Check only the byte range, not their content or any /Prev chain.
    if value < PDF_HEADER.len() + 4 || value >= tail_start + body.len() {
        return Err(PdfInputError::InvalidXrefOffset);
    }
    Ok((value, tail_start + body.len()))
}
