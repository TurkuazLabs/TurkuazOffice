// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/xref.rs
// Amac: Final klasik PDF xref section kayitlarini sinirli olarak okur
// Modul - FileType: Service - Rust
// Version: 0.1.2
// Aciklama: Fixed-width kayitlar, sparse ID, checked offset ve strict reject
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_CLASSIC_XREF_ENTRIES, MAX_XREF_CONTROL_LINE_BYTES, PDF_HEADER, XREF_ENTRY_BYTES,
};
use crate::model::{ClassicXrefEntry, ClassicXrefEntryKind, ClassicXrefTable, PdfEnvelope};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicXrefError {
    UnsupportedCrossReference,
    InvalidSection,
    InvalidSubsection,
    EntryLimitExceeded,
    InvalidEntry,
    InvalidObjectOffset,
    DuplicateObject,
    InvalidTrailerPrefix,
}

/// Inspects only the final classic cross-reference section of an envelope.
/// Offsets are range checked, not resolved to indirect objects. This does
/// not follow previous sections, parse the trailer, or authorize rendering.
///
/// # Errors
/// Rejects unsupported xref representations, malformed fixed-width records,
/// duplicate object IDs, offsets outside the body and configured limits.
pub fn read_classic_xref(envelope: &PdfEnvelope) -> Result<ClassicXrefTable, ClassicXrefError> {
    let mut input = &envelope.bytes[envelope.start_xref..envelope.final_trailer_boundary];
    if !input.starts_with(b"xref") {
        return Err(ClassicXrefError::UnsupportedCrossReference);
    }
    if take_line(&mut input) != Some(b"xref".as_slice()) {
        return Err(ClassicXrefError::InvalidSection);
    }
    let mut entries = Vec::new();
    loop {
        if input.starts_with(b"trailer") {
            if entries.is_empty() || !has_trailer_dictionary_prefix(input) {
                return Err(ClassicXrefError::InvalidTrailerPrefix);
            }
            break;
        }
        let line = take_line(&mut input).ok_or(ClassicXrefError::InvalidSubsection)?;
        let (first, count) = parse_subsection(line)?;
        let count_usize =
            usize::try_from(count).map_err(|_| ClassicXrefError::EntryLimitExceeded)?;
        if count_usize > MAX_CLASSIC_XREF_ENTRIES - entries.len() {
            return Err(ClassicXrefError::EntryLimitExceeded);
        }
        let last = first
            .checked_add(count - 1)
            .ok_or(ClassicXrefError::InvalidSubsection)?;
        for object_number in first..=last {
            let (record, rest) = input
                .split_at_checked(XREF_ENTRY_BYTES)
                .ok_or(ClassicXrefError::InvalidEntry)?;
            entries.push(parse_entry(record, object_number, envelope.start_xref)?);
            input = rest;
        }
    }
    entries.sort_unstable_by_key(|entry| entry.object_number);
    if entries
        .windows(2)
        .any(|pair| pair[0].object_number == pair[1].object_number)
    {
        return Err(ClassicXrefError::DuplicateObject);
    }
    Ok(ClassicXrefTable {
        entries,
        trailer_offset: envelope.final_trailer_boundary - input.len(),
    })
}

fn take_line<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let bytes = *input;
    let end = bytes
        .iter()
        .take(MAX_XREF_CONTROL_LINE_BYTES)
        .position(|byte| matches!(*byte, b'\r' | b'\n'))?;
    let skip = usize::from(bytes[end] == b'\r' && bytes.get(end + 1) == Some(&b'\n'));
    *input = &bytes[end + 1 + skip..];
    Some(&bytes[..end])
}

pub(crate) fn decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    bytes.iter().try_fold(0_u64, |value, &digit| {
        if !digit.is_ascii_digit() {
            return None;
        }
        value.checked_mul(10)?.checked_add(u64::from(digit - b'0'))
    })
}

fn parse_subsection(line: &[u8]) -> Result<(u32, u32), ClassicXrefError> {
    let split = line
        .iter()
        .position(|byte| *byte == b' ')
        .ok_or(ClassicXrefError::InvalidSubsection)?;
    let first = decimal(&line[..split])
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(ClassicXrefError::InvalidSubsection)?;
    let count = decimal(&line[split + 1..])
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value != 0)
        .ok_or(ClassicXrefError::InvalidSubsection)?;
    Ok((first, count))
}

fn parse_entry(
    record: &[u8],
    object_number: u32,
    section_offset: usize,
) -> Result<ClassicXrefEntry, ClassicXrefError> {
    if record[10] != b' '
        || record[16] != b' '
        || !matches!(&record[18..], b" \r" | b" \n" | b"\r\n")
    {
        return Err(ClassicXrefError::InvalidEntry);
    }
    let number = decimal(&record[..10]).ok_or(ClassicXrefError::InvalidEntry)?;
    let generation = decimal(&record[11..16])
        .and_then(|value| u16::try_from(value).ok())
        .ok_or(ClassicXrefError::InvalidEntry)?;
    let kind = match record[17] {
        b'n' => {
            let byte_offset =
                usize::try_from(number).map_err(|_| ClassicXrefError::InvalidObjectOffset)?;
            if object_number == 0
                || byte_offset < PDF_HEADER.len() + 4
                || byte_offset >= section_offset
            {
                return Err(ClassicXrefError::InvalidObjectOffset);
            }
            ClassicXrefEntryKind::InUse { byte_offset }
        }
        b'f' => ClassicXrefEntryKind::Free {
            next_free_object: u32::try_from(number).map_err(|_| ClassicXrefError::InvalidEntry)?,
        },
        _ => return Err(ClassicXrefError::InvalidEntry),
    };
    Ok(ClassicXrefEntry {
        object_number,
        generation,
        kind,
    })
}

fn has_trailer_dictionary_prefix(input: &[u8]) -> bool {
    let Some(rest) = input.strip_prefix(b"trailer") else {
        return false;
    };
    let mut bytes = rest
        .iter()
        .take(MAX_XREF_CONTROL_LINE_BYTES)
        .skip_while(|byte| matches!(**byte, 0 | b'\t' | b'\n' | 12 | b'\r' | b' '));
    bytes.next() == Some(&b'<') && bytes.next() == Some(&b'<')
}
