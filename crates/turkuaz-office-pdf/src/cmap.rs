// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/cmap.rs
// Amac: Basit font ToUnicode CMap eslemelerini sinirli olarak okur
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Inert single-byte CMap grammar with strict UTF-16BE
// Bagimli Oldugu Katman: Service -> Model -> Config

use crate::config::{
    MAX_CMAP_BLOCK_ENTRIES, MAX_CMAP_DESTINATION_BYTES, MAX_SIMPLE_CMAP_BYTES,
    SIMPLE_FONT_CODE_COUNT,
};
use crate::direct_value::{read_content_operand, skip_space, token};
use crate::model::PdfValue;
use crate::service::is_pdf_whitespace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToUnicodeError {
    InputLimit,
    Syntax,
    UnsupportedOperator,
    UnsupportedCodeWidth,
    BlockLimit,
    InvalidCodeRange,
    OverlappingCodeSpace,
    MissingCodeSpace,
    CodeOutsideSpace,
    DuplicateMapping,
    DestinationLimit,
    InvalidUtf16,
    RangeOverflow,
}

/// One-byte ToUnicode map. A missing code is not guessed or replaced.
#[derive(Debug, PartialEq, Eq)]
pub struct SimpleToUnicode {
    values: [Option<String>; SIMPLE_FONT_CODE_COUNT],
}

impl SimpleToUnicode {
    pub(crate) fn into_values(self) -> [Option<String>; SIMPLE_FONT_CODE_COUNT] {
        self.values
    }

    #[must_use]
    pub fn unicode(&self, code: u8) -> Option<&str> {
        self.values[usize::from(code)].as_deref()
    }
}

fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn destination(bytes: &[u8]) -> Result<String, ToUnicodeError> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return Err(ToUnicodeError::InvalidUtf16);
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|pair| u16::from_be_bytes(*pair));
    char::decode_utf16(units)
        .map(|value| value.map_err(|_| ToUnicodeError::InvalidUtf16))
        .collect()
}

fn increment(bytes: &mut [u8]) -> Result<(), ToUnicodeError> {
    // Fixed-width big-endian increment; reject carry beyond the field.
    for byte in bytes.iter_mut().rev() {
        if let Some(value) = byte.checked_add(1) {
            *byte = value;
            return Ok(());
        }
        *byte = 0;
    }
    Err(ToUnicodeError::RangeOverflow)
}

struct Parser<'a> {
    input: &'a [u8],
    codespace: [bool; SIMPLE_FONT_CODE_COUNT],
    map: SimpleToUnicode,
    metadata: u8,
    started_mappings: bool,
}

impl<'a> Parser<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            codespace: [false; SIMPLE_FONT_CODE_COUNT],
            map: SimpleToUnicode {
                values: std::array::from_fn(|_| None),
            },
            metadata: 0,
            started_mappings: false,
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.input = skip_space(self.input);
        self.input.first().copied()
    }

    fn word(&mut self) -> Result<&'a [u8], ToUnicodeError> {
        self.input = skip_space(self.input);
        let (word, rest) = token(self.input);
        if word.is_empty() {
            return Err(ToUnicodeError::Syntax);
        }
        self.input = rest;
        Ok(word)
    }

    fn expect(&mut self, expected: &[u8]) -> Result<(), ToUnicodeError> {
        if self.word()? != expected {
            return Err(ToUnicodeError::Syntax);
        }
        Ok(())
    }

    fn delimiter(&mut self, expected: u8) -> Result<(), ToUnicodeError> {
        if self.peek() != Some(expected) {
            return Err(ToUnicodeError::Syntax);
        }
        self.input = &self.input[1..];
        Ok(())
    }

    fn name(&mut self) -> Result<&'a [u8], ToUnicodeError> {
        self.delimiter(b'/')?;
        let (name, rest) = token(self.input);
        if name.is_empty() {
            return Err(ToUnicodeError::Syntax);
        }
        self.input = rest;
        Ok(name)
    }

    fn expect_name(&mut self, expected: &[u8]) -> Result<(), ToUnicodeError> {
        if self.name()? != expected {
            return Err(ToUnicodeError::Syntax);
        }
        Ok(())
    }

    fn count(word: &[u8]) -> Result<usize, ToUnicodeError> {
        if word.is_empty() || !word.iter().all(u8::is_ascii_digit) {
            return Err(ToUnicodeError::UnsupportedOperator);
        }
        let count = std::str::from_utf8(word)
            .map_err(|_| ToUnicodeError::Syntax)?
            .parse::<usize>()
            .map_err(|_| ToUnicodeError::BlockLimit)?;
        if count == 0 || count > MAX_CMAP_BLOCK_ENTRIES {
            return Err(ToUnicodeError::BlockLimit);
        }
        Ok(count)
    }

    fn hex(&mut self) -> Result<Vec<u8>, ToUnicodeError> {
        self.delimiter(b'<')?;
        let mut bytes = Vec::new();
        let mut high = None;
        while let Some((&byte, rest)) = self.input.split_first() {
            self.input = rest;
            if byte == b'>' {
                if high.is_some() || bytes.is_empty() {
                    return Err(ToUnicodeError::Syntax);
                }
                return Ok(bytes);
            }
            if is_pdf_whitespace(byte) {
                continue;
            }
            let value = nibble(byte).ok_or(ToUnicodeError::Syntax)?;
            if let Some(first) = high.take() {
                if bytes.len() >= MAX_CMAP_DESTINATION_BYTES {
                    return Err(ToUnicodeError::DestinationLimit);
                }
                bytes.push(first * 16 + value);
            } else {
                high = Some(value);
            }
        }
        Err(ToUnicodeError::Syntax)
    }

    fn code(&mut self) -> Result<u8, ToUnicodeError> {
        let bytes = self.hex()?;
        let [code] = bytes.as_slice() else {
            return Err(ToUnicodeError::UnsupportedCodeWidth);
        };
        Ok(*code)
    }

    fn range(&mut self) -> Result<std::ops::RangeInclusive<u8>, ToUnicodeError> {
        let first = self.code()?;
        let last = self.code()?;
        if first > last {
            return Err(ToUnicodeError::InvalidCodeRange);
        }
        Ok(first..=last)
    }

    fn codespaces(&mut self, count: usize) -> Result<(), ToUnicodeError> {
        if self.started_mappings {
            return Err(ToUnicodeError::Syntax);
        }
        for _ in 0..count {
            for code in self.range()? {
                let slot = &mut self.codespace[usize::from(code)];
                if *slot {
                    return Err(ToUnicodeError::OverlappingCodeSpace);
                }
                *slot = true;
            }
        }
        self.expect(b"endcodespacerange")
    }

    fn assign(&mut self, code: u8, bytes: &[u8]) -> Result<(), ToUnicodeError> {
        let index = usize::from(code);
        if !self.codespace[index] {
            return Err(ToUnicodeError::CodeOutsideSpace);
        }
        if self.map.values[index].is_some() {
            return Err(ToUnicodeError::DuplicateMapping);
        }
        self.map.values[index] = Some(destination(bytes)?);
        Ok(())
    }

    fn bfchars(&mut self, count: usize) -> Result<(), ToUnicodeError> {
        self.started_mappings = true;
        for _ in 0..count {
            let code = self.code()?;
            let bytes = self.hex()?;
            self.assign(code, &bytes)?;
        }
        self.expect(b"endbfchar")
    }

    // @dev-id TO-PDF-CMAP-001
    // The source range is inherently bounded by the one-byte code space.
    // Array destinations must match its exact length. Scalar destinations
    // increment the fixed-width byte string before UTF-16BE validation.
    fn bfranges(&mut self, count: usize) -> Result<(), ToUnicodeError> {
        self.started_mappings = true;
        for _ in 0..count {
            let range = self.range()?;
            if self.peek() == Some(b'[') {
                self.delimiter(b'[')?;
                for code in range {
                    let bytes = self.hex()?;
                    self.assign(code, &bytes)?;
                }
                self.delimiter(b']')?;
            } else {
                let mut bytes = self.hex()?;
                let last = *range.end();
                for code in range {
                    self.assign(code, &bytes)?;
                    if code != last {
                        increment(&mut bytes)?;
                    }
                }
            }
        }
        self.expect(b"endbfrange")
    }

    fn metadata(&mut self) -> Result<(), ToUnicodeError> {
        let key = self.name()?;
        let flag = match key {
            b"CIDSystemInfo" => 1,
            b"CMapName" => 2,
            b"CMapType" => 4,
            b"CMapVersion" => 8,
            b"WMode" => 16,
            _ => return Err(ToUnicodeError::UnsupportedOperator),
        };
        if self.metadata & flag != 0 {
            return Err(ToUnicodeError::Syntax);
        }
        let (value, rest, _) =
            read_content_operand(self.input).map_err(|_| ToUnicodeError::Syntax)?;
        self.input = rest;
        let valid = match key {
            b"CIDSystemInfo" => matches!(value, PdfValue::Dictionary(_)),
            b"CMapName" => matches!(value, PdfValue::Name(_)),
            b"CMapType" => matches!(value, PdfValue::Integer(2)),
            b"CMapVersion" => matches!(value, PdfValue::Integer(_) | PdfValue::Real(_)),
            b"WMode" => matches!(value, PdfValue::Integer(0)),
            _ => false,
        };
        if !valid {
            return Err(ToUnicodeError::Syntax);
        }
        self.metadata |= flag;
        self.expect(b"def")
    }

    fn parse(mut self) -> Result<SimpleToUnicode, ToUnicodeError> {
        // Recognize (but never execute) the conventional CMap resource
        // wrapper. A bare begincmap/endcmap body is also supported.
        let wrapped = self.peek() == Some(b'/');
        if wrapped {
            self.expect_name(b"CIDInit")?;
            self.expect_name(b"ProcSet")?;
            self.expect(b"findresource")?;
            self.expect(b"begin")?;
            Self::count(self.word()?)?;
            self.expect(b"dict")?;
            self.expect(b"begin")?;
        }
        self.expect(b"begincmap")?;
        loop {
            if self.peek() == Some(b'/') {
                self.metadata()?;
                continue;
            }
            let word = self.word()?;
            if word == b"endcmap" {
                break;
            }
            let count = Self::count(word)?;
            match self.word()? {
                b"begincodespacerange" => self.codespaces(count)?,
                b"beginbfchar" => self.bfchars(count)?,
                b"beginbfrange" => self.bfranges(count)?,
                _ => return Err(ToUnicodeError::UnsupportedOperator),
            }
        }
        if !self.codespace.iter().any(|present| *present) {
            return Err(ToUnicodeError::MissingCodeSpace);
        }
        if wrapped {
            self.expect(b"CMapName")?;
            self.expect(b"currentdict")?;
            self.expect_name(b"CMap")?;
            self.expect(b"defineresource")?;
            self.expect(b"pop")?;
            self.expect(b"end")?;
            self.expect(b"end")?;
        }
        if self.peek().is_some() {
            return Err(ToUnicodeError::Syntax);
        }
        Ok(self.map)
    }
}

/// Parse decoded bytes of a restricted single-byte ToUnicode CMap.
/// Supports explicit codespaces, bfchar and both bfrange forms. Unicode
/// destinations are UTF-16BE (including valid surrogate pairs).
/// No PostScript execution, usecmap, external resources, multibyte codes
/// or automatic font fallback. PDF stream resolution is a separate layer.
///
/// # Errors
/// Rejects malformed grammar, unsupported operators, resource limits,
/// overlapping codespaces, duplicate mappings and invalid UTF-16.
pub fn parse_simple_to_unicode(bytes: &[u8]) -> Result<SimpleToUnicode, ToUnicodeError> {
    if bytes.len() > MAX_SIMPLE_CMAP_BYTES {
        return Err(ToUnicodeError::InputLimit);
    }
    Parser::new(bytes).parse()
}
