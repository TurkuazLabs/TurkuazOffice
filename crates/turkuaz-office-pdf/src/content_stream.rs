// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/content_stream.rs
// Amac: Dogrulanmis sayfanin ham Contents akisini sinirli okur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Length-based slices, exact stream boundaries, inert filters
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::config::{
    MAX_CONTENT_STREAM_BYTES, MAX_DICTIONARY_OBJECT_BYTES, MAX_PAGE_CONTENT_BYTES,
    MAX_PAGE_CONTENT_STREAMS, MAX_PAGE_STREAM_METADATA_BYTES,
};
use crate::direct_value::{
    DirectValueError, read_dictionary_prefix, read_indirect_integer, skip_space, token,
};
use crate::model::{
    ClassicContentStream, ClassicPageContents, PdfEnvelope, PdfObjectReference, PdfValue,
};
use crate::page_tree::{ClassicPageTreeError, read_tree_indexed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicContentError {
    Tree(ClassicPageTreeError),
    Object(ClassicCatalogError),
    PageOutOfRange,
    InvalidContents(PdfObjectReference),
    Dictionary(PdfObjectReference, DirectValueError),
    InvalidLength(PdfObjectReference),
    InvalidFilter(PdfObjectReference),
    ExternalStream(PdfObjectReference),
    InvalidBoundary(PdfObjectReference),
    StreamByteLimit(PdfObjectReference),
    PageByteLimit,
    MetadataByteLimit,
    StreamCountLimit,
}

/// Reads raw, potentially encoded content for a zero-based page index.
/// No decoding, execution, external file access or rendering is performed.
///
/// # Errors
/// Rejects malformed trees, references, length, filters, stream delimiters
/// and resource-budget violations. The entire requested page fails closed.
pub fn read_classic_page_contents(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicPageContents<'_>, ClassicContentError> {
    let (tree, index) = read_tree_indexed(envelope).map_err(ClassicContentError::Tree)?;
    let page = *tree
        .pages
        .get(page_index)
        .ok_or(ClassicContentError::PageOutOfRange)?;
    let dictionary = index
        .dictionary_at(page)
        .map_err(ClassicContentError::Object)?;
    let references = match dictionary.get(b"Contents".as_slice()) {
        None | Some(PdfValue::Null) => Vec::new(),
        Some(PdfValue::Reference(reference)) => vec![*reference],
        Some(PdfValue::Array(values)) => {
            if values.len() > MAX_PAGE_CONTENT_STREAMS {
                return Err(ClassicContentError::StreamCountLimit);
            }
            values
                .iter()
                .map(|value| match value {
                    PdfValue::Reference(reference) => Ok(*reference),
                    _ => Err(ClassicContentError::InvalidContents(page)),
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        _ => return Err(ClassicContentError::InvalidContents(page)),
    };
    let mut streams = Vec::new();
    let mut total = 0usize;
    let mut metadata_total = 0usize;
    // Repeated references are preserved in array order, including their
    // contribution to the aggregate limit. No concatenation is allocated.
    for reference in references {
        let (stream, metadata_bytes) = read_stream(&index, reference)?;
        metadata_total = metadata_total
            .checked_add(metadata_bytes)
            .filter(|&size| size <= MAX_PAGE_STREAM_METADATA_BYTES)
            .ok_or(ClassicContentError::MetadataByteLimit)?;
        total = total
            .checked_add(stream.bytes.len())
            .filter(|&size| size <= MAX_PAGE_CONTENT_BYTES)
            .ok_or(ClassicContentError::PageByteLimit)?;
        streams.push(stream);
    }
    Ok(ClassicPageContents { page, streams })
}

pub(crate) fn read_stream<'a>(
    index: &DictionaryIndex<'a>,
    reference: PdfObjectReference,
) -> Result<(ClassicContentStream<'a>, usize), ClassicContentError> {
    let (_, body) = index
        .object_at(reference)
        .map_err(ClassicContentError::Object)?;
    let prefix = &body[..body.len().min(MAX_DICTIONARY_OBJECT_BYTES)];
    let (dictionary, rest) = read_dictionary_prefix(prefix)
        .map_err(|error| ClassicContentError::Dictionary(reference, error))?;
    if [
        b"F".as_slice(),
        b"FFilter".as_slice(),
        b"FDecodeParms".as_slice(),
    ]
    .iter()
    .any(|key| dictionary.contains_key(*key))
    {
        return Err(ClassicContentError::ExternalStream(reference));
    }
    match dictionary.get(b"Filter".as_slice()) {
        None | Some(PdfValue::Null | PdfValue::Name(_)) => {}
        Some(PdfValue::Array(filters))
            if !filters.is_empty()
                && filters
                    .iter()
                    .all(|value| matches!(value, PdfValue::Name(_))) => {}
        _ => return Err(ClassicContentError::InvalidFilter(reference)),
    }
    let length = match dictionary.get(b"Length".as_slice()) {
        Some(PdfValue::Integer(length)) => *length,
        Some(PdfValue::Reference(length_ref)) => {
            let (_, length_body) = index
                .object_at(*length_ref)
                .map_err(ClassicContentError::Object)?;
            if length_body.len() > MAX_DICTIONARY_OBJECT_BYTES {
                return Err(ClassicContentError::InvalidLength(reference));
            }
            read_indirect_integer(length_body)
                .map_err(|_| ClassicContentError::InvalidLength(reference))?
        }
        _ => return Err(ClassicContentError::InvalidLength(reference)),
    };
    let length =
        usize::try_from(length).map_err(|_| ClassicContentError::InvalidLength(reference))?;
    if length > MAX_CONTENT_STREAM_BYTES {
        return Err(ClassicContentError::StreamByteLimit(reference));
    }
    // @dev-id TO-PDF-STREAM-001
    // Never search binary payloads for endstream. The declared Length is
    // checked within the next indexed object boundary before any slicing.
    let offset = prefix.len() - rest.len();
    let after_keyword = body[offset..]
        .strip_prefix(b"stream")
        .ok_or(ClassicContentError::InvalidBoundary(reference))?;
    let payload = after_keyword
        .strip_prefix(b"\r\n")
        .or_else(|| after_keyword.strip_prefix(b"\n"))
        .ok_or(ClassicContentError::InvalidBoundary(reference))?;
    let bytes = payload
        .get(..length)
        .ok_or(ClassicContentError::InvalidLength(reference))?;
    let tail = &payload[length..];
    let tail = tail
        .strip_prefix(b"\r\n")
        .or_else(|| tail.strip_prefix(b"\n"))
        .or_else(|| tail.strip_prefix(b"\r"))
        .ok_or(ClassicContentError::InvalidBoundary(reference))?;
    let (keyword, tail) = token(tail);
    if keyword != b"endstream" {
        return Err(ClassicContentError::InvalidBoundary(reference));
    }
    let (keyword, tail) = token(skip_space(tail));
    if keyword != b"endobj" || !skip_space(tail).is_empty() {
        return Err(ClassicContentError::InvalidBoundary(reference));
    }
    Ok((
        ClassicContentStream {
            reference,
            dictionary,
            bytes,
        },
        offset,
    ))
}
