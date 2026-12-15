// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/png.rs
// Amac: RGB8 raster sayfasini sinirli PNG byte dizisine kodlar
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: RGB8 PNG, zlib rows, CRC32 and bounded output
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::io::{self, Write};

use flate2::{Compression, write::ZlibEncoder};

use crate::config::{MAX_PNG_OUTPUT_BYTES, MAX_RASTER_PIXELS, MAX_VIEWPORT_DIMENSION};
use crate::raster::PdfRasterPage;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const CRC_POLYNOMIAL: u32 = 0xedb8_8320;
const RGB8_HEADER: [u8; 5] = [8, 2, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngEncodeError {
    InvalidDimensions,
    InvalidPixels,
    OutputLimit,
    AllocationFailed,
    CompressionFailed,
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < table.len() {
        #[allow(clippy::cast_possible_truncation)]
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 0 {
                value >> 1
            } else {
                (value >> 1) ^ CRC_POLYNOMIAL
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

const CRC_TABLE: [u32; 256] = crc_table();

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        let index = ((crc ^ u32::from(byte)) & 0xff) as usize;
        crc = (crc >> 8) ^ CRC_TABLE[index];
    }
    !crc
}

struct BoundedOutput {
    bytes: Vec<u8>,
    limit: usize,
    failure: Option<PngEncodeError>,
}

impl BoundedOutput {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
            failure: None,
        }
    }

    fn append(&mut self, bytes: &[u8]) -> Result<(), PngEncodeError> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(PngEncodeError::OutputLimit);
        }
        let required = self.bytes.len() + bytes.len();
        if required > self.bytes.capacity() {
            let target = self
                .bytes
                .capacity()
                .saturating_mul(2)
                .max(required)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| PngEncodeError::AllocationFailed)?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn chunk(&mut self, kind: &[u8; 4], data: &[u8]) -> Result<(), PngEncodeError> {
        let length = u32::try_from(data.len()).map_err(|_| PngEncodeError::OutputLimit)?;
        self.append(&length.to_be_bytes())?;
        let start = self.bytes.len();
        self.append(kind)?;
        self.append(data)?;
        let crc = crc32(&self.bytes[start..]);
        self.append(&crc.to_be_bytes())
    }
}

impl Write for BoundedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(error) = self.failure {
            return Err(io::Error::other(format!("{error:?}")));
        }
        match self.append(bytes) {
            Ok(()) => Ok(bytes.len()),
            Err(error) => {
                self.failure = Some(error);
                Err(io::Error::other(format!("{error:?}")))
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn compress_rows(
    page: &PdfRasterPage,
    width: usize,
    output: &mut BoundedOutput,
) -> Result<(), PngEncodeError> {
    let row_size = width
        .checked_mul(3)
        .and_then(|size| size.checked_add(1))
        .ok_or(PngEncodeError::InvalidDimensions)?;
    let mut row = Vec::new();
    row.try_reserve_exact(row_size)
        .map_err(|_| PngEncodeError::AllocationFailed)?;
    let result = (|| -> io::Result<()> {
        let mut encoder = ZlibEncoder::new(&mut *output, Compression::fast());
        for pixels in page.pixels().chunks_exact(width) {
            row.clear();
            row.push(0); // PNG filter None.
            for pixel in pixels {
                row.extend_from_slice(&[pixel.red, pixel.green, pixel.blue]);
            }
            encoder.write_all(&row)?;
        }
        encoder.finish()?;
        Ok(())
    })();
    if let Some(error) = output.failure {
        return Err(error);
    }
    result.map_err(|_| PngEncodeError::CompressionFailed)
}

// @dev-id TO-PDF-PNG-001
/// Encodes a complete opaque raster page as non-interlaced RGB8 PNG.
/// Uses one zlib stream and one IDAT chunk, filter None per row.
/// No filesystem access, metadata, alpha channel or color profile is added.
///
/// # Errors
/// Rejects inconsistent dimensions/pixels, excessive output, allocation
/// failure or compression failure. Never returns a partial PNG.
pub fn encode_raster_png(page: &PdfRasterPage) -> Result<Vec<u8>, PngEncodeError> {
    let (width, height) = page.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if width == 0
        || height == 0
        || width > MAX_VIEWPORT_DIMENSION
        || height > MAX_VIEWPORT_DIMENSION
        || pixels > MAX_RASTER_PIXELS
    {
        return Err(PngEncodeError::InvalidDimensions);
    }
    if usize::try_from(pixels).ok() != Some(page.pixels().len()) {
        return Err(PngEncodeError::InvalidPixels);
    }

    let mut output = BoundedOutput::new(MAX_PNG_OUTPUT_BYTES);
    output.append(SIGNATURE)?;
    let mut header = [0; 13];
    header[..4].copy_from_slice(&width.to_be_bytes());
    header[4..8].copy_from_slice(&height.to_be_bytes());
    header[8..].copy_from_slice(&RGB8_HEADER);
    output.chunk(b"IHDR", &header)?;

    // Compress directly into the final bounded buffer, then patch the
    // IDAT length and append CRC. No full raw or compressed duplicate.
    let length_offset = output.bytes.len();
    output.append(&[0; 4])?;
    let type_offset = output.bytes.len();
    output.append(b"IDAT")?;
    let data_offset = output.bytes.len();
    compress_rows(
        page,
        usize::try_from(width).map_err(|_| PngEncodeError::InvalidDimensions)?,
        &mut output,
    )?;
    let length = u32::try_from(output.bytes.len() - data_offset)
        .map_err(|_| PngEncodeError::OutputLimit)?;
    output.bytes[length_offset..type_offset].copy_from_slice(&length.to_be_bytes());
    let crc = crc32(&output.bytes[type_offset..]);
    output.append(&crc.to_be_bytes())?;
    output.chunk(b"IEND", &[])?;
    Ok(output.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_crc_matches_standard_vectors() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }

    #[test]
    fn png_output_limit_rejects_without_growing_buffer() {
        let mut output = BoundedOutput::new(4);
        output.write_all(b"abcd").unwrap();
        assert!(output.write_all(b"e").is_err());
        assert_eq!(output.bytes, b"abcd");
        assert_eq!(output.failure, Some(PngEncodeError::OutputLimit));
        assert!(output.write(b"").is_err());
    }
}
