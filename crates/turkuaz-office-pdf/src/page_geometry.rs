// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/page_geometry.rs
// Amac: PDF sayfa geometrisini ve kalitimini cozumler
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Direct rectangles, crop intersection, rotation and user unit
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{MAX_PAGE_COORDINATE, MAX_PAGE_USER_UNIT};
use crate::model::{
    ClassicPageGeometry, PdfDictionary, PdfObjectReference, PdfRectangle, PdfValue,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageGeometryError {
    MissingMediaBox(PdfObjectReference),
    InvalidMediaBox(PdfObjectReference),
    InvalidCropBox(PdfObjectReference),
    InvalidRotation(PdfObjectReference),
    InvalidUserUnit(PdfObjectReference),
    EmptyVisibleBox(PdfObjectReference),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct InheritedGeometry {
    media: Option<PdfRectangle>,
    crop: Option<PdfRectangle>,
    rotation: u16,
}

fn present<'a>(dictionary: &'a PdfDictionary, key: &[u8]) -> Option<&'a PdfValue> {
    dictionary
        .get(key)
        .filter(|value| !matches!(value, PdfValue::Null))
}

fn number(value: &PdfValue) -> Option<f64> {
    let value = match value {
        PdfValue::Integer(value) => f64::from(i32::try_from(*value).ok()?),
        PdfValue::Real(value) => value.parse::<f64>().ok()?,
        _ => return None,
    };
    (value.is_finite() && value.abs() <= MAX_PAGE_COORDINATE).then_some(value)
}

fn rectangle(value: &PdfValue) -> Option<PdfRectangle> {
    let PdfValue::Array(values) = value else {
        return None;
    };
    let [x1, y1, x2, y2] = values.as_slice() else {
        return None;
    };
    let (x1, y1, x2, y2) = (number(x1)?, number(y1)?, number(x2)?, number(y2)?);
    let result = PdfRectangle {
        left: x1.min(x2),
        bottom: y1.min(y2),
        right: x1.max(x2),
        top: y1.max(y2),
    };
    (result.width() > 0.0 && result.height() > 0.0).then_some(result)
}

fn rotation(value: &PdfValue) -> Option<u16> {
    let PdfValue::Integer(value) = value else {
        return None;
    };
    if value % 90 != 0 {
        return None;
    }
    u16::try_from(value.rem_euclid(360)).ok()
}

impl InheritedGeometry {
    pub(crate) fn resolve(
        mut self,
        node: PdfObjectReference,
        dictionary: &PdfDictionary,
    ) -> Result<Self, PageGeometryError> {
        if let Some(value) = present(dictionary, b"MediaBox") {
            self.media = Some(rectangle(value).ok_or(PageGeometryError::InvalidMediaBox(node))?);
        }
        if let Some(value) = present(dictionary, b"CropBox") {
            self.crop = Some(rectangle(value).ok_or(PageGeometryError::InvalidCropBox(node))?);
        }
        if let Some(value) = present(dictionary, b"Rotate") {
            self.rotation = rotation(value).ok_or(PageGeometryError::InvalidRotation(node))?;
        }
        Ok(self)
    }

    pub(crate) fn finish(
        self,
        page: PdfObjectReference,
        dictionary: &PdfDictionary,
    ) -> Result<ClassicPageGeometry, PageGeometryError> {
        let media = self.media.ok_or(PageGeometryError::MissingMediaBox(page))?;
        let crop = self.crop.unwrap_or(media);
        // @dev-id TO-PDF-GEOMETRY-001
        // Crop defaults to the resolved media box, and its visible area is
        // clipped to media. Rotation affects visible dimensions, not coordinates.
        let crop = PdfRectangle {
            left: crop.left.max(media.left),
            bottom: crop.bottom.max(media.bottom),
            right: crop.right.min(media.right),
            top: crop.top.min(media.top),
        };
        if crop.width() <= 0.0 || crop.height() <= 0.0 {
            return Err(PageGeometryError::EmptyVisibleBox(page));
        }
        // UserUnit is page-local, not inherited. A unit is 1/72 inch at 1.0.
        let user_unit = match present(dictionary, b"UserUnit") {
            Some(value) => number(value)
                .filter(|&value| value > 0.0 && value <= MAX_PAGE_USER_UNIT)
                .ok_or(PageGeometryError::InvalidUserUnit(page))?,
            None => 1.0,
        };
        let (width, height) = if matches!(self.rotation, 90 | 270) {
            (crop.height(), crop.width())
        } else {
            (crop.width(), crop.height())
        };
        let width_points = width * user_unit;
        let height_points = height * user_unit;
        if !width_points.is_finite()
            || !height_points.is_finite()
            || width_points <= 0.0
            || height_points <= 0.0
        {
            return Err(PageGeometryError::EmptyVisibleBox(page));
        }
        Ok(ClassicPageGeometry {
            page,
            media_box: media,
            crop_box: crop,
            rotation_degrees: self.rotation,
            user_unit,
            width_points,
            height_points,
        })
    }
}
