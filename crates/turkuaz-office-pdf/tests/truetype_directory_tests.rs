// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/truetype_directory_tests.rs
// Amac: TrueType tablo dizini ve checksum sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic sfnt directories; no licensed font fixture
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{TrueTypeError, parse_truetype_directory};

fn fixture() -> Vec<u8> {
    let mut font = vec![0; 72];
    font[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    font[4..6].copy_from_slice(&3u16.to_be_bytes());
    // Directory ends at 60. Physical table order need not match tag order.
    record(&mut font, 0, *b"cmap", 0x0102_0300, 68, 3);
    record(&mut font, 1, *b"glyf", 0, 72, 0);
    record(&mut font, 2, *b"maxp", 0x0001_0000, 60, 4);
    font[60..64].copy_from_slice(&[0, 1, 0, 0]);
    font[68..71].copy_from_slice(&[1, 2, 3]);
    font
}

fn record(font: &mut [u8], index: usize, tag: [u8; 4], sum: u32, offset: u32, length: u32) {
    let start = 12 + index * 16;
    font[start..start + 4].copy_from_slice(&tag);
    font[start + 4..start + 8].copy_from_slice(&sum.to_be_bytes());
    font[start + 8..start + 12].copy_from_slice(&offset.to_be_bytes());
    font[start + 12..start + 16].copy_from_slice(&length.to_be_bytes());
}

#[test]
fn directory_borrows_exact_table_slices_and_ignores_search_hints() {
    let mut font = fixture();
    font[6..12].fill(255);
    let dir = parse_truetype_directory(&font).unwrap();
    assert_eq!(dir.tables().len(), 3);
    assert_eq!(dir.table(*b"cmap"), Some([1, 2, 3].as_slice()));
    assert_eq!(dir.table(*b"glyf"), Some([].as_slice()));
    assert_eq!(dir.table(*b"head"), None);
    assert_eq!(dir.tables()[0].offset, 68);
    assert_eq!(dir.verify_table_checksums(), Ok(()));
}

#[test]
fn rejects_truncated_headers_and_directories() {
    let font = fixture();
    assert_eq!(
        parse_truetype_directory(&font[..11]),
        Err(TrueTypeError::TruncatedHeader)
    );
    assert_eq!(
        parse_truetype_directory(&font[..59]),
        Err(TrueTypeError::TruncatedDirectory)
    );
}

#[test]
fn rejects_unsupported_containers_and_excessive_counts() {
    for version in [*b"OTTO", *b"ttcf", *b"wOFF", *b"wOF2"] {
        let mut font = fixture();
        font[..4].copy_from_slice(&version);
        assert_eq!(
            parse_truetype_directory(&font),
            Err(TrueTypeError::UnsupportedVersion)
        );
    }
    for count in [0u16, 257] {
        let mut font = fixture();
        font[4..6].copy_from_slice(&count.to_be_bytes());
        assert_eq!(
            parse_truetype_directory(&font),
            Err(TrueTypeError::InvalidTableCount)
        );
    }
}

#[test]
fn rejects_invalid_duplicate_and_unsorted_tags() {
    for (tag, error) in [
        (*b"cm p", TrueTypeError::InvalidTag),
        (*b"cmap", TrueTypeError::DuplicateTag),
        (*b"aaaa", TrueTypeError::UnsortedTags),
    ] {
        let mut font = fixture();
        record(&mut font, 1, tag, 0, 72, 0);
        assert_eq!(parse_truetype_directory(&font), Err(error));
    }
}

#[test]
fn rejects_directory_aliases_unaligned_and_out_of_bounds_offsets() {
    for offset in [12, 61, 76, u32::MAX] {
        let mut font = fixture();
        record(&mut font, 0, *b"cmap", 0, offset, 3);
        assert_eq!(
            parse_truetype_directory(&font),
            Err(TrueTypeError::InvalidTableOffset(*b"cmap"))
        );
    }
    let mut font = fixture();
    record(&mut font, 0, *b"cmap", 0, 68, u32::MAX);
    assert_eq!(
        parse_truetype_directory(&font),
        Err(TrueTypeError::InvalidTableLength(*b"cmap"))
    );
}

#[test]
fn rejects_overlap_even_when_tags_are_sorted() {
    let mut font = fixture();
    record(&mut font, 0, *b"cmap", 0, 60, 8);
    assert_eq!(
        parse_truetype_directory(&font),
        Err(TrueTypeError::OverlappingTables)
    );
}

#[test]
fn checksums_exclude_head_adjustment_and_pad_partial_words_with_zero() {
    let mut font = vec![0; 44];
    font[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    font[4..6].copy_from_slice(&1u16.to_be_bytes());
    record(&mut font, 0, *b"head", 0x0102_0300, 28, 15);
    font[36..40].copy_from_slice(&0xdead_beefu32.to_be_bytes());
    font[40..43].copy_from_slice(&[1, 2, 3]);
    assert_eq!(
        parse_truetype_directory(&font)
            .unwrap()
            .verify_table_checksums(),
        Ok(())
    );
    font[42] = 4;
    assert_eq!(
        parse_truetype_directory(&font)
            .unwrap()
            .verify_table_checksums(),
        Err(TrueTypeError::ChecksumMismatch(*b"head"))
    );
    record(&mut font, 0, *b"head", 0, 28, 8);
    assert_eq!(
        parse_truetype_directory(&font)
            .unwrap()
            .verify_table_checksums(),
        Err(TrueTypeError::InvalidHead)
    );
}

#[test]
fn rejects_input_beyond_font_budget() {
    let font = vec![0; 16 * 1024 * 1024 + 1];
    assert_eq!(
        parse_truetype_directory(&font),
        Err(TrueTypeError::InputLimit)
    );
}
