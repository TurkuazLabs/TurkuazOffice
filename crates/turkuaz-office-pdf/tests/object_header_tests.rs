// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/object_header_tests.rs
// Amac: Klasik xref ve indirect object kimlik bagini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.1
// Aciklama: Realistic one-page fixture, exact identity, bounded negative tests
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicObjectHeader, ClassicObjectHeaderError, ClassicXrefError, MAX_OBJECT_HEADER_BYTES,
    read_classic_object_headers, read_pdf_envelope,
};

fn fixture(body: &str, records: &str) -> Vec<u8> {
    let prefix = format!("%PDF-1.7\n{body}");
    format!(
        "{prefix}xref\n{records}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        prefix.len()
    )
    .into_bytes()
}

fn inspect(
    body: &str,
    records: &str,
) -> Result<Vec<ClassicObjectHeader>, ClassicObjectHeaderError> {
    let bytes = fixture(body, records);
    let envelope = read_pdf_envelope(bytes.as_slice()).unwrap();
    read_classic_object_headers(&envelope)
}

#[test]
fn matches_catalog_pages_page_and_content_stream_headers() {
    let objects = [
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        "2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n",
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>\nendobj\n",
        "4 0 obj\n<< /Length 0 >>\nstream\nendstream\nendobj\n",
    ];
    let body = objects.concat();
    let mut records = String::from("0 5\n0000000000 65535 f \n");
    let mut offset = "%PDF-1.7\n".len();
    let mut expected = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        records.push_str(&format!("{offset:010} 00000 n \n"));
        expected.push(ClassicObjectHeader {
            object_number: u32::try_from(index + 1).unwrap(),
            generation: 0,
            byte_offset: offset,
            header_end: offset + "1 0 obj".len(),
        });
        offset += object.len();
    }
    assert_eq!(inspect(&body, &records).unwrap(), expected);
}

#[test]
fn accepts_pdf_whitespace_and_nonzero_generation() {
    let body = "5\t12\r\nobj<<>>\nendobj\n";
    let headers = inspect(body, "5 1\n0000000009 00012 n \n").unwrap();
    assert_eq!(
        headers,
        vec![ClassicObjectHeader {
            object_number: 5,
            generation: 12,
            byte_offset: 9,
            header_end: 9 + "5\t12\r\nobj".len(),
        }]
    );
}

#[test]
fn ignores_free_entries_without_resolving_offsets() {
    assert!(
        inspect("", "0 2\n0000000001 65535 f \n4294967295 00001 f \n")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn rejects_object_number_and_generation_mismatches() {
    for body in ["2 0 obj\n<<>>\nendobj\n", "1 1 obj\n<<>>\nendobj\n"] {
        assert_eq!(
            inspect(body, "1 1\n0000000009 00000 n \n"),
            Err(ClassicObjectHeaderError::IdentityMismatch { object_number: 1 })
        );
    }
}

#[test]
fn rejects_wrong_offset_and_non_keyword_prefix() {
    for body in [
        " 1 0 obj\n<<>>\nendobj\n",
        "1 0 object\n<<>>\nendobj\n",
        "1 0 obj9\n",
        "1 +0 obj\n",
        "1 65536 obj\n",
        "4294967296 0 obj\n",
        "1 0 obj",
        "1%comment\n0 obj\n",
    ] {
        assert_eq!(
            inspect(body, "1 1\n0000000009 00000 n \n"),
            Err(ClassicObjectHeaderError::InvalidHeader { object_number: 1 })
        );
    }
}

#[test]
fn rejects_header_prefix_beyond_budget() {
    let body = format!(
        "1{}0 obj\n<<>>\nendobj\n",
        " ".repeat(MAX_OBJECT_HEADER_BYTES)
    );
    assert_eq!(
        inspect(&body, "1 1\n0000000009 00000 n \n"),
        Err(ClassicObjectHeaderError::InvalidHeader { object_number: 1 })
    );
}

#[test]
fn rejects_two_object_ids_pointing_to_one_header() {
    assert_eq!(
        inspect(
            "1 0 obj\n<<>>\nendobj\n",
            "1 2\n0000000009 00000 n \n0000000009 00000 n \n"
        ),
        Err(ClassicObjectHeaderError::IdentityMismatch { object_number: 2 })
    );
}

#[test]
fn preserves_xref_errors_before_resolving_headers() {
    assert_eq!(
        inspect("1 0 obj\n<<>>\nendobj\n", "1 1\n9999999999 00000 n \n"),
        Err(ClassicObjectHeaderError::CrossReference(
            ClassicXrefError::InvalidObjectOffset
        ))
    );
}
