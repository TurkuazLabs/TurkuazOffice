// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/predictor.rs
// Amac: PDF TIFF yatay fark kodlamasini sinirli olarak geri alir
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Sample-aware TIFF predictor, in-place row reconstruction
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
        let value = usize::try_from(*value)
            .map_err(|_| ContentFilterError::UnsupportedParameters)?;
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
            _ => Err(ContentFilterError::UnsupportedParameters),
        }
    }
}

impl Predictor {
    pub(crate) fn apply(
        self,
        bytes: &mut [u8],
        mut charge: impl FnMut(usize) -> Result<(), ContentFilterError>,
    ) -> Result<(), ContentFilterError> {
        let Self::Tiff {
            colors,
            bits,
            samples,
            row_bytes,
        } = self
        else {
            return Ok(());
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
