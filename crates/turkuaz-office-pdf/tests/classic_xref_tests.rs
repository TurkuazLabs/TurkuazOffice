// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_xref_tests.rs
// Amac: Final klasik xref section icin public API ve negatif testler
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Fixed width, sparse IDs, offsets, limits ve unsupported format
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicXrefEntryKind, ClassicXrefError, MAX_CLASSIC_XREF_ENTRIES, read_classic_xref,
    read_pdf_envelope,
};

const BODY: &str = "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 0 /Kids [] >>\nendobj\n";

fn fixture(section: &str) -> Vec<u8> {
    format!("{BODY}{section}\nstartxref\n{}\n%%EOF\n", BODY.len()).into_bytes()
}

fn section_result(
    section: &str,
) -> Result<turkuaz_office_pdf::ClassicXrefTable, ClassicXrefError> {
    let bytes = fixture(section);
    read_classic_xref(&read_pdf_envelope(bytes.as_slice()).unwrap())
}

#[test]
fn reads_classic_table_with_real_object_offsets() {
    let second_offset = BODY.find("2 0 obj").unwrap();
    let section = format!(
        "xref\n0 3\n0000000000 65535 f \n0000000009 00000 n \n{second_offset:010} 00000 n \ntrailer\n<< /Size 3 /Root 1 0 R >>"
    );
    let table = section_result(&section).unwrap();
    assert_eq!(table.entries().len(), 3);
    assert_eq!(
        table.entries()[0].kind,
        ClassicXrefEntryKind::Free {
            next_free_object: 0,
        }
    );
    assert_eq!(table.entries()[0].generation, 65_535);
    assert_eq!(
        table.entries()[1].kind,
        ClassicXrefEntryKind::InUse { byte_offset: 9 }
    );
    assert_eq!(
        table.entries()[2].kind,
        ClassicXrefEntryKind::InUse {
            byte_offset: second_offset,
        }
    );
    assert_eq!(
        table.trailer_offset(),
        BODY.len() + section.find("trailer").unwrap()
    );
}

#[test]
fn accepts_fixed_width_records_with_supported_line_endings() {
    for (eol, padding) in [("\r\n", ""), ("\n", " "), ("\r", " ")] {
        let section = format!(
            "xref{eol}0 1{eol}0000000000 65535 f{padding}{eol}trailer{eol}<< /Size 1 >>"
        );
        assert_eq!(section_result(&section).unwrap().entries().len(), 1);
    }
}

#[test]
fn sparse_subsections_are_sorted_without_dense_allocation() {
    let table = section_result(
        "xref\n4294967295 1\n0000000009 00000 n \n0 1\n0000000000 65535 f \ntrailer<< /Size 4294967296 >>",
    )
    .unwrap();
    assert_eq!(table.entries().len(), 2);
    assert_eq!(table.entries()[0].object_number, 0);
    assert_eq!(table.entries()[1].object_number, u32::MAX);
}

#[test]
fn rejects_unsupported_xref_stream_before_interpreting_objects() {
    assert_eq!(
        section_result("9 0 obj\n<< /Type /XRef >>\nstream\nendstream\nendobj"),
        Err(ClassicXrefError::UnsupportedCrossReference)
    );
}

#[test]
fn rejects_bad_subsection_counts_and_overflow() {
    for header in ["0 0", "0 -1", "0  1", "4294967296 1", "4294967295 2"] {
        assert_eq!(
            section_result(&format!("xref\n{header}\ntrailer<<>>")),
            Err(ClassicXrefError::InvalidSubsection)
        );
    }
}

#[test]
fn rejects_entry_budget_before_reading_records() {
    assert_eq!(
        section_result(&format!(
            "xref\n0 {}\ntrailer<<>>",
            MAX_CLASSIC_XREF_ENTRIES + 1
        )),
        Err(ClassicXrefError::EntryLimitExceeded)
    );
}

#[test]
fn rejects_invalid_record_width_flags_and_generation() {
    for record in [
        "0000000000 65535 f\n",
        "0000000000 65536 f \n",
        "0000000000 65535 x \n",
        "000000000a 65535 f \n",
        "0000000000\t65535 f \n",
    ] {
        assert_eq!(
            section_result(&format!("xref\n0 1\n{record}trailer<<>>")),
            Err(ClassicXrefError::InvalidEntry)
        );
    }
}

#[test]
fn rejects_out_of_body_and_reserved_object_offsets() {
    for offset in [0, 8, BODY.len(), BODY.len() + 1] {
        assert_eq!(
            section_result(&format!(
                "xref\n1 1\n{offset:010} 00000 n \ntrailer<<>>"
            )),
            Err(ClassicXrefError::InvalidObjectOffset)
        );
    }
    assert_eq!(
        section_result("xref\n0 1\n0000000009 00000 n \ntrailer<<>>"),
        Err(ClassicXrefError::InvalidObjectOffset)
    );
}

#[test]
fn rejects_overlapping_subsections() {
    assert_eq!(
        section_result(
            "xref\n1 1\n0000000009 00000 n \n1 1\n0000000009 00001 n \ntrailer<<>>"
        ),
        Err(ClassicXrefError::DuplicateObject)
    );
}

#[test]
fn rejects_missing_or_fake_trailer_prefix() {
    for trailer in ["trailer", "trailers<<>>", "trailer[1]", "trailer <"] {
        assert_eq!(
            section_result(&format!(
                "xref\n0 1\n0000000000 65535 f \n{trailer}"
            )),
            Err(ClassicXrefError::InvalidTrailerPrefix)
        );
    }
}
