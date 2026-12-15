// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/cmap_tests.rs
// Amac: Basit ToUnicode CMap gramerini ve guvenlik sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: CMap wrapper, ranges, UTF-16BE and malformed input
// Bagimli Oldugu Katman: Test -> Service

use turkuaz_office_pdf::{ToUnicodeError, parse_simple_to_unicode};

const SPACE: &str = "1 begincodespacerange <00> <FF> endcodespacerange";

fn body(mappings: &str) -> String {
    format!("begincmap {SPACE} {mappings} endcmap")
}

#[test]
fn cmap_reads_conventional_wrapper_and_turkish_bfchar() {
    let input = br#"
% CMap resource
/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Test-UCS def
/CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
6 beginbfchar
<41> <011E> <42> <011f> <43> <0130>
<44> <0131> <45> <015E> <46> <015F>
endbfchar
endcmap
CMapName currentdict /CMap defineresource pop
end end
"#;
    let map = parse_simple_to_unicode(input).unwrap();
    for (code, expected) in [
        (65, "Ğ"),
        (66, "ğ"),
        (67, "İ"),
        (68, "ı"),
        (69, "Ş"),
        (70, "ş"),
    ] {
        assert_eq!(map.unicode(code), Some(expected));
    }
    assert_eq!(map.unicode(0), None);
}

#[test]
fn cmap_decodes_utf16_surrogates_and_multi_scalar_destinations() {
    let input = body("3 beginbfchar <01> <D83D DE00> <02> <00660069> <03> <00410301> endbfchar");
    let map = parse_simple_to_unicode(input.as_bytes()).unwrap();
    assert_eq!(map.unicode(1), Some("\u{1f600}"));
    assert_eq!(map.unicode(2), Some("fi"));
    assert_eq!(map.unicode(3), Some("A\u{0301}"));
}

#[test]
fn cmap_reads_scalar_and_array_ranges_with_exact_endpoints() {
    let input =
        body("2 beginbfrange <10> <12> <0041> <FD> <FF> [<0130> <0131> <00660069>] endbfrange");
    let map = parse_simple_to_unicode(input.as_bytes()).unwrap();
    assert_eq!(map.unicode(0x10), Some("A"));
    assert_eq!(map.unicode(0x12), Some("C"));
    assert_eq!(map.unicode(0xfd), Some("İ"));
    assert_eq!(map.unicode(0xff), Some("fi"));
}

#[test]
fn cmap_rejects_malformed_utf16_and_odd_hex() {
    for (hex, expected) in [
        ("<D800>", ToUnicodeError::InvalidUtf16),
        ("<DC00>", ToUnicodeError::InvalidUtf16),
        ("<004100>", ToUnicodeError::InvalidUtf16),
        ("<004>", ToUnicodeError::Syntax),
        ("<>", ToUnicodeError::Syntax),
    ] {
        let input = body(&format!("1 beginbfchar <01> {hex} endbfchar"));
        assert_eq!(parse_simple_to_unicode(input.as_bytes()), Err(expected));
    }
}

#[test]
fn cmap_rejects_codespace_conflicts_duplicate_mappings_and_multibyte_codes() {
    for (input, expected) in [
        (
            "begincmap 2 begincodespacerange <00> <10> <10> <20> endcodespacerange endcmap",
            ToUnicodeError::OverlappingCodeSpace,
        ),
        (
            "begincmap 1 begincodespacerange <10> <20> endcodespacerange 1 beginbfchar <01> <0041> endbfchar endcmap",
            ToUnicodeError::CodeOutsideSpace,
        ),
        (
            "begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange endcmap",
            ToUnicodeError::UnsupportedCodeWidth,
        ),
        (
            "begincmap 1 begincodespacerange <FF> <00> endcodespacerange endcmap",
            ToUnicodeError::InvalidCodeRange,
        ),
        ("begincmap endcmap", ToUnicodeError::MissingCodeSpace),
    ] {
        assert_eq!(parse_simple_to_unicode(input.as_bytes()), Err(expected));
    }
    let input =
        body("1 beginbfchar <01> <0041> endbfchar 1 beginbfrange <01> <02> <0042> endbfrange");
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::DuplicateMapping)
    );
}

#[test]
fn cmap_rejects_wrong_counts_and_range_overflow() {
    for mappings in [
        "2 beginbfchar <01> <0041> endbfchar",
        "1 beginbfrange <01> <02> [<0041>] endbfrange",
        "1 beginbfrange <01> <01> [<0041> <0042>] endbfrange",
    ] {
        assert_eq!(
            parse_simple_to_unicode(body(mappings).as_bytes()),
            Err(ToUnicodeError::Syntax)
        );
    }
    let input = body("1 beginbfrange <01> <02> <FFFF> endbfrange");
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::RangeOverflow)
    );
}

#[test]
fn cmap_rejects_external_resource_operators_and_trailing_programs() {
    let input = body("/Identity-H usecmap");
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::UnsupportedOperator)
    );
    let input = format!("{} (unexpected) run", body(""));
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::Syntax)
    );
}

#[test]
fn cmap_enforces_input_block_and_destination_limits() {
    assert_eq!(
        parse_simple_to_unicode(&vec![b' '; 256 * 1024 + 1]),
        Err(ToUnicodeError::InputLimit)
    );
    let input = body("101 beginbfchar endbfchar");
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::BlockLimit)
    );
    let input = body(&format!(
        "1 beginbfchar <01> <{}> endbfchar",
        "0041".repeat(33)
    ));
    assert_eq!(
        parse_simple_to_unicode(input.as_bytes()),
        Err(ToUnicodeError::DestinationLimit)
    );
}
