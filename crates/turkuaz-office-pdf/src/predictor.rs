// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/predictor.rs
// Amac: PDF TIFF ve PNG predictor satirlarini sinirli olarak geri alir
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Sample-aware TIFF and byte-aware PNG row reconstruction
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::MAX_PREDICTOR_ROW_BYTES;
use crate::content_filter::ContentFilterError;
use crate::model::PdfValue;

#[derive(Clone, Copy)]
pub(crate) enum Predictor {
    None,
    Tiff {
        colors: usize,
        bits: usize,
        samples: usize,
        row_bytes: usize,
    },
    Png {
        pixel_bytes: usize,
        row_bytes: usize,
    },
}

pub(crate) struct PredictorParameters {
    predictor: usize,
    colors: usize,
    bits: usize,
    columns: usize,
}

impl Default for PredictorParameters {
    fn default() -> Self {
        Self {
            predictor: 1,
            colors: 1,
            bits: 8,
            columns: 1,
        }
    }
}

impl PredictorParameters {
    pub(crate) fn set(&mut self, key: &[u8], value: &PdfValue) -> Result<(), ContentFilterError> {
        let PdfValue::Integer(value) = value else {
            return Err(ContentFilterError::UnsupportedParameters);
        };
        let value =
            usize::try_from(*value).map_err(|_| ContentFilterError::UnsupportedParameters)?;
        match key {
            b"Predictor" => self.predictor = value,
            b"Colors" => self.colors = value,
            b"BitsPerComponent" => self.bits = value,
            b"Columns" => self.columns = value,
            _ => return Err(ContentFilterError::UnsupportedParameters),
        }
        Ok(())
    }

    pub(crate) fn resolve(self) -> Result<Predictor, ContentFilterError> {
        if self.colors == 0 || self.columns == 0 || !matches!(self.bits, 1 | 2 | 4 | 8 | 16) {
            return Err(ContentFilterError::UnsupportedParameters);
        }
        let samples = self
            .colors
            .checked_mul(self.columns)
            .ok_or(ContentFilterError::UnsupportedParameters)?;
        let row_bytes = samples
            .checked_mul(self.bits)
            .map(|bits| bits.div_ceil(8))
            .filter(|&size| size <= MAX_PREDICTOR_ROW_BYTES)
            .ok_or(ContentFilterError::UnsupportedParameters)?;
        match self.predictor {
            1 => Ok(Predictor::None),
            2 => Ok(Predictor::Tiff {
                colors: self.colors,
                bits: self.bits,
                samples,
                row_bytes,
            }),
            10..=15 => Ok(Predictor::Png {
                pixel_bytes: self
                    .colors
                    .checked_mul(self.bits)
                    .ok_or(ContentFilterError::UnsupportedParameters)?
                    .div_ceil(8),
                row_bytes,
            }),
            _ => Err(ContentFilterError::UnsupportedParameters),
        }
    }
}

impl Predictor {
    pub(crate) fn apply(
        self,
        bytes: &mut Vec<u8>,
        mut charge: impl FnMut(usize) -> Result<(), ContentFilterError>,
    ) -> Result<(), ContentFilterError> {
        let (colors, bits, samples, row_bytes) = match self {
            Self::None => return Ok(()),
            Self::Tiff {
                colors,
                bits,
                samples,
                row_bytes,
            } => (colors, bits, samples, row_bytes),
            Self::Png {
                pixel_bytes,
                row_bytes,
            } => return png(bytes, pixel_bytes, row_bytes, charge),
        };
        if !bytes.len().is_multiple_of(row_bytes) {
            return Err(ContentFilterError::InvalidData);
        }
        // @dev-id TO-PDF-PREDICTOR-001
        // Bound per-sample work before touching untrusted rows. Each row
        // resets independently; the previous sample is the same component
        // of the preceding pixel, not necessarily the preceding byte.
        let work = (bytes.len() / row_bytes)
            .checked_mul(samples)
            .ok_or(ContentFilterError::WorkLimit)?;
        charge(work)?;
        for row in bytes.chunks_exact_mut(row_bytes) {
            for index in colors..samples {
                let previous = read_sample(row, index - colors, bits);
                let current = read_sample(row, index, bits);
                let mask = (1u32 << bits) - 1;
                write_sample(row, index, bits, (previous + current) & mask)?;
            }
        }
        Ok(())
    }
}

fn read_sample(row: &[u8], index: usize, bits: usize) -> u32 {
    let offset = index * bits / 8;
    if bits == 16 {
        return u32::from(u16::from_be_bytes([row[offset], row[offset + 1]]));
    }
    let shift = 8 - bits - (index * bits % 8);
    (u32::from(row[offset]) >> shift) & ((1u32 << bits) - 1)
}

fn write_sample(
    row: &mut [u8],
    index: usize,
    bits: usize,
    value: u32,
) -> Result<(), ContentFilterError> {
    let offset = index * bits / 8;
    if bits == 16 {
        let bytes = u16::try_from(value)
            .map_err(|_| ContentFilterError::InvalidData)?
            .to_be_bytes();
        row[offset..offset + 2].copy_from_slice(&bytes);
    } else {
        let shift = 8 - bits - (index * bits % 8);
        let mask = ((1u32 << bits) - 1) << shift;
        let byte = (u32::from(row[offset]) & !mask) | (value << shift);
        row[offset] = u8::try_from(byte).map_err(|_| ContentFilterError::InvalidData)?;
    }
    Ok(())
}

// @dev-id TO-PDF-PREDICTOR-002
// PNG predictors operate on bytes (including packed samples). PDF PNG
// rows carry a filter tag even for predictor values 10-14. The tag
// determines reconstruction. Compact each row forward in place, so
// the prior decoded row is available without a second allocation.
fn png(
    bytes: &mut Vec<u8>,
    pixel_bytes: usize,
    row_bytes: usize,
    mut charge: impl FnMut(usize) -> Result<(), ContentFilterError>,
) -> Result<(), ContentFilterError> {
    let stride = row_bytes + 1;
    if !bytes.len().is_multiple_of(stride) {
        return Err(ContentFilterError::InvalidData);
    }
    charge(bytes.len())?;
    let rows = bytes.len() / stride;
    for row in 0..rows {
        let source = row * stride;
        let target = row * row_bytes;
        let tag = bytes[source];
        if tag > 4 {
            return Err(ContentFilterError::InvalidData);
        }
        for column in 0..row_bytes {
            let raw = bytes[source + 1 + column];
            let left = if column >= pixel_bytes {
                bytes[target + column - pixel_bytes]
            } else {
                0
            };
            let up = if row > 0 {
                bytes[target + column - row_bytes]
            } else {
                0
            };
            let upper_left = if row > 0 && column >= pixel_bytes {
                bytes[target + column - row_bytes - pixel_bytes]
            } else {
                0
            };
            let correction = match tag {
                0 => 0,
                1 => left,
                2 => up,
                3 => u8::midpoint(left, up),
                4 => paeth(left, up, upper_left),
                _ => return Err(ContentFilterError::InvalidData),
            };
            bytes[target + column] = raw.wrapping_add(correction);
        }
    }
    bytes.truncate(rows * row_bytes);
    Ok(())
}

fn paeth(left: u8, up: u8, upper_left: u8) -> u8 {
    let a = i32::from(left);
    let b = i32::from(up);
    let c = i32::from(upper_left);
    let prediction = a + b - c;
    let da = (prediction - a).abs();
    let db = (prediction - b).abs();
    let dc = (prediction - c).abs();
    if da <= db && da <= dc {
        left
    } else if db <= dc {
        up
    } else {
        upper_left
    }
}
