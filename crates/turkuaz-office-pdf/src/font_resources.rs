// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/font_resources.rs
// Amac: PDF sayfa font kaynaklarini sinirli ve salt okunur cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Nearest inherited Resources, exact references and inert font metadata
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::config::{MAX_PAGE_FONT_RESOURCES, MAX_PAGE_TREE_DEPTH};
use crate::model::{PdfDictionary, PdfEnvelope, PdfObjectReference, PdfValue};
use crate::page_tree::{ClassicPageTreeError, read_tree_indexed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontResourceError {
    Tree(ClassicPageTreeError),
    Object(ClassicCatalogError),
    PageOutOfRange,
    InvalidResources,
    InvalidFontMap,
    InvalidFont,
    FontLimit,
    ParentLimit,
}

/// Inert font definition metadata. No glyph program is loaded or executed.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicFontResource {
    pub name: Vec<u8>,
    pub reference: Option<PdfObjectReference>,
    pub subtype: Vec<u8>,
    pub base_font: Option<Vec<u8>>,
    pub dictionary: PdfDictionary,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ClassicPageFonts {
    pub page: PdfObjectReference,
    pub resource_owner: Option<PdfObjectReference>,
    pub fonts: Vec<ClassicFontResource>,
}

fn dictionary(
    index: &DictionaryIndex<'_>,
    value: PdfValue,
    invalid: FontResourceError,
) -> Result<PdfDictionary, FontResourceError> {
    match value {
        PdfValue::Dictionary(dictionary) => Ok(dictionary),
        PdfValue::Reference(reference) => index
            .dictionary_at(reference)
            .map_err(FontResourceError::Object),
        _ => Err(invalid),
    }
}

// @dev-id TO-PDF-FONT-RES-001
// Resources is an inheritable dictionary as a whole, not a merge of
// individual font names from all ancestors. Null behaves like absence.
pub(crate) fn nearest_resources(
    index: &DictionaryIndex<'_>,
    page: PdfObjectReference,
) -> Result<Option<(PdfObjectReference, PdfDictionary)>, FontResourceError> {
    let mut node = page;
    for _ in 0..=MAX_PAGE_TREE_DEPTH {
        let mut current = index
            .dictionary_at(node)
            .map_err(FontResourceError::Object)?;
        if let Some(value) = current.remove(b"Resources".as_slice())
            && value != PdfValue::Null
        {
            return Ok(Some((
                node,
                dictionary(index, value, FontResourceError::InvalidResources)?,
            )));
        }
        match current.get(b"Parent".as_slice()) {
            Some(PdfValue::Reference(parent)) => node = *parent,
            None => return Ok(None),
            _ => return Err(FontResourceError::InvalidResources),
        }
    }
    Err(FontResourceError::ParentLimit)
}

fn font(
    index: &DictionaryIndex<'_>,
    name: Vec<u8>,
    value: PdfValue,
) -> Result<ClassicFontResource, FontResourceError> {
    let reference = match &value {
        PdfValue::Reference(reference) => Some(*reference),
        _ => None,
    };
    let dictionary = dictionary(index, value, FontResourceError::InvalidFont)?;
    if dictionary
        .get(b"Type".as_slice())
        .is_some_and(|value| !matches!(value, PdfValue::Name(name) if name == b"Font"))
    {
        return Err(FontResourceError::InvalidFont);
    }
    let Some(PdfValue::Name(subtype)) = dictionary.get(b"Subtype".as_slice()) else {
        return Err(FontResourceError::InvalidFont);
    };
    let base_font = match dictionary.get(b"BaseFont".as_slice()) {
        None | Some(PdfValue::Null) => None,
        Some(PdfValue::Name(name)) => Some(name.clone()),
        _ => return Err(FontResourceError::InvalidFont),
    };
    Ok(ClassicFontResource {
        name,
        reference,
        subtype: subtype.clone(),
        base_font,
        dictionary,
    })
}

/// Reads font bindings from the selected classic page's nearest Resources.
/// Direct and single-hop indirect dictionaries are supported. Font
/// dictionaries are retained as metadata, not interpreted as glyph programs.
/// Missing Resources or Font maps yield an empty list. No system font
/// substitution, embedded stream decoding, text layout or rendering occurs.
///
/// # Errors
/// Rejects invalid page trees, references, dictionary types, malformed font
/// metadata and excessive binding counts.
pub fn read_classic_page_fonts(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicPageFonts, FontResourceError> {
    let (tree, index) = read_tree_indexed(envelope).map_err(FontResourceError::Tree)?;
    read_fonts_indexed(&tree, &index, page_index)
}

pub(crate) fn read_fonts_indexed(
    tree: &crate::model::ClassicPageTree,
    index: &DictionaryIndex<'_>,
    page_index: usize,
) -> Result<ClassicPageFonts, FontResourceError> {
    let page = *tree
        .pages
        .get(page_index)
        .ok_or(FontResourceError::PageOutOfRange)?;
    let Some((owner, mut resources)) = nearest_resources(index, page)? else {
        return Ok(ClassicPageFonts {
            page,
            resource_owner: None,
            fonts: Vec::new(),
        });
    };
    let fonts = match resources.remove(b"Font".as_slice()) {
        None | Some(PdfValue::Null) => Vec::new(),
        Some(value) => {
            let bindings = dictionary(index, value, FontResourceError::InvalidFontMap)?;
            if bindings.len() > MAX_PAGE_FONT_RESOURCES {
                return Err(FontResourceError::FontLimit);
            }
            bindings
                .into_iter()
                .map(|(name, value)| font(index, name, value))
                .collect::<Result<Vec<_>, _>>()?
        }
    };
    Ok(ClassicPageFonts {
        page,
        resource_owner: Some(owner),
        fonts,
    })
}
