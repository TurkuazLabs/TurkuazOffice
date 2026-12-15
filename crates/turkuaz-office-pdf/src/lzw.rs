// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/lzw.rs
// Amac: PDF LZW kodlarini sinirli tablo ile cozumler
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: MSB-first 9-12 bit codes, clear/EOD and EarlyChange
// Bagimli Oldugu Katman: Service -> ContentFilter

use crate::content_filter::ContentFilterError;

const CLEAR: u16 = 256;
const END: u16 = 257;
const FIRST: u16 = 258;
const TABLE_SIZE: usize = 4096;
const INITIAL_WIDTH: u8 = 9;
const MAX_WIDTH: u8 = 12;

struct Bits<'a> {
    input: &'a [u8],
    offset: usize,
    pending: u32,
    count: u8,
}

impl Bits<'_> {
    fn read(&mut self, width: u8) -> Option<u16> {
        while self.count < width {
            let byte = *self.input.get(self.offset)?;
            self.offset += 1;
            self.pending = (self.pending << 8) | u32::from(byte);
            self.count += 8;
        }
        self.count -= width;
        let value = (self.pending >> self.count) & ((1u32 << width) - 1);
        self.pending &= (1u32 << self.count) - 1;
        u16::try_from(value).ok()
    }

    fn finish(&self) -> Result<(), ContentFilterError> {
        if self.offset != self.input.len() || self.pending != 0 {
            return Err(ContentFilterError::TrailingData);
        }
        Ok(())
    }
}

struct Table {
    prefix: [u16; TABLE_SIZE],
    suffix: [u8; TABLE_SIZE],
    next: u16,
    width: u8,
}

impl Table {
    fn new() -> Self {
        Self {
            prefix: [0; TABLE_SIZE],
            suffix: [0; TABLE_SIZE],
            next: FIRST,
            width: INITIAL_WIDTH,
        }
    }

    fn reset(&mut self) {
        self.next = FIRST;
        self.width = INITIAL_WIDTH;
    }

    fn add(&mut self, previous: u16, first: u8, early_change: u16) {
        if usize::from(self.next) == TABLE_SIZE {
            return;
        }
        let index = usize::from(self.next);
        self.prefix[index] = previous;
        self.suffix[index] = first;
        self.next += 1;
        if self.width < MAX_WIDTH && self.next + early_change == (1u16 << self.width) {
            self.width += 1;
        }
    }

    // Expand only entries allocated after the most recent clear. Prefixes
    // must be strictly older than the current entry, so no cycles are possible.
    fn expand(
        &self,
        mut code: u16,
        scratch: &mut [u8; TABLE_SIZE],
    ) -> Result<(usize, u8), ContentFilterError> {
        let mut start = scratch.len();
        while code >= FIRST {
            if code >= self.next || start == 0 {
                return Err(ContentFilterError::InvalidData);
            }
            let index = usize::from(code);
            let prefix = self.prefix[index];
            if prefix >= code {
                return Err(ContentFilterError::InvalidData);
            }
            start -= 1;
            scratch[start] = self.suffix[index];
            code = prefix;
        }
        let first = u8::try_from(code).map_err(|_| ContentFilterError::InvalidData)?;
        if start == 0 {
            return Err(ContentFilterError::InvalidData);
        }
        start -= 1;
        scratch[start] = first;
        Ok((start, first))
    }
}

// @dev-id TO-PDF-LZW-001
// The dictionary and expansion scratch have fixed size. Every expanded
// byte is passed through the caller's output/work budget before continuing.
// Clear and EOD are strict, with zero-only final byte padding.
pub(crate) fn decode_lzw(
    input: &[u8],
    early_change: u16,
    mut append: impl FnMut(&[u8]) -> Result<(), ContentFilterError>,
) -> Result<(), ContentFilterError> {
    let mut bits = Bits {
        input,
        offset: 0,
        pending: 0,
        count: 0,
    };
    let mut table = Table::new();
    let mut scratch = [0u8; TABLE_SIZE];
    if bits.read(INITIAL_WIDTH) != Some(CLEAR) {
        return Err(ContentFilterError::InvalidData);
    }
    let mut previous = None;
    loop {
        let code = bits
            .read(table.width)
            .ok_or(ContentFilterError::MissingEndMarker)?;
        match code {
            CLEAR => {
                table.reset();
                previous = None;
            }
            END => return bits.finish(),
            _ => {
                let special = code == table.next && usize::from(code) < TABLE_SIZE;
                let source = if special {
                    previous.ok_or(ContentFilterError::InvalidData)?
                } else {
                    code
                };
                let (start, first) = table.expand(source, &mut scratch)?;
                append(&scratch[start..])?;
                if special {
                    append(&[first])?;
                }
                if let Some(previous) = previous {
                    table.add(previous, first, early_change);
                }
                previous = Some(code);
            }
        }
    }
}
