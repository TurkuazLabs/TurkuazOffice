// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_trailer_tests.rs
// Amac: Strict klasik trailer ve direct value kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.1
// Aciklama: Typed values, resource budgets, root, duplicate keys ve policy
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicTrailer, ClassicTrailerError, DirectValueError, MAX_DIRECT_VALUE_DEPTH,
    MAX_DIRECT_VALUE_NODES, MAX_TRAILER_DICTIONARY_BYTES, PdfObjectReference, PdfValue,
    read_classic_trailer, read_pdf_envelope,
};

fn inspect(dictionary: &str) -> Result<ClassicTrailer, ClassicTrailerError> {
    let body = "%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n";
    let bytes = format!(
        "{body}xref\n0 2\n0000000000 65535 f \n0000000009 00000 n \ntrailer\n{dictionary}\nstartxref\n{}\n%%EOF\n",
        body.len()
    );
    read_classic_trailer(&read_pdf_envelope(bytes.as_bytes()).unwrap())
}

#[test]
fn reads_nested_values_and_decodes_name_and_hex_escapes() {
    let trailer = inspect(
        "<< /Size 2 /R#6Fot 1 0 R /ID [<AB c> <00ff>] /Info << /Flags [true false null -3 +4 /Pa#67e] >> >>",
    )
    .unwrap();
    assert_eq!(trailer.size, 2);
    assert_eq!(
        trailer.root,
        PdfObjectReference {
            object_number: 1,
            generation: 0,
        }
    );
    assert_eq!(
        trailer.dictionary.get(b"ID".as_slice()),
        Some(&PdfValue::Array(vec![
            PdfValue::HexString(vec![0xab, 0xc0]),
            PdfValue::HexString(vec![0, 0xff]),
        ]))
    );
    let Some(PdfValue::Dictionary(info)) = trailer.dictionary.get(b"Info".as_slice()) else {
        panic!("missing Info");
    };
    assert_eq!(
        info.get(b"Flags".as_slice()),
        Some(&PdfValue::Array(vec![
            PdfValue::Boolean(true),
            PdfValue::Boolean(false),
            PdfValue::Null,
            PdfValue::Integer(-3),
            PdfValue::Integer(4),
            PdfValue::Name(b"Page".to_vec()),
        ]))
    );
}

#[test]
fn accepts_comments_and_exact_reference_boundary() {
    let trailer = inspect("<< /Size 2 % comment\n /Root 1 % comment\r\n0 R >>").unwrap();
    assert_eq!(trailer.root.object_number, 1);
    assert!(inspect("<< /Size 2 /Root 1 0 Rx >>").is_err());
}

#[test]
fn rejects_duplicate_keys_after_decoding() {
    assert_eq!(
        inspect("<< /Size 2 /Root 1 0 R /R#6Fot 1 0 R >>"),
        Err(ClassicTrailerError::Dictionary(
            DirectValueError::DuplicateKey
        ))
    );
}

#[test]
fn rejects_encryption_and_unsupported_revisions() {
    for key in ["/Encrypt", "/En#63rypt"] {
        assert_eq!(
            inspect(&format!("<< /Size 2 /Root 1 0 R {key} 1 0 R >>")),
            Err(ClassicTrailerError::Encrypted)
        );
    }
    for key in ["/Prev", "/Pr#65v", "/XRefStm"] {
        assert_eq!(
            inspect(&format!("<< /Size 2 /Root 1 0 R {key} 9 >>")),
            Err(ClassicTrailerError::UnsupportedRevision)
        );
    }
}

#[test]
fn validates_required_size_and_root_against_xref() {
    for size in ["1", "3", "-1", "1 0 R"] {
        assert_eq!(
            inspect(&format!("<< /Size {size} /Root 1 0 R >>")),
            Err(ClassicTrailerError::InvalidSize)
        );
    }
    for root in ["1", "1 1 R", "2 0 R", "null"] {
        assert_eq!(
            inspect(&format!("<< /Size 2 /Root {root} >>")),
            Err(ClassicTrailerError::InvalidRoot)
        );
    }
    assert_eq!(
        inspect("<< /Size 2 >>"),
        Err(ClassicTrailerError::InvalidRoot)
    );
}

#[test]
fn rejects_unsupported_and_malformed_values() {
    for value in [
        "(literal)",
        "1e3",
        "1.2.3",
        ".",
        "-.",
        "NaN",
        "<GG>",
        "/Bad#X0",
        "[1 2",
        "<< /A 1",
        "1 0 Rx",
    ] {
        assert!(inspect(&format!("<< /Size 2 /Root 1 0 R /Extra {value} >>")).is_err());
    }
    assert_eq!(
        inspect("<< /Size 2 /Root 1 0 R >> extra"),
        Err(ClassicTrailerError::Dictionary(
            DirectValueError::TrailingData
        ))
    );
}

#[test]
fn enforces_depth_and_node_budgets() {
    let brackets = MAX_DIRECT_VALUE_DEPTH + 2;
    let nested = format!("{}null{}", "[".repeat(brackets), "]".repeat(brackets));
    assert_eq!(
        inspect(&format!("<< /Size 2 /Root 1 0 R /Extra {nested} >>")),
        Err(ClassicTrailerError::Dictionary(
            DirectValueError::DepthLimit
        ))
    );
    let items = "null ".repeat(MAX_DIRECT_VALUE_NODES);
    assert_eq!(
        inspect(&format!("<< /Size 2 /Root 1 0 R /Extra [{items}] >>")),
        Err(ClassicTrailerError::Dictionary(DirectValueError::NodeLimit))
    );
}

#[test]
fn enforces_trailer_byte_budget_before_parsing() {
    let large = "A".repeat(MAX_TRAILER_DICTIONARY_BYTES);
    assert_eq!(
        inspect(&format!("<< /Size 2 /Root 1 0 R /Extra /{large} >>")),
        Err(ClassicTrailerError::ByteLimit)
    );
}

#[test]
fn reads_decimal_tokens_without_rounding_or_reference_coercion() {
    let trailer = inspect("<< /Size 2 /Root 1 0 R /Extra [1.5 -.25 +2. 0.0] >>").unwrap();
    assert_eq!(
        trailer.dictionary.get(b"Extra".as_slice()),
        Some(&PdfValue::Array(
            ["1.5", "-.25", "+2.", "0.0"]
                .into_iter()
                .map(|value| PdfValue::Real(value.to_owned()))
                .collect()
        ))
    );
    assert!(inspect("<< /Size 2.0 /Root 1 0 R >>").is_err());
    assert!(inspect("<< /Size 2 /Root 1.0 0 R >>").is_err());
    let too_long = format!("0.{}", "1".repeat(64));
    assert!(inspect(&format!("<< /Size 2 /Root 1 0 R /Extra {too_long} >>")).is_err());
}
