// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/catalog.rs
// Amac: Katalog ve kok sayfa agaci metadata'sini sinirli olarak okur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Same-envelope reference resolution; declared count only
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::collections::BTreeSet;

use crate::config::{MAX_CLASSIC_XREF_ENTRIES, MAX_DICTIONARY_OBJECT_BYTES};
use crate::direct_value::{DirectValueError, read_indirect_dictionary};
use crate::model::{
    ClassicCatalog, ClassicObjectHeader, PdfDictionary, PdfEnvelope, PdfObjectReference, PdfValue,
};
use crate::object_header::{ClassicObjectHeaderError, read_object_headers_from_table};
use crate::trailer::{ClassicTrailerError, read_trailer_from_table};
use crate::xref::read_classic_xref;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicCatalogError {
    Trailer(ClassicTrailerError),
    ObjectHeader(ClassicObjectHeaderError),
    InvalidReference(PdfObjectReference),
    ObjectBoundary(PdfObjectReference),
    ObjectByteLimit(PdfObjectReference),
    Dictionary(PdfObjectReference, DirectValueError),
    InvalidCatalog,
    InvalidPagesRoot,
    InvalidCount,
    InvalidChildren,
}

/// Inspects the catalog and its direct Pages root in the supported classic
/// profile. The count is declared metadata, not a verified page count.
/// Children are checked against the same xref/header index but not parsed.
///
/// # Errors
/// Rejects unsupported trailers, mismatched headers/references, malformed
/// non-stream dictionaries, invalid root types, counts and direct children.
pub fn read_classic_catalog(envelope: &PdfEnvelope) -> Result<ClassicCatalog, ClassicCatalogError> {
    read_catalog_indexed(envelope).map(|(catalog, _)| catalog)
}

pub(crate) fn read_catalog_indexed(
    envelope: &PdfEnvelope,
) -> Result<(ClassicCatalog, DictionaryIndex<'_>), ClassicCatalogError> {
    let table = read_classic_xref(envelope).map_err(|error| {
        ClassicCatalogError::Trailer(ClassicTrailerError::CrossReference(error))
    })?;
    let trailer =
        read_trailer_from_table(envelope, &table).map_err(ClassicCatalogError::Trailer)?;
    let headers = read_object_headers_from_table(envelope, &table)
        .map_err(ClassicCatalogError::ObjectHeader)?;

    let index = DictionaryIndex::new(envelope, headers);
    let catalog = index.dictionary_at(trailer.root)?;
    if !has_type(&catalog, b"Catalog") {
        return Err(ClassicCatalogError::InvalidCatalog);
    }
    let Some(PdfValue::Reference(pages_root)) = catalog.get(b"Pages".as_slice()) else {
        return Err(ClassicCatalogError::InvalidCatalog);
    };
    let pages_root = *pages_root;
    if pages_root == trailer.root {
        return Err(ClassicCatalogError::InvalidPagesRoot);
    }
    let pages = index.dictionary_at(pages_root)?;
    if !has_type(&pages, b"Pages") || pages.contains_key(b"Parent".as_slice()) {
        return Err(ClassicCatalogError::InvalidPagesRoot);
    }
    let Some(PdfValue::Integer(count)) = pages.get(b"Count".as_slice()) else {
        return Err(ClassicCatalogError::InvalidCount);
    };
    let declared_page_count =
        u32::try_from(*count).map_err(|_| ClassicCatalogError::InvalidCount)?;
    if usize::try_from(declared_page_count).map_or(true, |n| n > MAX_CLASSIC_XREF_ENTRIES) {
        return Err(ClassicCatalogError::InvalidCount);
    }
    let Some(PdfValue::Array(kids)) = pages.get(b"Kids".as_slice()) else {
        return Err(ClassicCatalogError::InvalidChildren);
    };
    let mut direct_children = Vec::new();
    let mut seen = BTreeSet::new();
    for kid in kids {
        let PdfValue::Reference(reference) = kid else {
            return Err(ClassicCatalogError::InvalidChildren);
        };
        if *reference == trailer.root
            || *reference == pages_root
            || !seen.insert(reference.object_number)
        {
            return Err(ClassicCatalogError::InvalidChildren);
        }
        find_header(&index.headers, *reference)?;
        direct_children.push(*reference);
    }
    Ok((
        ClassicCatalog {
            catalog: trailer.root,
            pages_root,
            declared_page_count,
            direct_children,
        },
        index,
    ))
}

pub(crate) fn has_type(dictionary: &PdfDictionary, expected: &[u8]) -> bool {
    matches!(dictionary.get(b"Type".as_slice()), Some(PdfValue::Name(name)) if name.as_slice() == expected)
}

fn find_header(
    headers: &[ClassicObjectHeader],
    reference: PdfObjectReference,
) -> Result<&ClassicObjectHeader, ClassicCatalogError> {
    let index = headers
        .binary_search_by_key(&reference.object_number, |header| header.object_number)
        .map_err(|_| ClassicCatalogError::InvalidReference(reference))?;
    let header = &headers[index];
    if header.generation != reference.generation {
        return Err(ClassicCatalogError::InvalidReference(reference));
    }
    Ok(header)
}

pub(crate) struct DictionaryIndex<'a> {
    envelope: &'a PdfEnvelope,
    headers: Vec<ClassicObjectHeader>,
    offsets: Vec<usize>,
}

impl<'a> DictionaryIndex<'a> {
    fn new(envelope: &'a PdfEnvelope, headers: Vec<ClassicObjectHeader>) -> Self {
        let mut offsets: Vec<_> = headers.iter().map(|header| header.byte_offset).collect();
        offsets.sort_unstable();
        Self {
            envelope,
            headers,
            offsets,
        }
    }

    pub(crate) fn dictionary_at(
        &self,
        reference: PdfObjectReference,
    ) -> Result<PdfDictionary, ClassicCatalogError> {
        let (header, body) = self.object_at(reference)?;
        if body.len() + (header.header_end - header.byte_offset) > MAX_DICTIONARY_OBJECT_BYTES {
            return Err(ClassicCatalogError::ObjectByteLimit(reference));
        }
        read_indirect_dictionary(body)
            .map_err(|error| ClassicCatalogError::Dictionary(reference, error))
    }

    pub(crate) fn object_at(
        &self,
        reference: PdfObjectReference,
    ) -> Result<(ClassicObjectHeader, &'a [u8]), ClassicCatalogError> {
        let header = find_header(&self.headers, reference)?;
        // @dev-id TO-PDF-CATALOG-001
        // Sorted physical offsets avoid a full index scan per tree node.
        // The next indexed offset bounds parsing, not stream ownership.
        let next = self
            .offsets
            .partition_point(|&offset| offset <= header.byte_offset);
        let end = self
            .offsets
            .get(next)
            .copied()
            .unwrap_or(self.envelope.start_xref);
        if header.header_end >= end {
            return Err(ClassicCatalogError::ObjectBoundary(reference));
        }
        Ok((*header, &self.envelope.bytes[header.header_end..end]))
    }
}
