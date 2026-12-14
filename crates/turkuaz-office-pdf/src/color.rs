// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/color.rs
// Amac: PDF aygit renklerini sinirli ekran renklerine donusturur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Deterministic unmanaged RGB8 preview conversion
// Bagimli Oldugu Katman: Service -> Model

use crate::model::PdfDeviceColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorConversionError {
    InvalidComponent,
}

/// Unmanaged opaque preview RGB bytes, not a calibrated display color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfRgb8 {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

fn validate<const N: usize>(values: [f64; N]) -> Result<[f64; N], ColorConversionError> {
    if values.iter().all(|value| (0.0..=1.0).contains(value)) {
        Ok(values)
    } else {
        Err(ColorConversionError::InvalidComponent)
    }
}

fn quantize(value: f64) -> u8 {
    // Only validated unit components and their bounded products reach here.
    // Round to nearest, ties upward; no gamma or ICC transform is implied.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = (value * f64::from(u8::MAX)).round() as u8;
    byte
}

// @dev-id TO-PDF-COLOR-001
/// Converts a DeviceGray, DeviceRGB or DeviceCMYK color to opaque RGB8.
/// Gray and RGB are mapped directly. CMYK uses the approximate unmanaged
/// preview formula (1 - component) * (1 - black), not a press profile.
/// The original device color remains unchanged in the graphics state.
///
/// # Errors
/// Rejects nonfinite or out-of-range public input components. The content
/// interpreter already clips valid PDF device-color operands to [0, 1].
pub fn device_color_to_rgb8(color: PdfDeviceColor) -> Result<PdfRgb8, ColorConversionError> {
    let [red, green, blue] = match color {
        PdfDeviceColor::Gray(gray) => {
            let [gray] = validate([gray])?;
            [gray; 3]
        }
        PdfDeviceColor::Rgb(rgb) => validate(rgb)?,
        PdfDeviceColor::Cmyk(cmyk) => {
            let [cyan, magenta, yellow, black] = validate(cmyk)?;
            let light = 1.0 - black;
            [
                (1.0 - cyan) * light,
                (1.0 - magenta) * light,
                (1.0 - yellow) * light,
            ]
        }
    };
    Ok(PdfRgb8 {
        red: quantize(red),
        green: quantize(green),
        blue: quantize(blue),
    })
}
