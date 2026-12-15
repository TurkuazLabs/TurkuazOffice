// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/object_header.rs
// Amac: Klasik xref konumlarindaki indirect object basliklarini dogrular
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Bounded prefix, exact object ID/generation, no body parsing
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::MAX_OBJECT_HEADER_BYTES;
use crate::model::{ClassicObjectHeader, ClassicXrefEntryKind, ClassicXrefTable, PdfEnvelope};
use crate::service::is_pdf_whitespace;
use crate::xref::{ClassicXrefError, decimal, read_classic_xref};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicObjectHeaderError {
    CrossReference(ClassicXrefError),
    InvalidHeader { object_number: u32 },
    IdentityMismatch { object_number: u32 },
}

/// Matches all in-use records of the final classic xref section against
/// indirect object headers from the same envelope. Free records are skipped.
/// Each prefix is bounded independently; no object body or stream is read.
///
/// This is not a document validity, encryption or rendering decision.
/// It does not resolve previous xref sections or validate object boundaries.
///
/// # Errors
/// Returns a typed xref, malformed header or identity mismatch error.
pub fn read_classic_object_headers(
    envelope: &PdfEnvelope,
) -> Result<Vec<ClassicObjectHeader>, ClassicObjectHeaderError> {
    let table = read_classic_xref(envelope).map_err(ClassicObjectHeaderError::CrossReference)?;
    read_object_headers_from_table(envelope, &table)
}

pub(crate) fn read_object_headers_from_table(
    envelope: &PdfEnvelope,
    table: &ClassicXrefTable,
) -> Result<Vec<ClassicObjectHeader>, ClassicObjectHeaderError> {
    let mut headers = Vec::new();
    for entry in table.entries() {
        let ClassicXrefEntryKind::InUse { byte_offset } = entry.kind else {
            continue;
        };
        // @dev-id TO-PDF-OBJECT-001
        // Xref offsets were range checked for this exact envelope. Limit
        // the inspected prefix further, never crossing the final section.
        let end = byte_offset
            .saturating_add(MAX_OBJECT_HEADER_BYTES)
            .min(envelope.start_xref);
        let input = &envelope.bytes[byte_offset..end];
        let (number, generation, consumed) =
            parse_header(input).ok_or(ClassicObjectHeaderError::InvalidHeader {
                object_number: entry.object_number,
            })?;
        if number != entry.object_number || generation != entry.generation {
            return Err(ClassicObjectHeaderError::IdentityMismatch {
                object_number: entry.object_number,
            });
        }
        headers.push(ClassicObjectHeader {
            object_number: number,
            generation,
            byte_offset,
            header_end: byte_offset + consumed,
        });
    }
    Ok(headers)
}

fn parse_header(input: &[u8]) -> Option<(u32, u16, usize)> {
    let (number, rest) = take_number(input)?;
    let (generation, rest) = take_number(rest)?;
    let after = rest.strip_prefix(b"obj")?;
    // Require a real token boundary, not e.g. "object" or "obj9".
    let next = *after.first()?;
    if !is_pdf_whitespace(next) && !b"()<>[]{}/%".contains(&next) {
        return None;
    }
    Some((
        u32::try_from(number).ok()?,
        u16::try_from(generation).ok()?,
        input.len() - after.len(),
    ))
}

fn take_number(input: &[u8]) -> Option<(u64, &[u8])> {
    let end = input.iter().position(|&byte| is_pdf_whitespace(byte))?;
    let value = decimal(&input[..end])?;
    let remaining = &input[end..];
    let next = remaining
        .iter()
        .position(|&byte| !is_pdf_whitespace(byte))?;
    Some((value, &remaining[next..]))
}
