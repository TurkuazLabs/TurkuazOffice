// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/content_filter.rs
// Amac: PDF sayfa akislari icin sinirli temel filtre cozumleme
// Modul - FileType: Service - Rust
// Version: 0.4.0
// Aciklama: ASCIIHex, ASCII85, RunLength, Flate, LZW; bounded ordered filter stages
// Bagimli Oldugu Katman: Service -> Model -> Config

use std::borrow::Cow;

use flate2::{Decompress, FlushDecompress, Status};

use crate::config::{
    FLATE_OUTPUT_CHUNK_BYTES, MAX_CONTENT_DECODE_WORK_BYTES, MAX_CONTENT_FILTERS,
    MAX_DECODED_CONTENT_BYTES,
};
use crate::content_stream::{ClassicContentError, read_classic_page_contents};
use crate::lzw::decode_lzw;
use crate::model::{
    ClassicDecodedPage, ClassicDecodedStream, PdfDictionary, PdfEnvelope, PdfObjectReference,
    PdfValue,
};
use crate::predictor::{Predictor, PredictorParameters};
use crate::service::is_pdf_whitespace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentFilterError {
    UnsupportedFilter,
    UnsupportedParameters,
    InvalidFilter,
    FilterLimit,
    InvalidData,
    MissingEndMarker,
    TrailingData,
    OutputLimit,
    WorkLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicDecodeError {
    Content(ClassicContentError),
    Filter(PdfObjectReference, ContentFilterError),
    PageOutputLimit,
}

#[derive(Clone, Copy)]
enum Filter {
    Hex,
    Ascii85,
    RunLength,
    Flate(Predictor),
    Lzw {
        early_change: u16,
        predictor: Predictor,
    },
}

impl Filter {
    fn from_name(name: &[u8]) -> Result<Self, ContentFilterError> {
        match name {
            b"ASCIIHexDecode" => Ok(Self::Hex),
            b"ASCII85Decode" => Ok(Self::Ascii85),
            b"RunLengthDecode" => Ok(Self::RunLength),
            b"FlateDecode" => Ok(Self::Flate(Predictor::None)),
            b"LZWDecode" => Ok(Self::Lzw {
                early_change: 1,
                predictor: Predictor::None,
            }),
            _ => Err(ContentFilterError::UnsupportedFilter),
        }
    }
}

fn filters(dictionary: &PdfDictionary) -> Result<Vec<Filter>, ContentFilterError> {
    let mut names = match dictionary.get(b"Filter".as_slice()) {
        None | Some(PdfValue::Null) => Vec::new(),
        Some(PdfValue::Name(name)) => vec![Filter::from_name(name)?],
        Some(PdfValue::Array(values)) => {
            if values.is_empty() {
                return Err(ContentFilterError::InvalidFilter);
            }
            if values.len() > MAX_CONTENT_FILTERS {
                return Err(ContentFilterError::FilterLimit);
            }
            values
                .iter()
                .map(|value| match value {
                    PdfValue::Name(name) => Filter::from_name(name),
                    _ => Err(ContentFilterError::InvalidFilter),
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        _ => return Err(ContentFilterError::InvalidFilter),
    };
    match dictionary.get(b"DecodeParms".as_slice()) {
        None | Some(PdfValue::Null) => {}
        Some(value @ PdfValue::Dictionary(_))
            if names.len() == 1
                && matches!(
                    dictionary.get(b"Filter".as_slice()),
                    Some(PdfValue::Name(_))
                ) =>
        {
            names[0] = with_parameters(names[0], value)?;
        }
        Some(PdfValue::Array(values))
            if !names.is_empty()
                && values.len() == names.len()
                && matches!(
                    dictionary.get(b"Filter".as_slice()),
                    Some(PdfValue::Array(_))
                ) =>
        {
            for (filter, value) in names.iter_mut().zip(values) {
                *filter = with_parameters(*filter, value)?;
            }
        }
        _ => return Err(ContentFilterError::UnsupportedParameters),
    }
    Ok(names)
}

fn with_parameters(filter: Filter, value: &PdfValue) -> Result<Filter, ContentFilterError> {
    if matches!(value, PdfValue::Null) {
        return Ok(filter);
    }
    let PdfValue::Dictionary(parameters) = value else {
        return Err(ContentFilterError::UnsupportedParameters);
    };
    if !matches!(filter, Filter::Flate(_) | Filter::Lzw { .. }) {
        return Err(ContentFilterError::UnsupportedParameters);
    }
    let mut early_change = 1;
    let mut predictor = PredictorParameters::default();
    for (key, value) in parameters {
        match (key.as_slice(), value) {
            (b"EarlyChange", PdfValue::Integer(value @ (0 | 1)))
                if matches!(filter, Filter::Lzw { .. }) =>
            {
                early_change =
                    u16::try_from(*value).map_err(|_| ContentFilterError::UnsupportedParameters)?;
            }
            _ => predictor.set(key, value)?,
        }
    }
    let predictor = predictor.resolve()?;
    match filter {
        Filter::Flate(_) => Ok(Filter::Flate(predictor)),
        Filter::Lzw { .. } => Ok(Filter::Lzw {
            early_change,
            predictor,
        }),
        _ => Err(ContentFilterError::UnsupportedParameters),
    }
}

pub(crate) struct Budget {
    remaining: usize,
}

impl Budget {
    pub(crate) fn new() -> Self {
        Self {
            remaining: MAX_CONTENT_DECODE_WORK_BYTES,
        }
    }

    fn charge(&mut self, size: usize) -> Result<(), ContentFilterError> {
        self.remaining = self
            .remaining
            .checked_sub(size)
            .ok_or(ContentFilterError::WorkLimit)?;
        Ok(())
    }
}

struct Output<'a> {
    bytes: Vec<u8>,
    budget: &'a mut Budget,
    limit: usize,
}

impl Output<'_> {
    fn append(&mut self, bytes: &[u8]) -> Result<(), ContentFilterError> {
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(ContentFilterError::OutputLimit);
        }
        self.budget.charge(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

fn whitespace_tail(input: &[u8]) -> Result<(), ContentFilterError> {
    if input.iter().all(|&byte| is_pdf_whitespace(byte)) {
        Ok(())
    } else {
        Err(ContentFilterError::TrailingData)
    }
}

fn hex(input: &[u8], output: &mut Output<'_>) -> Result<(), ContentFilterError> {
    let mut high = None;
    for (index, &byte) in input.iter().enumerate() {
        if is_pdf_whitespace(byte) {
            continue;
        }
        if byte == b'>' {
            if let Some(value) = high {
                output.append(&[value * 16])?;
            }
            return whitespace_tail(&input[index + 1..]);
        }
        let value = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => return Err(ContentFilterError::InvalidData),
        };
        if let Some(previous) = high.take() {
            output.append(&[previous * 16 + value])?;
        } else {
            high = Some(value);
        }
    }
    Err(ContentFilterError::MissingEndMarker)
}

fn ascii85_group(digits: &[u8; 5]) -> Result<[u8; 4], ContentFilterError> {
    let mut value = 0u64;
    for &digit in digits {
        value = value * 85 + u64::from(digit);
    }
    Ok(u32::try_from(value)
        .map_err(|_| ContentFilterError::InvalidData)?
        .to_be_bytes())
}

fn ascii85(input: &[u8], output: &mut Output<'_>) -> Result<(), ContentFilterError> {
    let mut digits = [84; 5];
    let mut count = 0usize;
    let mut offset = 0usize;
    while let Some(&byte) = input.get(offset) {
        offset += 1;
        match byte {
            byte if is_pdf_whitespace(byte) => {}
            b'~' => {
                if input.get(offset) != Some(&b'>') {
                    return Err(ContentFilterError::InvalidData);
                }
                if count == 1 {
                    return Err(ContentFilterError::InvalidData);
                }
                if count > 1 {
                    let bytes = ascii85_group(&digits)?;
                    output.append(&bytes[..count - 1])?;
                }
                return whitespace_tail(&input[offset + 1..]);
            }
            b'z' if count == 0 => output.append(&[0; 4])?,
            b'!'..=b'u' => {
                digits[count] = byte - b'!';
                count += 1;
                if count == 5 {
                    output.append(&ascii85_group(&digits)?)?;
                    digits = [84; 5];
                    count = 0;
                }
            }
            _ => return Err(ContentFilterError::InvalidData),
        }
    }
    Err(ContentFilterError::MissingEndMarker)
}

fn run_length(mut input: &[u8], output: &mut Output<'_>) -> Result<(), ContentFilterError> {
    while let Some((&control, rest)) = input.split_first() {
        input = rest;
        match control {
            0..=127 => {
                let count = usize::from(control) + 1;
                let bytes = input.get(..count).ok_or(ContentFilterError::InvalidData)?;
                output.append(bytes)?;
                input = &input[count..];
            }
            128 => {
                return if input.is_empty() {
                    Ok(())
                } else {
                    Err(ContentFilterError::TrailingData)
                };
            }
            129..=255 => {
                let (&byte, rest) = input.split_first().ok_or(ContentFilterError::InvalidData)?;
                let count = 257 - usize::from(control);
                output.append(&[byte; 128][..count])?;
                input = rest;
            }
        }
    }
    Err(ContentFilterError::MissingEndMarker)
}

// @dev-id TO-PDF-FLATE-001
// Accept exactly one zlib stream. Check progress, checksum/end status,
// trailing bytes and the shared output/work budgets on every chunk.
fn flate(input: &[u8], output: &mut Output<'_>) -> Result<(), ContentFilterError> {
    let mut decoder = Decompress::new(true);
    let mut chunk = [0u8; FLATE_OUTPUT_CHUNK_BYTES];
    let mut offset = 0usize;
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let status = decoder
            .decompress(&input[offset..], &mut chunk, FlushDecompress::None)
            .map_err(|_| ContentFilterError::InvalidData)?;
        let consumed = usize::try_from(decoder.total_in() - before_in)
            .map_err(|_| ContentFilterError::InvalidData)?;
        let produced = usize::try_from(decoder.total_out() - before_out)
            .map_err(|_| ContentFilterError::InvalidData)?;
        offset = offset
            .checked_add(consumed)
            .filter(|&next| next <= input.len())
            .ok_or(ContentFilterError::InvalidData)?;
        let bytes = chunk
            .get(..produced)
            .ok_or(ContentFilterError::InvalidData)?;
        output.append(bytes)?;
        if status == Status::StreamEnd {
            return if offset == input.len() {
                Ok(())
            } else {
                Err(ContentFilterError::TrailingData)
            };
        }
        if consumed == 0 && produced == 0 {
            return Err(ContentFilterError::InvalidData);
        }
    }
}

fn decode_stage(
    filter: Filter,
    input: &[u8],
    budget: &mut Budget,
    limit: usize,
) -> Result<Vec<u8>, ContentFilterError> {
    budget.charge(input.len())?;
    let mut output = Output {
        bytes: Vec::new(),
        budget,
        limit,
    };
    match filter {
        Filter::Hex => hex(input, &mut output)?,
        Filter::Ascii85 => ascii85(input, &mut output)?,
        Filter::RunLength => run_length(input, &mut output)?,
        Filter::Flate(_) => flate(input, &mut output)?,
        Filter::Lzw { early_change, .. } => {
            decode_lzw(input, early_change, |bytes| output.append(bytes))?;
        }
    }
    let predictor = match filter {
        Filter::Flate(predictor) | Filter::Lzw { predictor, .. } => predictor,
        _ => Predictor::None,
    };
    let mut bytes = output.bytes;
    predictor.apply(&mut bytes, |work| budget.charge(work))?;
    Ok(bytes)
}

// Use the same filter pipeline for page content and bounded resource
// streams. Every intermediate output obeys the caller's size limit.
pub(crate) fn decode_stream_bytes<'a>(
    dictionary: &PdfDictionary,
    input: &'a [u8],
    budget: &mut Budget,
    limit: usize,
) -> Result<Cow<'a, [u8]>, ContentFilterError> {
    let mut bytes = Cow::Borrowed(input);
    for filter in filters(dictionary)? {
        bytes = Cow::Owned(decode_stage(filter, &bytes, budget, limit)?);
    }
    if bytes.len() > limit {
        return Err(ContentFilterError::OutputLimit);
    }
    if matches!(&bytes, Cow::Borrowed(_)) {
        budget.charge(bytes.len())?;
    }
    Ok(bytes)
}

/// Decodes supported filters in listed order for the selected classic page.
/// Raw and decoded APIs share the same tree and stream validation.
/// No graphics execution, decompression of unsupported formats or repair.
///
/// # Errors
/// Returns typed raw-content, unsupported filter/parameter, malformed data,
/// output or aggregate work errors. No partial page is returned.
pub fn decode_classic_page_contents(
    envelope: &PdfEnvelope,
    page_index: usize,
) -> Result<ClassicDecodedPage, ClassicDecodeError> {
    let raw =
        read_classic_page_contents(envelope, page_index).map_err(ClassicDecodeError::Content)?;
    let mut budget = Budget::new();
    let mut remaining = MAX_DECODED_CONTENT_BYTES;
    let mut streams = Vec::new();
    for stream in raw.streams {
        let wrap = |error| ClassicDecodeError::Filter(stream.reference, error);
        let bytes = decode_stream_bytes(
            &stream.dictionary,
            stream.bytes,
            &mut budget,
            MAX_DECODED_CONTENT_BYTES,
        )
        .map_err(wrap)?;
        // @dev-id TO-PDF-FILTER-001
        // Each stage and the whole page have independent output bounds.
        // Charge repeated streams and intermediate input/output, not only
        // the final bytes, to limit amplification from filter chains.
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or(ClassicDecodeError::PageOutputLimit)?;
        streams.push(ClassicDecodedStream {
            reference: stream.reference,
            bytes: bytes.into_owned(),
        });
    }
    Ok(ClassicDecodedPage {
        page: raw.page,
        streams,
    })
}
