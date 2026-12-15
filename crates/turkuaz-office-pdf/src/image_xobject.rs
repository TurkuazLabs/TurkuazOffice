// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/image_xobject.rs
// Amac: Gorsel XObject kaynaklarini sinirli ve salt okunur cozer
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Exact resource names, bounded opaque 8-bit image samples
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::borrow::Cow;

use crate::catalog::{ClassicCatalogError, DictionaryIndex};
use crate::color::PdfRgb8;
use crate::config::{MAX_IMAGE_DIMENSION, MAX_IMAGE_PIXELS, MAX_PAGE_XOBJECTS};
use crate::content_filter::{Budget, ContentFilterError, decode_stream_bytes};
use crate::content_stream::{ClassicContentError, read_stream};
use crate::font_resources::{FontResourceError, nearest_resources};
use crate::model::{PdfDictionary, PdfEnvelope, PdfObjectReference, PdfValue};
use crate::page_tree::{ClassicPageTreeError, read_tree_indexed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageXObjectError {
    Tree(ClassicPageTreeError),
    Resources(FontResourceError),
    Object(ClassicCatalogError),
    PageOutOfRange,
    MissingImage,
    InvalidXObjectMap,
    ResourceLimit,
    InvalidReference,
    Stream(ClassicContentError),
    InvalidType,
    UnsupportedSubtype,
    InvalidDimensions,
    PixelLimit,
    UnsupportedBits,
    UnsupportedColorSpace,
    UnsupportedImageFeature,
    UnsupportedParameters,
    Filter(ContentFilterError),
    SampleLength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageColorSpace {
    DeviceGray,
    DeviceRgb,
}

impl ImageColorSpace {
    fn channels(self) -> usize {
        match self {
            Self::DeviceGray => 1,
            Self::DeviceRgb => 3,
        }
    }
}

/// Opaque, top-to-bottom, left-to-right 8-bit source samples.
/// Raw streams borrow the envelope; filtered streams own their bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct ClassicImage<'a> {
    pub reference: PdfObjectReference,
    width: u32,
    height: u32,
    color_space: ImageColorSpace,
    samples: Cow<'a, [u8]>,
}

impl ClassicImage<'_> {
    #[must_use]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    #[must_use]
    pub fn color_space(&self) -> ImageColorSpace {
        self.color_space
    }

    #[must_use]
    pub fn samples(&self) -> &[u8] {
        &self.samples
    }

    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<PdfRgb8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = usize::try_from(u64::from(y) * u64::from(self.width) + u64::from(x))
            .ok()?
            .checked_mul(self.color_space.channels())?;
        let red = *self.samples.get(offset)?;
        let (green, blue) = match self.color_space {
            ImageColorSpace::DeviceGray => (red, red),
            ImageColorSpace::DeviceRgb => (
                *self.samples.get(offset + 1)?,
                *self.samples.get(offset + 2)?,
            ),
        };
        Some(PdfRgb8 { red, green, blue })
    }
}

fn dimension(dictionary: &PdfDictionary, key: &[u8]) -> Result<u32, ImageXObjectError> {
    let Some(PdfValue::Integer(value)) = dictionary.get(key) else {
        return Err(ImageXObjectError::InvalidDimensions);
    };
    u32::try_from(*value)
        .ok()
        .filter(|&size| size > 0 && size <= MAX_IMAGE_DIMENSION)
        .ok_or(ImageXObjectError::InvalidDimensions)
}

// @dev-id TO-PDF-IMAGE-001
// @purpose Resolve a single exact resource binding without opening unused streams.
// @reason Reuse nearest inherited Resources and validated object references.
// @contract Direct or single-hop XObject map; indirect stream binding only.
pub(crate) fn image_bindings(
    index: &DictionaryIndex<'_>,
    page: PdfObjectReference,
) -> Result<PdfDictionary, ImageXObjectError> {
    let Some((_, mut resources)) =
        nearest_resources(index, page).map_err(ImageXObjectError::Resources)?
    else {
        return Err(ImageXObjectError::MissingImage);
    };
    let bindings = match resources.remove(b"XObject".as_slice()) {
        None | Some(PdfValue::Null) => return Err(ImageXObjectError::MissingImage),
        Some(PdfValue::Dictionary(dictionary)) => dictionary,
        Some(PdfValue::Reference(reference)) => index
            .dictionary_at(reference)
            .map_err(ImageXObjectError::Object)?,
        _ => return Err(ImageXObjectError::InvalidXObjectMap),
    };
    if bindings.len() > MAX_PAGE_XOBJECTS {
        return Err(ImageXObjectError::ResourceLimit);
    }
    Ok(bindings)
}

pub(crate) fn image_reference(
    bindings: &PdfDictionary,
    name: &[u8],
) -> Result<PdfObjectReference, ImageXObjectError> {
    match bindings.get(name) {
        None | Some(PdfValue::Null) => Err(ImageXObjectError::MissingImage),
        Some(PdfValue::Reference(reference)) => Ok(*reference),
        _ => Err(ImageXObjectError::InvalidReference),
    }
}

// @dev-id TO-PDF-IMAGE-002
// @purpose Decode a selected image with strict sample geometry.
// @reason Never allocate using unchecked dimensions or ignore image effects.
// @contract Only opaque 8-bit Gray/RGB with default decode and no interpolation.
pub(crate) fn read_indexed_image<'a>(
    index: &DictionaryIndex<'a>,
    reference: PdfObjectReference,
    budget: &mut Budget,
) -> Result<ClassicImage<'a>, ImageXObjectError> {
    let (stream, _) = read_stream(index, reference).map_err(ImageXObjectError::Stream)?;
    let dictionary = &stream.dictionary;
    if dictionary
        .get(b"Type".as_slice())
        .is_some_and(|value| !matches!(value, PdfValue::Name(name) if name == b"XObject"))
    {
        return Err(ImageXObjectError::InvalidType);
    }
    if !matches!(dictionary.get(b"Subtype".as_slice()), Some(PdfValue::Name(name)) if name == b"Image")
    {
        return Err(ImageXObjectError::UnsupportedSubtype);
    }
    let width = dimension(dictionary, b"Width")?;
    let height = dimension(dictionary, b"Height")?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_IMAGE_PIXELS {
        return Err(ImageXObjectError::PixelLimit);
    }
    for key in [b"ImageMask".as_slice(), b"Interpolate".as_slice()] {
        if !matches!(
            dictionary.get(key),
            None | Some(PdfValue::Null | PdfValue::Boolean(false))
        ) {
            return Err(ImageXObjectError::UnsupportedImageFeature);
        }
    }
    for key in [
        b"Mask".as_slice(),
        b"SMask".as_slice(),
        b"SMaskInData".as_slice(),
        b"Decode".as_slice(),
        b"Alternates".as_slice(),
        b"OC".as_slice(),
        b"OPI".as_slice(),
    ] {
        if dictionary
            .get(key)
            .is_some_and(|value| *value != PdfValue::Null)
        {
            return Err(ImageXObjectError::UnsupportedImageFeature);
        }
    }
    if !matches!(
        dictionary.get(b"BitsPerComponent".as_slice()),
        Some(PdfValue::Integer(8))
    ) {
        return Err(ImageXObjectError::UnsupportedBits);
    }
    let color_space = match dictionary.get(b"ColorSpace".as_slice()) {
        Some(PdfValue::Name(name)) if name == b"DeviceGray" => ImageColorSpace::DeviceGray,
        Some(PdfValue::Name(name)) if name == b"DeviceRGB" => ImageColorSpace::DeviceRgb,
        _ => return Err(ImageXObjectError::UnsupportedColorSpace),
    };
    if dictionary
        .get(b"DecodeParms".as_slice())
        .is_some_and(|value| *value != PdfValue::Null)
    {
        return Err(ImageXObjectError::UnsupportedParameters);
    }
    let expected = usize::try_from(pixels)
        .ok()
        .and_then(|count| count.checked_mul(color_space.channels()))
        .ok_or(ImageXObjectError::PixelLimit)?;
    let samples = decode_stream_bytes(dictionary, stream.bytes, budget, expected)
        .map_err(ImageXObjectError::Filter)?;
    if samples.len() != expected {
        return Err(ImageXObjectError::SampleLength);
    }
    Ok(ClassicImage {
        reference,
        width,
        height,
        color_space,
        samples,
    })
}

/// Read one named image from the nearest classic page Resources.
/// Supports opaque 8-bit DeviceGray/DeviceRGB with default Decode, raw
/// samples and existing lossless filters without non-null DecodeParms.
/// No JPEG, predictors, masks, interpolation, Form XObjects or painting.
///
/// # Errors
/// Rejects invalid page/resource references, unsupported image features,
/// malformed streams and excessive dimensions, pixels or sample lengths.
pub fn read_classic_image_xobject<'a>(
    envelope: &'a PdfEnvelope,
    page_index: usize,
    resource_name: &[u8],
) -> Result<ClassicImage<'a>, ImageXObjectError> {
    let (tree, index) = read_tree_indexed(envelope).map_err(ImageXObjectError::Tree)?;
    let page = *tree
        .pages
        .get(page_index)
        .ok_or(ImageXObjectError::PageOutOfRange)?;
    let bindings = image_bindings(&index, page)?;
    let reference = image_reference(&bindings, resource_name)?;
    read_indexed_image(&index, reference, &mut Budget::new())
}
