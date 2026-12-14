// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/page_tree.rs
// Amac: Klasik PDF sayfa agacini sinirli ve sirali olarak dogrular
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Exact parent, unique references, subtree counts and leaf order
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::collections::BTreeSet;

use crate::catalog::{ClassicCatalogError, DictionaryIndex, has_type, read_catalog_indexed};
use crate::config::{MAX_CLASSIC_XREF_ENTRIES, MAX_PAGE_TREE_DEPTH};
use crate::model::{ClassicPageTree, PdfDictionary, PdfEnvelope, PdfObjectReference, PdfValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicPageTreeError {
    Catalog(ClassicCatalogError),
    RepeatedNode(PdfObjectReference),
    DepthLimit(PdfObjectReference),
    NodeLimit,
    InvalidType(PdfObjectReference),
    InvalidParent(PdfObjectReference),
    InvalidChildren(PdfObjectReference),
    InvalidCount(PdfObjectReference),
    CountMismatch {
        node: PdfObjectReference,
        declared: u32,
        actual: u32,
    },
}

/// Traverses the supported classic page tree in Kids order and validates
/// each subtree's declared leaf count and exact Parent reference.
///
/// # Errors
/// Rejects unsupported catalogs, invalid dictionaries, repeated nodes,
/// parent mismatches, malformed counts/children and resource-limit violations.
/// Page geometry, content streams and renderability are not validated.
pub fn read_classic_page_tree(
    envelope: &PdfEnvelope,
) -> Result<ClassicPageTree, ClassicPageTreeError> {
    let (catalog, index) = read_catalog_indexed(envelope).map_err(ClassicPageTreeError::Catalog)?;
    let mut traversal = Traversal {
        index: &index,
        seen: BTreeSet::from([catalog.catalog.object_number]),
        pages: Vec::new(),
    };
    let page_count = traversal.visit(catalog.pages_root, None, 0)?;
    Ok(ClassicPageTree {
        catalog: catalog.catalog,
        pages_root: catalog.pages_root,
        page_count,
        pages: traversal.pages,
    })
}

struct Traversal<'a, 'b> {
    index: &'a DictionaryIndex<'b>,
    seen: BTreeSet<u32>,
    pages: Vec<PdfObjectReference>,
}

impl Traversal<'_, '_> {
    fn visit(
        &mut self,
        node: PdfObjectReference,
        parent: Option<PdfObjectReference>,
        depth: usize,
    ) -> Result<u32, ClassicPageTreeError> {
        // @dev-id TO-PDF-PAGETREE-001
        // Reject cycles and shared descendants before parsing them again.
        // Depth is checked before recursion; never allocate from /Count.
        if depth > MAX_PAGE_TREE_DEPTH {
            return Err(ClassicPageTreeError::DepthLimit(node));
        }
        if !self.seen.insert(node.object_number) {
            return Err(ClassicPageTreeError::RepeatedNode(node));
        }
        if self.seen.len() > MAX_CLASSIC_XREF_ENTRIES {
            return Err(ClassicPageTreeError::NodeLimit);
        }
        let dictionary = self.index.dictionary_at(node).map_err(ClassicPageTreeError::Catalog)?;
        match (parent, dictionary.get(b"Parent".as_slice())) {
            (None, None) => {}
            (Some(expected), Some(PdfValue::Reference(actual))) if expected == *actual => {}
            _ => return Err(ClassicPageTreeError::InvalidParent(node)),
        }
        if has_type(&dictionary, b"Pages") {
            return self.visit_branch(node, depth, &dictionary);
        }
        if parent.is_some() && has_type(&dictionary, b"Page") {
            if dictionary.contains_key(b"Kids".as_slice()) {
                return Err(ClassicPageTreeError::InvalidChildren(node));
            }
            self.pages.push(node);
            return Ok(1);
        }
        Err(ClassicPageTreeError::InvalidType(node))
    }

    fn visit_branch(
        &mut self,
        node: PdfObjectReference,
        depth: usize,
        dictionary: &PdfDictionary,
    ) -> Result<u32, ClassicPageTreeError> {
        let Some(PdfValue::Integer(count)) = dictionary.get(b"Count".as_slice()) else {
            return Err(ClassicPageTreeError::InvalidCount(node));
        };
        let declared = u32::try_from(*count).map_err(|_| ClassicPageTreeError::InvalidCount(node))?;
        if usize::try_from(declared).map_or(true, |n| n > MAX_CLASSIC_XREF_ENTRIES) {
            return Err(ClassicPageTreeError::InvalidCount(node));
        }
        let Some(PdfValue::Array(kids)) = dictionary.get(b"Kids".as_slice()) else {
            return Err(ClassicPageTreeError::InvalidChildren(node));
        };
        let mut actual = 0u32;
        for kid in kids {
            let PdfValue::Reference(reference) = kid else {
                return Err(ClassicPageTreeError::InvalidChildren(node));
            };
            actual = actual
                .checked_add(self.visit(*reference, Some(node), depth + 1)?)
                .ok_or(ClassicPageTreeError::NodeLimit)?;
        }
        if actual != declared {
            return Err(ClassicPageTreeError::CountMismatch {
                node,
                declared,
                actual,
            });
        }
        Ok(actual)
    }
}
