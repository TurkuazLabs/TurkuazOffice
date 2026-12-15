// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/src/truetype.rs
// Amac: TrueType sfnt tablo dizinini salt okunur ve sinirli olarak dogrular
// Modul - FileType: Service - Rust
// Version: 0.1.0
// Aciklama: Exact table slices, nonoverlap and optional table checksums
// Bagimli Oldugu Katman: Service -> Config

use crate::config::{MAX_TRUETYPE_BYTES, MAX_TRUETYPE_TABLES};

const TRUE_TYPE_VERSION: u32 = 0x0001_0000;
const HEADER_BYTES: usize = 12;
const RECORD_BYTES: usize = 16;
const HEAD_TAG: [u8; 4] = *b"head";
const HEAD_ADJUSTMENT_WORD: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrueTypeError {
    InputLimit,
    TruncatedHeader,
    UnsupportedVersion,
    InvalidTableCount,
    TruncatedDirectory,
    InvalidTag,
    DuplicateTag,
    UnsortedTags,
    InvalidTableOffset([u8; 4]),
    InvalidTableLength([u8; 4]),
    OverlappingTables,
    InvalidHead,
    ChecksumMismatch([u8; 4]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrueTypeTable {
    pub tag: [u8; 4],
    pub checksum: u32,
    pub offset: usize,
    pub length: usize,
}

/// Borrowed standalone sfnt directory; not yet a renderable font.
/// Required table semantics and glyph data are validated in later layers.
#[derive(Debug, PartialEq, Eq)]
pub struct TrueTypeDirectory<'a> {
    bytes: &'a [u8],
    tables: Vec<TrueTypeTable>,
}

impl<'a> TrueTypeDirectory<'a> {
    #[must_use]
    pub fn tables(&self) -> &[TrueTypeTable] {
        &self.tables
    }

    #[must_use]
    pub fn table(&self, tag: [u8; 4]) -> Option<&'a [u8]> {
        let index = self
            .tables
            .binary_search_by_key(&tag, |table| table.tag)
            .ok()?;
        let record = self.tables[index];
        self.bytes.get(record.offset..record.offset + record.length)
    }

    /// Verify every recorded table checksum, with the head adjustment
    /// field treated as zero. This is not cryptographic authenticity or
    /// a validation of glyph instructions or the whole-font adjustment.
    ///
    /// # Errors
    /// Returns a typed mismatch or a truncated head adjustment field.
    pub fn verify_table_checksums(&self) -> Result<(), TrueTypeError> {
        for table in &self.tables {
            let bytes = &self.bytes[table.offset..table.offset + table.length];
            if table.tag == HEAD_TAG && bytes.len() < 12 {
                return Err(TrueTypeError::InvalidHead);
            }
            let mut sum = 0u32;
            for (index, chunk) in bytes.chunks(4).enumerate() {
                if table.tag == HEAD_TAG && index == HEAD_ADJUSTMENT_WORD {
                    continue;
                }
                let mut word = [0u8; 4];
                word[..chunk.len()].copy_from_slice(chunk);
                sum = sum.wrapping_add(u32::from_be_bytes(word));
            }
            if sum != table.checksum {
                return Err(TrueTypeError::ChecksumMismatch(table.tag));
            }
        }
        Ok(())
    }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn valid_tag(tag: [u8; 4]) -> bool {
    // OpenType tags use printable ASCII with trailing space padding only.
    tag[0] != b' '
        && tag.iter().all(|byte| (0x20..=0x7e).contains(byte))
        && tag
            .iter()
            .skip_while(|&&byte| byte != b' ')
            .all(|&byte| byte == b' ')
}

// @dev-id TO-PDF-TTF-DIR-001
/// Parse a standalone TrueType sfnt (version 0x00010000) table directory.
/// The search accelerator fields are ignored; lookup uses the validated
/// sorted tags. Every table is bounded to the file and disjoint from
/// the directory and other nonempty tables. No font code is executed.
///
/// # Errors
/// Rejects unsupported containers, malformed directories, invalid tags,
/// duplicate or unordered records, unaligned/out-of-range offsets and
/// overlapping nonempty table regions.
pub fn parse_truetype_directory(bytes: &[u8]) -> Result<TrueTypeDirectory<'_>, TrueTypeError> {
    if bytes.len() > MAX_TRUETYPE_BYTES {
        return Err(TrueTypeError::InputLimit);
    }
    if bytes.len() < HEADER_BYTES {
        return Err(TrueTypeError::TruncatedHeader);
    }
    if word(bytes, 0) != TRUE_TYPE_VERSION {
        return Err(TrueTypeError::UnsupportedVersion);
    }
    let count = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    if count == 0 || count > MAX_TRUETYPE_TABLES {
        return Err(TrueTypeError::InvalidTableCount);
    }
    let end = HEADER_BYTES + count * RECORD_BYTES;
    let directory = bytes
        .get(HEADER_BYTES..end)
        .ok_or(TrueTypeError::TruncatedDirectory)?;
    let mut tables: Vec<TrueTypeTable> = Vec::with_capacity(count);
    let mut regions = Vec::with_capacity(count);
    for record in directory.as_chunks::<RECORD_BYTES>().0 {
        let tag = [record[0], record[1], record[2], record[3]];
        if !valid_tag(tag) {
            return Err(TrueTypeError::InvalidTag);
        }
        if let Some(previous) = tables.last() {
            match previous.tag.cmp(&tag) {
                std::cmp::Ordering::Equal => return Err(TrueTypeError::DuplicateTag),
                std::cmp::Ordering::Greater => return Err(TrueTypeError::UnsortedTags),
                std::cmp::Ordering::Less => {}
            }
        }
        let offset =
            usize::try_from(word(record, 8)).map_err(|_| TrueTypeError::InvalidTableOffset(tag))?;
        let length = usize::try_from(word(record, 12))
            .map_err(|_| TrueTypeError::InvalidTableLength(tag))?;
        if offset < end || offset > bytes.len() || !offset.is_multiple_of(4) {
            return Err(TrueTypeError::InvalidTableOffset(tag));
        }
        let table_end = offset
            .checked_add(length)
            .filter(|&value| value <= bytes.len())
            .ok_or(TrueTypeError::InvalidTableLength(tag))?;
        if length != 0 {
            regions.push((offset, table_end));
        }
        tables.push(TrueTypeTable {
            tag,
            checksum: word(record, 4),
            offset,
            length,
        });
    }
    regions.sort_unstable();
    if regions.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(TrueTypeError::OverlappingTables);
    }
    Ok(TrueTypeDirectory { bytes, tables })
}
