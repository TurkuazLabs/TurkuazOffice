// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/envelope_tests.rs
// Amac: PDF ingress ve negatif test kontratini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Byte cap, IO, version, trailer, overflow ve opaque body
// Bagimli Oldugu Katman: Service -> Model

use std::io::{self, Cursor, Read};

use turkuaz_office_pdf::{MAX_PDF_INPUT_BYTES, PdfHeaderVersion, PdfInputError, read_pdf_envelope};

fn fixture(version: &str, eol: &str) -> Vec<u8> {
    let mut result = format!("%PDF-{version}{eol}1 0 obj{eol}<<>>{eol}endobj{eol}");
    let offset = result.len();
    result.push_str(&format!("xref{eol}startxref{eol}{offset}{eol}%%EOF{eol}"));
    result.into_bytes()
}

#[test]
fn reads_strict_envelope_without_modifying_bytes() {
    for eol in ["\n", "\r", "\r\n"] {
        let bytes = fixture("1.7", eol);
        let envelope = read_pdf_envelope(bytes.as_slice()).unwrap();
        assert_eq!(envelope.bytes(), bytes);
        assert_eq!(envelope.header_version(), PdfHeaderVersion::V1(7));
        assert!(envelope.bytes()[envelope.start_xref()..].starts_with(b"xref"));
    }
}

#[test]
fn accepts_supported_header_versions() {
    for minor in 0..=7 {
        let bytes = fixture(&format!("1.{minor}"), "\n");
        assert_eq!(
            read_pdf_envelope(bytes.as_slice())
                .unwrap()
                .header_version(),
            PdfHeaderVersion::V1(minor)
        );
    }
    let bytes = fixture("2.0", "\n");
    assert_eq!(
        read_pdf_envelope(bytes.as_slice())
            .unwrap()
            .header_version(),
        PdfHeaderVersion::V2_0
    );
}

#[test]
fn rejects_invalid_header_and_unsupported_version() {
    assert_eq!(
        read_pdf_envelope(b"not a PDF".as_slice()),
        Err(PdfInputError::InvalidHeader)
    );
    assert_eq!(
        read_pdf_envelope(fixture("3.0", "\n").as_slice()),
        Err(PdfInputError::UnsupportedVersion)
    );
}

#[test]
fn rejects_truncation_and_appended_non_whitespace() {
    let mut bytes = fixture("1.7", "\n");
    bytes.truncate(bytes.len() - 3);
    assert_eq!(
        read_pdf_envelope(bytes.as_slice()),
        Err(PdfInputError::InvalidTrailer)
    );
    let mut bytes = fixture("1.7", "\n");
    bytes.extend_from_slice(b"unexpected");
    assert_eq!(
        read_pdf_envelope(bytes.as_slice()),
        Err(PdfInputError::InvalidTrailer)
    );
}

#[test]
fn rejects_bad_offset_without_integer_overflow() {
    for offset in ["-1", "0", "99999999999999999999999999999", "123x", "1000"] {
        let bytes = format!("%PDF-1.7\nxref\nstartxref\n{offset}\n%%EOF\n");
        assert_eq!(
            read_pdf_envelope(bytes.as_bytes()),
            Err(PdfInputError::InvalidXrefOffset)
        );
    }
}

#[test]
fn accepts_opaque_cross_reference_stream_envelope_only() {
    let bytes = b"%PDF-2.0\n1 0 obj\n<< /Type /XRef >>\nendobj\nstartxref\n9\n%%EOF\n";
    let envelope = read_pdf_envelope(bytes.as_slice()).unwrap();
    assert_eq!(envelope.start_xref(), 9);
    // An envelope match is NOT a claim that this is a valid xref stream.
}

#[test]
fn read_limit_stops_unbounded_source() {
    let mut source = io::repeat(b'x');
    let mut counted = 0usize;
    struct Counted<'a, R> {
        source: R,
        count: &'a mut usize,
    }
    impl<R: Read> Read for Counted<'_, R> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let read = self.source.read(buffer)?;
            *self.count += read;
            Ok(read)
        }
    }
    assert_eq!(
        read_pdf_envelope(Counted {
            source: &mut source,
            count: &mut counted,
        }),
        Err(PdfInputError::InputTooLarge)
    );
    assert_eq!(counted, MAX_PDF_INPUT_BYTES + 1);
}

#[test]
fn propagates_io_error_without_partial_result() {
    let mut source = Cursor::new(b"%PDF-1.7\n").chain(FailingReader);
    assert_eq!(
        read_pdf_envelope(&mut source),
        Err(PdfInputError::Io(io::ErrorKind::PermissionDenied))
    );
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}
