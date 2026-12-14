// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/trailer.rs
// Amac: Final klasik trailer metadata ve root referansini okur
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Strict single-section profile; encryption/update fail-closed
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::MAX_TRAILER_DICTIONARY_BYTES;
use crate::direct_value::{DirectValueError, read_dictionary};
use crate::model::{ClassicTrailer, ClassicXrefEntryKind, ClassicXrefTable, PdfEnvelope, PdfValue};
use crate::xref::{ClassicXrefError, read_classic_xref};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicTrailerError {
    CrossReference(ClassicXrefError),
    Dictionary(DirectValueError),
    ByteLimit,
    Encrypted,
    UnsupportedRevision,
    InvalidSize,
    InvalidRoot,
}

/// Inspects the final classic trailer within the strict initial profile.
/// Does not parse the root object or establish PDF validity or render safety.
///
/// # Errors
/// Rejects malformed syntax, oversized dictionaries, encrypted or incremental
/// trailers, and missing or mismatched size and root references.
pub fn read_classic_trailer(envelope: &PdfEnvelope) -> Result<ClassicTrailer, ClassicTrailerError> {
    let table = read_classic_xref(envelope).map_err(ClassicTrailerError::CrossReference)?;
    read_trailer_from_table(envelope, &table)
}

pub(crate) fn read_trailer_from_table(
    envelope: &PdfEnvelope,
    table: &ClassicXrefTable,
) -> Result<ClassicTrailer, ClassicTrailerError> {
    let input = &envelope.bytes[table.trailer_offset..envelope.final_trailer_boundary];
    let input = input
        .strip_prefix(b"trailer")
        .ok_or(ClassicTrailerError::Dictionary(
            DirectValueError::InvalidSyntax,
        ))?;
    if input.len() > MAX_TRAILER_DICTIONARY_BYTES {
        return Err(ClassicTrailerError::ByteLimit);
    }
    let dictionary = read_dictionary(input).map_err(ClassicTrailerError::Dictionary)?;
    // @dev-id TO-PDF-TRAILER-001
    // Names are decoded before checking keys. No password handling, previous
    // revisions or hybrid cross-reference resolution in this profile.
    if dictionary.contains_key(b"Encrypt".as_slice()) {
        return Err(ClassicTrailerError::Encrypted);
    }
    if dictionary.contains_key(b"Prev".as_slice()) || dictionary.contains_key(b"XRefStm".as_slice())
    {
        return Err(ClassicTrailerError::UnsupportedRevision);
    }
    let Some(PdfValue::Integer(size)) = dictionary.get(b"Size".as_slice()) else {
        return Err(ClassicTrailerError::InvalidSize);
    };
    let size = u64::try_from(*size).map_err(|_| ClassicTrailerError::InvalidSize)?;
    let expected_size = table
        .entries()
        .last()
        .map(|entry| u64::from(entry.object_number) + 1);
    if Some(size) != expected_size {
        return Err(ClassicTrailerError::InvalidSize);
    }
    let Some(PdfValue::Reference(root)) = dictionary.get(b"Root".as_slice()) else {
        return Err(ClassicTrailerError::InvalidRoot);
    };
    let root = *root;
    let index = table
        .entries()
        .binary_search_by_key(&root.object_number, |entry| entry.object_number)
        .map_err(|_| ClassicTrailerError::InvalidRoot)?;
    let entry = table.entries()[index];
    if entry.generation != root.generation
        || !matches!(entry.kind, ClassicXrefEntryKind::InUse { .. })
    {
        return Err(ClassicTrailerError::InvalidRoot);
    }
    Ok(ClassicTrailer {
        size,
        root,
        dictionary,
    })
}
