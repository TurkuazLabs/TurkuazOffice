// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/viewport.rs
// Amac: PDF sayfa koordinatlarini ekran uzayina ve geriye donusturur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Crop, rotation, UserUnit, DPI and zoom with checked dimensions
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_GRAPHICS_NUMBER, MAX_PAGE_COORDINATE, MAX_PAGE_USER_UNIT, MAX_PROJECTED_COORDINATE,
    MAX_VIEWPORT_DIMENSION, MAX_VIEWPORT_DPI, MAX_VIEWPORT_PIXELS, MAX_VIEWPORT_ZOOM,
    MIN_VIEWPORT_DPI, MIN_VIEWPORT_SCALE, MIN_VIEWPORT_ZOOM, POINTS_PER_INCH,
};
use crate::model::{
    ClassicPageGeometry, PdfAffineMatrix, PdfEnvelope, PdfObjectReference, PdfPoint, PdfRectangle,
};
use crate::page_tree::{ClassicPageTreeError, read_classic_page_layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportError {
    InvalidGeometry,
    InvalidDpi,
    InvalidZoom,
    DimensionLimit,
    PixelLimit,
    CoordinateLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicViewportError {
    Layout(ClassicPageTreeError),
    PageOutOfRange,
    Viewport(ViewportError),
}

/// Continuous device coordinates (origin top left, positive y down).
/// No bitmap allocation, clipping or implicit integer rounding occurs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfViewport {
    page: PdfObjectReference,
    crop: PdfRectangle,
    rotation: u16,
    scale: f64,
    width: u32,
    height: u32,
}

fn valid_coordinate(value: f64, limit: f64) -> bool {
    value.is_finite() && value.abs() <= limit
}

fn valid_crop(crop: PdfRectangle) -> bool {
    [crop.left, crop.bottom, crop.right, crop.top]
        .into_iter()
        .all(|value| valid_coordinate(value, MAX_PAGE_COORDINATE))
        && crop.width() > 0.0
        && crop.height() > 0.0
}

fn dimension(value: f64) -> Result<u32, ViewportError> {
    let rounded = value.ceil();
    if !value.is_finite() || value <= 0.0 || rounded > f64::from(MAX_VIEWPORT_DIMENSION) {
        return Err(ViewportError::DimensionLimit);
    }
    // The checked finite positive integer is exactly representable in u32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixels = rounded as u32;
    Ok(pixels)
}

fn bounded_point(x: f64, y: f64, limit: f64) -> Result<PdfPoint, ViewportError> {
    if valid_coordinate(x, limit) && valid_coordinate(y, limit) {
        Ok(PdfPoint { x, y })
    } else {
        Err(ViewportError::CoordinateLimit)
    }
}

impl PdfViewport {
    /// Constructs a viewport from the resolved crop and rotation.
    /// DPI is physical pixels per inch at zoom 1.0.
    ///
    /// # Errors
    /// Rejects invalid crop, rotation, UserUnit, DPI, zoom or size limits.
    pub fn new(geometry: &ClassicPageGeometry, dpi: f64, zoom: f64) -> Result<Self, ViewportError> {
        if !(MIN_VIEWPORT_DPI..=MAX_VIEWPORT_DPI).contains(&dpi) {
            return Err(ViewportError::InvalidDpi);
        }
        if !(MIN_VIEWPORT_ZOOM..=MAX_VIEWPORT_ZOOM).contains(&zoom) {
            return Err(ViewportError::InvalidZoom);
        }
        let crop = geometry.crop_box;
        if !valid_crop(crop)
            || !matches!(geometry.rotation_degrees, 0 | 90 | 180 | 270)
            || !(geometry.user_unit > 0.0 && geometry.user_unit <= MAX_PAGE_USER_UNIT)
        {
            return Err(ViewportError::InvalidGeometry);
        }
        let scale = geometry.user_unit * (dpi / POINTS_PER_INCH) * zoom;
        if !scale.is_finite() || scale < MIN_VIEWPORT_SCALE {
            return Err(ViewportError::InvalidGeometry);
        }
        let (w, h) = if matches!(geometry.rotation_degrees, 90 | 270) {
            (crop.height(), crop.width())
        } else {
            (crop.width(), crop.height())
        };
        let width = dimension(w * scale)?;
        let height = dimension(h * scale)?;
        if u64::from(width) * u64::from(height) > MAX_VIEWPORT_PIXELS {
            return Err(ViewportError::PixelLimit);
        }
        Ok(Self {
            page: geometry.page,
            crop,
            rotation: geometry.rotation_degrees,
            scale,
            width,
            height,
        })
    }

    #[must_use]
    pub fn page(&self) -> PdfObjectReference {
        self.page
    }

    #[must_use]
    pub fn pixel_dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    // The sample grid pads the fractional crop to a complete output pixel.
    // Continuous crop dimensions still govern clipping.
    pub(crate) fn supersampled(self, factor: u32) -> Result<Self, ViewportError> {
        let width = self
            .width
            .checked_mul(factor)
            .filter(|value| *value <= MAX_VIEWPORT_DIMENSION)
            .ok_or(ViewportError::DimensionLimit)?;
        let height = self
            .height
            .checked_mul(factor)
            .filter(|value| *value <= MAX_VIEWPORT_DIMENSION)
            .ok_or(ViewportError::DimensionLimit)?;
        if factor == 0 || u64::from(width) * u64::from(height) > MAX_VIEWPORT_PIXELS {
            return Err(ViewportError::PixelLimit);
        }
        Ok(Self {
            scale: self.scale * f64::from(factor),
            width,
            height,
            ..self
        })
    }

    // Frobenius norm bounds the largest singular value of the linear CTM.
    // Rotation/reflection of the viewport does not change this bound.
    pub(crate) fn linear_scale_bound(&self, matrix: PdfAffineMatrix) -> f64 {
        let [a, b, c, d, _, _] = matrix.0;
        self.scale * a.hypot(b).hypot(c.hypot(d))
    }

    pub(crate) fn continuous_dimensions(&self) -> (f64, f64) {
        let (width, height) = if matches!(self.rotation, 90 | 270) {
            (self.crop.height(), self.crop.width())
        } else {
            (self.crop.width(), self.crop.height())
        };
        (width * self.scale, height * self.scale)
    }

    // @dev-id TO-PDF-VIEWPORT-001
    // Subtract crop origin before multiplication to avoid large translation
    // cancellation. PDF Rotate is clockwise, device coordinates are y-down.
    /// Maps a default-user-space point to continuous device coordinates.
    /// Points outside the visible crop are not clamped.
    ///
    /// # Errors
    /// Rejects nonfinite or excessive input/result coordinates.
    pub fn project(&self, point: PdfPoint) -> Result<PdfPoint, ViewportError> {
        let point = bounded_point(point.x, point.y, MAX_PAGE_COORDINATE)?;
        let c = self.crop;
        let (x, y) = match self.rotation {
            0 => (point.x - c.left, c.top - point.y),
            90 => (point.y - c.bottom, point.x - c.left),
            180 => (c.right - point.x, point.y - c.bottom),
            270 => (c.top - point.y, c.right - point.x),
            _ => return Err(ViewportError::InvalidGeometry),
        };
        bounded_point(x * self.scale, y * self.scale, MAX_PROJECTED_COORDINATE)
    }

    /// Maps continuous device coordinates back to default user space.
    ///
    /// # Errors
    /// Rejects nonfinite or excessive input/result coordinates.
    pub fn unproject(&self, point: PdfPoint) -> Result<PdfPoint, ViewportError> {
        let point = bounded_point(point.x, point.y, MAX_PROJECTED_COORDINATE)?;
        let (x, y) = (point.x / self.scale, point.y / self.scale);
        let c = self.crop;
        let (x, y) = match self.rotation {
            0 => (c.left + x, c.top - y),
            90 => (c.left + y, c.bottom + x),
            180 => (c.right - x, c.bottom + y),
            270 => (c.right - y, c.top - x),
            _ => return Err(ViewportError::InvalidGeometry),
        };
        bounded_point(x, y, MAX_PAGE_COORDINATE)
    }

    /// Applies a vector paint's CTM before projecting its local point.
    /// This does not transform stroke widths or clip the path.
    ///
    /// # Errors
    /// Rejects invalid matrix coefficients and input/result coordinates.
    pub fn project_user_point(
        &self,
        matrix: PdfAffineMatrix,
        point: PdfPoint,
    ) -> Result<PdfPoint, ViewportError> {
        let point = bounded_point(point.x, point.y, MAX_GRAPHICS_NUMBER)?;
        let [a, b, c, d, e, f] = matrix.0;
        if !matrix
            .0
            .into_iter()
            .all(|value| valid_coordinate(value, MAX_GRAPHICS_NUMBER))
        {
            return Err(ViewportError::CoordinateLimit);
        }
        self.project(PdfPoint {
            x: a * point.x + c * point.y + e,
            y: b * point.x + d * point.y + f,
        })
    }
}

/// Reads the selected page layout and constructs a bounded viewport.
///
/// # Errors
/// Returns layout, page-index, geometry or viewport-limit errors.
pub fn read_classic_page_viewport(
    envelope: &PdfEnvelope,
    page_index: usize,
    dpi: f64,
    zoom: f64,
) -> Result<PdfViewport, ClassicViewportError> {
    let layout = read_classic_page_layout(envelope).map_err(ClassicViewportError::Layout)?;
    let geometry = layout
        .pages
        .get(page_index)
        .ok_or(ClassicViewportError::PageOutOfRange)?;
    PdfViewport::new(geometry, dpi, zoom).map_err(ClassicViewportError::Viewport)
}
