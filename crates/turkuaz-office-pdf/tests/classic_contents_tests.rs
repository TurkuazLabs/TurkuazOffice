// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_contents_tests.rs
// Amac: Ham sayfa akisi ve Length sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic classic xref fixtures and negative boundaries
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicContentError, ClassicPageContents, MAX_CONTENT_STREAM_BYTES, PdfEnvelope,
    PdfObjectReference, PdfValue, read_classic_page_contents, read_pdf_envelope,
};

fn fixture(contents: &str, objects: &[&[u8]]) -> PdfEnvelope {
    let mut body = b"%PDF-1.7\n".to_vec();
    let page = format!("<< /Type /Page /Parent 2 0 R {contents} >>\nendobj\n");
    let mut all = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".as_slice(),
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n".as_slice(),
        page.as_bytes(),
    ];
    all.extend_from_slice(objects);
    let size = all.len() + 1;
    let mut records = format!("0 {size}\n0000000000 65535 f \n");
    for (i, object) in all.into_iter().enumerate() {
        let offset = body.len();
        records.push_str(&format!("{offset:010} 00000 n \n"));
        body.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let offset = body.len();
    body.extend_from_slice(format!(
        "xref\n{records}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n"
    ).as_bytes());
    read_pdf_envelope(body.as_slice()).unwrap()
}

fn reference(object_number: u32) -> PdfObjectReference {
    PdfObjectReference { object_number, generation: 0 }
}

fn read(envelope: &PdfEnvelope) -> Result<ClassicPageContents<'_>, ClassicContentError> {
    read_classic_page_contents(envelope, 0)
}

#[test]
fn reads_binary_payload_without_searching_for_endstream() {
    let payload = b"q\x00endstream\xffQ";
    let mut stream = format!("<< /Length {} >>\nstream\n", payload.len()).into_bytes();
    stream.extend_from_slice(payload);
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    let result = read(&pdf).unwrap();
    assert_eq!(result.page, reference(3));
    assert_eq!(result.streams[0].bytes, payload);
}

#[test]
fn reads_indirect_length_and_preserves_filter_metadata() {
    let pdf = fixture("/Contents 4 0 R", &[
        b"<< /Length 5 0 R /Filter [/FlateDecode /ASCIIHexDecode] >>\nstream\r\nabc\r\nendstream\nendobj\n",
        b"3\nendobj\n",
    ]);
    let result = read(&pdf).unwrap();
    assert_eq!(result.streams[0].bytes, b"abc");
    assert!(matches!(
        result.streams[0].dictionary.get(b"Filter".as_slice()),
        Some(PdfValue::Array(_))
    ));
}

#[test]
fn preserves_contents_order_and_repeats() {
    let pdf = fixture("/Contents [5 0 R 4 0 R 5 0 R]", &[
        b"<< /Length 1 >>\nstream\na\nendstream\nendobj\n",
        b"<< /Length 1 >>\nstream\nb\nendstream\nendobj\n",
    ]);
    let result = read(&pdf).unwrap();
    let bytes: Vec<_> = result.streams.iter().map(|stream| stream.bytes).collect();
    assert_eq!(bytes, vec![b"b".as_slice(), b"a".as_slice(), b"b".as_slice()]);
}

#[test]
fn handles_empty_contents_and_bounds_page_index() {
    for contents in ["", "/Contents null", "/Contents []"] {
        let pdf = fixture(contents, &[]);
        assert!(read(&pdf).unwrap().streams.is_empty());
        assert_eq!(read_classic_page_contents(&pdf, 1), Err(ClassicContentError::PageOutOfRange));
    }
    let pdf = fixture("/Contents 4 0 R", &[b"<< /Length 0 >>\nstream\n\nendstream\nendobj\n"]);
    assert!(read(&pdf).unwrap().streams[0].bytes.is_empty());
}

#[test]
fn rejects_malformed_contents_and_missing_streams() {
    for contents in ["/Contents 4", "/Contents [4]", "/Contents /Bad"] {
        let pdf = fixture(contents, &[]);
        assert_eq!(read(&pdf), Err(ClassicContentError::InvalidContents(reference(3))));
    }
    let pdf = fixture("/Contents 9 0 R", &[]);
    assert!(matches!(read(&pdf), Err(ClassicContentError::Object(_))));
}

#[test]
fn rejects_invalid_lengths_and_wrong_generation() {
    for length in ["-1", "1.0", "null"] {
        let stream = format!("<< /Length {length} >>\nstream\na\nendstream\nendobj\n");
        let pdf = fixture("/Contents 4 0 R", &[stream.as_bytes()]);
        assert_eq!(read(&pdf), Err(ClassicContentError::InvalidLength(reference(4))));
    }
    let pdf = fixture("/Contents 4 0 R", &[
        b"<< /Length 5 1 R >>\nstream\na\nendstream\nendobj\n",
        b"1\nendobj\n",
    ]);
    assert!(matches!(read(&pdf), Err(ClassicContentError::Object(_))));
}

#[test]
fn rejects_mismatched_length_and_delimiters() {
    for stream in [
        b"<< /Length 0 >>\nstream\na\nendstream\nendobj\n".as_slice(),
        b"<< /Length 1 >>\nstream\ra\nendstream\nendobj\n".as_slice(),
        b"<< /Length 1 >>\nstream\na\nendstreamX\nendobj\n".as_slice(),
        b"<< /Length 1 >>\nstream\na\nendstream\nendobj\nextra\n".as_slice(),
    ] {
        let pdf = fixture("/Contents 4 0 R", &[stream]);
        assert_eq!(read(&pdf), Err(ClassicContentError::InvalidBoundary(reference(4))));
    }
    let pdf = fixture("/Contents 4 0 R", &[b"<< /Length 999 >>\nstream\na\nendstream\nendobj\n"]);
    assert_eq!(read(&pdf), Err(ClassicContentError::InvalidLength(reference(4))));
}

#[test]
fn rejects_external_streams_and_invalid_filters() {
    let pdf = fixture("/Contents 4 0 R", &[b"<< /Length 1 /F /External >>\nstream\na\nendstream\nendobj\n"]);
    assert_eq!(read(&pdf), Err(ClassicContentError::ExternalStream(reference(4))));
    let pdf = fixture("/Contents 4 0 R", &[b"<< /Length 1 /Filter [1] >>\nstream\na\nendstream\nendobj\n"]);
    assert_eq!(read(&pdf), Err(ClassicContentError::InvalidFilter(reference(4))));
}

#[test]
fn enforces_single_and_aggregate_raw_byte_budgets() {
    let stream = format!("<< /Length {} >>\nstream\n\nendstream\nendobj\n", MAX_CONTENT_STREAM_BYTES + 1);
    let pdf = fixture("/Contents 4 0 R", &[stream.as_bytes()]);
    assert_eq!(read(&pdf), Err(ClassicContentError::StreamByteLimit(reference(4))));
    let mut stream = format!("<< /Length {MAX_CONTENT_STREAM_BYTES} >>\nstream\n").into_bytes();
    stream.resize(stream.len() + MAX_CONTENT_STREAM_BYTES, b'q');
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    let pdf = fixture("/Contents [4 0 R 4 0 R 4 0 R]", &[&stream]);
    assert_eq!(read(&pdf), Err(ClassicContentError::PageByteLimit));
}

#[test]
fn bounds_repeated_zero_length_stream_metadata() {
    let name = "A".repeat(60 * 1024);
    let stream = format!("<< /Length 0 /Extra /{name} >>\nstream\n\nendstream\nendobj\n");
    let contents = format!("/Contents [{}]", "4 0 R ".repeat(40));
    let pdf = fixture(&contents, &[stream.as_bytes()]);
    assert_eq!(read(&pdf), Err(ClassicContentError::MetadataByteLimit));
}
