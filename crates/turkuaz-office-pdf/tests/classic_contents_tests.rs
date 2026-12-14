// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/classic_contents_tests.rs
// Amac: Ham sayfa akisi ve Length sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic classic xref fixtures and negative boundaries
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{
    ClassicContentError, ClassicDecodeError, ClassicPageContents, ContentFilterError,
    MAX_CONTENT_STREAM_BYTES, PdfEnvelope, PdfObjectReference, PdfValue,
    decode_classic_page_contents, read_classic_page_contents, read_pdf_envelope,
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
    body.extend_from_slice(
        format!(
            "xref\n{records}trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n"
        )
        .as_bytes(),
    );
    read_pdf_envelope(body.as_slice()).unwrap()
}

fn reference(object_number: u32) -> PdfObjectReference {
    PdfObjectReference {
        object_number,
        generation: 0,
    }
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
    let pdf = fixture(
        "/Contents [5 0 R 4 0 R 5 0 R]",
        &[
            b"<< /Length 1 >>\nstream\na\nendstream\nendobj\n",
            b"<< /Length 1 >>\nstream\nb\nendstream\nendobj\n",
        ],
    );
    let result = read(&pdf).unwrap();
    let bytes: Vec<_> = result.streams.iter().map(|stream| stream.bytes).collect();
    assert_eq!(
        bytes,
        vec![b"b".as_slice(), b"a".as_slice(), b"b".as_slice()]
    );
}

#[test]
fn handles_empty_contents_and_bounds_page_index() {
    for contents in ["", "/Contents null", "/Contents []"] {
        let pdf = fixture(contents, &[]);
        assert!(read(&pdf).unwrap().streams.is_empty());
        assert_eq!(
            read_classic_page_contents(&pdf, 1),
            Err(ClassicContentError::PageOutOfRange)
        );
    }
    let pdf = fixture(
        "/Contents 4 0 R",
        &[b"<< /Length 0 >>\nstream\n\nendstream\nendobj\n"],
    );
    assert!(read(&pdf).unwrap().streams[0].bytes.is_empty());
}

#[test]
fn rejects_malformed_contents_and_missing_streams() {
    for contents in ["/Contents 4", "/Contents [4]", "/Contents /Bad"] {
        let pdf = fixture(contents, &[]);
        assert_eq!(
            read(&pdf),
            Err(ClassicContentError::InvalidContents(reference(3)))
        );
    }
    let pdf = fixture("/Contents 9 0 R", &[]);
    assert!(matches!(read(&pdf), Err(ClassicContentError::Object(_))));
}

#[test]
fn rejects_invalid_lengths_and_wrong_generation() {
    for length in ["-1", "1.0", "null"] {
        let stream = format!("<< /Length {length} >>\nstream\na\nendstream\nendobj\n");
        let pdf = fixture("/Contents 4 0 R", &[stream.as_bytes()]);
        assert_eq!(
            read(&pdf),
            Err(ClassicContentError::InvalidLength(reference(4)))
        );
    }
    let pdf = fixture(
        "/Contents 4 0 R",
        &[
            b"<< /Length 5 1 R >>\nstream\na\nendstream\nendobj\n",
            b"1\nendobj\n",
        ],
    );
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
        assert_eq!(
            read(&pdf),
            Err(ClassicContentError::InvalidBoundary(reference(4)))
        );
    }
    let pdf = fixture(
        "/Contents 4 0 R",
        &[b"<< /Length 999 >>\nstream\na\nendstream\nendobj\n"],
    );
    assert_eq!(
        read(&pdf),
        Err(ClassicContentError::InvalidLength(reference(4)))
    );
}

#[test]
fn rejects_external_streams_and_invalid_filters() {
    let pdf = fixture(
        "/Contents 4 0 R",
        &[b"<< /Length 1 /F /External >>\nstream\na\nendstream\nendobj\n"],
    );
    assert_eq!(
        read(&pdf),
        Err(ClassicContentError::ExternalStream(reference(4)))
    );
    let pdf = fixture(
        "/Contents 4 0 R",
        &[b"<< /Length 1 /Filter [1] >>\nstream\na\nendstream\nendobj\n"],
    );
    assert_eq!(
        read(&pdf),
        Err(ClassicContentError::InvalidFilter(reference(4)))
    );
}

#[test]
fn enforces_single_and_aggregate_raw_byte_budgets() {
    let stream = format!(
        "<< /Length {} >>\nstream\n\nendstream\nendobj\n",
        MAX_CONTENT_STREAM_BYTES + 1
    );
    let pdf = fixture("/Contents 4 0 R", &[stream.as_bytes()]);
    assert_eq!(
        read(&pdf),
        Err(ClassicContentError::StreamByteLimit(reference(4)))
    );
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

fn encoded_stream(filter: &str, payload: &[u8]) -> Vec<u8> {
    let mut stream = format!("<< /Length {} {filter} >>\nstream\n", payload.len()).into_bytes();
    stream.extend_from_slice(payload);
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    stream
}

fn assert_filter_error(filter: &str, payload: &[u8], error: ContentFilterError) {
    let stream = encoded_stream(filter, payload);
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0),
        Err(ClassicDecodeError::Filter(reference(4), error))
    );
}

#[test]
fn decodes_ascii_hex_whitespace_and_odd_nibble() {
    let stream = encoded_stream("/Filter /ASCIIHexDecode", b"61 6\n2 F> \r");
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    let decoded = decode_classic_page_contents(&pdf, 0).unwrap();
    assert_eq!(decoded.streams[0].bytes, b"ab\xf0");
}

#[test]
fn decodes_ascii85_full_partial_and_zero_groups() {
    let stream = encoded_stream("/Filter /ASCII85Decode", b"z87cURD]j7BEbo80~>");
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    let decoded = decode_classic_page_contents(&pdf, 0).unwrap();
    assert_eq!(decoded.streams[0].bytes, b"\0\0\0\0Hello world!");
    let stream = encoded_stream("/Filter /ASCII85Decode", b"@/~>");
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        b"a"
    );
}

#[test]
fn decodes_run_length_literal_and_repeat_packets() {
    let stream = encoded_stream(
        "/Filter /RunLengthDecode",
        &[2, b'a', b'b', b'c', 254, b'x', 128],
    );
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        b"abcxxx"
    );
}

#[test]
fn applies_filter_chain_in_order_and_preserves_stream_order() {
    let a = encoded_stream(
        "/Filter [/ASCIIHexDecode /RunLengthDecode] /DecodeParms [null null]",
        b"006180>",
    );
    let b = encoded_stream("", b"q Q");
    let pdf = fixture("/Contents [5 0 R 4 0 R 5 0 R]", &[&a, &b]);
    let decoded = decode_classic_page_contents(&pdf, 0).unwrap();
    assert_eq!(decoded.streams[0].bytes, b"q Q");
    assert_eq!(decoded.streams[1].bytes, b"a");
    assert_eq!(decoded.streams[2].bytes, b"q Q");
}

#[test]
fn rejects_missing_markers_malformed_data_and_trailing_bytes() {
    use ContentFilterError::{InvalidData, MissingEndMarker, TrailingData};
    for (filter, bytes, error) in [
        (
            "/Filter /ASCIIHexDecode",
            b"61".as_slice(),
            MissingEndMarker,
        ),
        ("/Filter /ASCIIHexDecode", b"GG>".as_slice(), InvalidData),
        ("/Filter /ASCIIHexDecode", b"61>x".as_slice(), TrailingData),
        ("/Filter /ASCII85Decode", b"!~>".as_slice(), InvalidData),
        ("/Filter /ASCII85Decode", b"!z~>".as_slice(), InvalidData),
        ("/Filter /ASCII85Decode", b"uuuuu~>".as_slice(), InvalidData),
        ("/Filter /ASCII85Decode", b"z".as_slice(), MissingEndMarker),
        ("/Filter /RunLengthDecode", &[2, b'a'][..], InvalidData),
        ("/Filter /RunLengthDecode", &[0, b'a'][..], MissingEndMarker),
        ("/Filter /RunLengthDecode", &[128, 0][..], TrailingData),
    ] {
        assert_filter_error(filter, bytes, error);
    }
}

#[test]
fn rejects_unsupported_filters_parameters_and_excessive_stages() {
    assert_filter_error(
        "/Filter /DCTDecode",
        b"",
        ContentFilterError::UnsupportedFilter,
    );
    assert_filter_error(
        "/Filter /ASCIIHexDecode /DecodeParms << /Predictor 2 >>",
        b">",
        ContentFilterError::UnsupportedParameters,
    );
    let chain = format!("/Filter [{}]", "/ASCIIHexDecode ".repeat(9));
    assert_filter_error(&chain, b">", ContentFilterError::FilterLimit);
}

#[test]
fn bounds_run_length_expansion_and_total_decoded_page() {
    let mut payload = [129, b'x'].repeat(131_073);
    payload.push(128);
    assert_filter_error(
        "/Filter /RunLengthDecode",
        &payload,
        ContentFilterError::OutputLimit,
    );
    let mut payload = [129, b'x'].repeat(65_536);
    payload.push(128);
    let stream = encoded_stream("/Filter /RunLengthDecode", &payload);
    let pdf = fixture("/Contents [4 0 R 4 0 R 4 0 R]", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0),
        Err(ClassicDecodeError::PageOutputLimit)
    );
}

#[test]
fn decodes_empty_page_and_propagates_raw_errors() {
    let pdf = fixture("", &[]);
    assert!(
        decode_classic_page_contents(&pdf, 0)
            .unwrap()
            .streams
            .is_empty()
    );
    assert_eq!(
        decode_classic_page_contents(&pdf, 1),
        Err(ClassicDecodeError::Content(
            ClassicContentError::PageOutOfRange
        ))
    );
}

// Independent zlib fixture, generated with Python's zlib.compress.
const ZLIB_TEXT: &[u8] = &[
    120, 156, 115, 10, 81, 208, 119, 51, 84, 48, 52, 82, 8, 73, 83, 208, 240, 72, 205, 201, 201,
    215, 84, 8, 201, 82, 112, 13, 1, 0, 84, 169, 6, 182,
];

#[test]
fn decodes_independent_zlib_vectors() {
    for (payload, expected) in [
        (ZLIB_TEXT, b"BT /F1 12 Tf (Hello) Tj ET".as_slice()),
        (&[120, 156, 3, 0, 0, 0, 0, 1][..], b"".as_slice()),
        (
            &[120, 1, 1, 3, 0, 252, 255, 113, 32, 81, 1, 231, 0, 227][..],
            b"q Q".as_slice(),
        ),
    ] {
        let stream = encoded_stream("/Filter /FlateDecode", payload);
        let pdf = fixture("/Contents 4 0 R", &[&stream]);
        assert_eq!(
            decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
            expected
        );
    }
}

#[test]
fn decodes_hex_then_flate_in_filter_order() {
    let stream = encoded_stream(
        "/Filter [/ASCIIHexDecode /FlateDecode]",
        b"789c730a51d0773354303452084953d0f048cdc9c9d75408c952700d010054a906b6>",
    );
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        b"BT /F1 12 Tf (Hello) Tj ET"
    );
}

#[test]
fn rejects_corrupt_checksum_truncation_and_wrong_wrapper() {
    let mut bad_checksum = ZLIB_TEXT.to_vec();
    *bad_checksum.last_mut().unwrap() ^= 1;
    for payload in [
        b"".as_slice(),
        &ZLIB_TEXT[..ZLIB_TEXT.len() - 1],
        bad_checksum.as_slice(),
        &[43, 84, 8, 4, 0][..],
    ] {
        assert_filter_error(
            "/Filter /FlateDecode",
            payload,
            ContentFilterError::InvalidData,
        );
    }
}

#[test]
fn rejects_trailing_and_concatenated_zlib_streams() {
    let mut trailing = ZLIB_TEXT.to_vec();
    trailing.push(0);
    assert_filter_error(
        "/Filter /FlateDecode",
        &trailing,
        ContentFilterError::TrailingData,
    );
    let doubled = ZLIB_TEXT.repeat(2);
    assert_filter_error(
        "/Filter /FlateDecode",
        &doubled,
        ContentFilterError::TrailingData,
    );
}

#[test]
fn rejects_unknown_flate_predictor() {
    assert_filter_error(
        "/Filter /FlateDecode /DecodeParms << /Predictor 16 /Columns 3 >>",
        ZLIB_TEXT,
        ContentFilterError::UnsupportedParameters,
    );
}

#[test]
fn bounds_flate_output_across_chunks() {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;
    use turkuaz_office_pdf::MAX_DECODED_CONTENT_BYTES;

    let block = [b'q'; 8192];
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    for _ in 0..(MAX_DECODED_CONTENT_BYTES / block.len()) {
        encoder.write_all(&block).unwrap();
    }
    encoder.write_all(b"x").unwrap();
    let compressed = encoder.finish().unwrap();
    assert_filter_error(
        "/Filter /FlateDecode",
        &compressed,
        ContentFilterError::OutputLimit,
    );
}

#[test]
fn decodes_large_dynamic_block_across_chunks() {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    let expected = b"0.125 2 5 7 re f\n".repeat(4096);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&expected).unwrap();
    let compressed = encoder.finish().unwrap();
    let stream = encoded_stream("/Filter /FlateDecode", &compressed);
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        expected
    );
}

// Pack explicitly sized MSB-first codes independently of the decoder.
fn pack_lzw(codes: &[(u16, u8)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut pending = 0u32;
    let mut count = 0u8;
    for &(code, width) in codes {
        assert!(code < (1u16 << width));
        pending = (pending << width) | u32::from(code);
        count += width;
        while count >= 8 {
            count -= 8;
            bytes.push(u8::try_from(pending >> count).unwrap());
            pending &= (1u32 << count) - 1;
        }
    }
    if count != 0 {
        bytes.push(u8::try_from(pending << (8 - count)).unwrap());
    }
    bytes
}

fn decoded_lzw(filter: &str, codes: &[(u16, u8)]) -> Vec<u8> {
    let stream = encoded_stream(filter, &pack_lzw(codes));
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    decode_classic_page_contents(&pdf, 0)
        .unwrap()
        .streams
        .remove(0)
        .bytes
}

#[test]
fn decodes_lzw_literals_special_case_and_clear() {
    let codes = [
        (256, 9),
        (65, 9),
        (258, 9),
        (259, 9),
        (256, 9),
        (66, 9),
        (257, 9),
    ];
    assert_eq!(decoded_lzw("/Filter /LZWDecode", &codes), b"AAAAAAB");
    assert!(decoded_lzw("/Filter /LZWDecode", &[(256, 9), (257, 9)]).is_empty());
}

#[test]
fn decodes_lzw_both_early_change_width_transitions_and_full_table() {
    for early in [0usize, 1] {
        let mut codes = vec![(256, 9)];
        for i in 0..4000 {
            // Decoder width changes after 254/255, 766/767,
            // and 1790/1791 emitted literal codes respectively.
            let width = if i < 255 - early {
                9
            } else if i < 767 - early {
                10
            } else if i < 1791 - early {
                11
            } else {
                12
            };
            codes.push((65, width));
        }
        codes.extend_from_slice(&[(256, 12), (66, 9), (257, 9)]);
        let filter = format!("/Filter /LZWDecode /DecodeParms << /EarlyChange {early} >>");
        let mut expected = vec![b'A'; 4000];
        expected.push(b'B');
        assert_eq!(decoded_lzw(&filter, &codes), expected);
    }
}

#[test]
fn decodes_lzw_in_filter_chain_with_aligned_parameters() {
    let payload = pack_lzw(&[(256, 9), (65, 9), (257, 9)]);
    let mut hex = String::new();
    use std::fmt::Write;
    for byte in payload {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    hex.push('>');
    let stream = encoded_stream(
        "/Filter [/ASCIIHexDecode /LZWDecode] /DecodeParms [null << /EarlyChange 0 >>]",
        hex.as_bytes(),
    );
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        b"A"
    );
}

#[test]
fn rejects_lzw_invalid_code_missing_clear_end_and_trailing() {
    use ContentFilterError::{InvalidData, MissingEndMarker, TrailingData};
    for (codes, error) in [
        (vec![(65, 9), (257, 9)], InvalidData),
        (vec![(256, 9), (258, 9), (257, 9)], InvalidData),
        (vec![(256, 9), (65, 9), (260, 9), (257, 9)], InvalidData),
        (vec![(256, 9), (65, 9)], MissingEndMarker),
    ] {
        assert_filter_error("/Filter /LZWDecode", &pack_lzw(&codes), error);
    }
    let mut payload = pack_lzw(&[(256, 9), (65, 9), (257, 9)]);
    payload.push(0);
    assert_filter_error("/Filter /LZWDecode", &payload, TrailingData);
    let mut padding = pack_lzw(&[(256, 9), (257, 9)]);
    *padding.last_mut().unwrap() |= 1;
    assert_filter_error("/Filter /LZWDecode", &padding, TrailingData);
}

#[test]
fn rejects_lzw_invalid_parameters() {
    let payload = pack_lzw(&[(256, 9), (257, 9)]);
    for parameters in [
        "<< /EarlyChange 2 >>",
        "<< /EarlyChange 1.0 >>",
        "<< /Predictor 3 >>",
        "4 0 R",
    ] {
        let filter = format!("/Filter /LZWDecode /DecodeParms {parameters}");
        assert_filter_error(&filter, &payload, ContentFilterError::UnsupportedParameters);
    }
}

#[test]
fn bounds_lzw_expansion() {
    let mut codes = vec![(256, 9), (65, 9)];
    for code in 258..4096u16 {
        let width = if code < 511 {
            9
        } else if code < 1023 {
            10
        } else if code < 2047 {
            11
        } else {
            12
        };
        codes.push((code, width));
    }
    codes.extend(std::iter::repeat_n((4095, 12), 3000));
    codes.push((257, 12));
    assert_filter_error(
        "/Filter /LZWDecode",
        &pack_lzw(&codes),
        ContentFilterError::OutputLimit,
    );
}

fn zlib_bytes(bytes: &[u8]) -> Vec<u8> {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn decoded_tiff(params: &str, bytes: &[u8]) -> Vec<u8> {
    let filter = format!("/Filter /FlateDecode /DecodeParms << /Predictor 2 {params} >>");
    let stream = encoded_stream(&filter, &zlib_bytes(bytes));
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    decode_classic_page_contents(&pdf, 0)
        .unwrap()
        .streams
        .remove(0)
        .bytes
}

#[test]
fn tiff_predictor_resets_rows_and_wraps_8_bit_samples() {
    assert_eq!(
        decoded_tiff("/Columns 3", &[250, 10, 2, 7, 8, 9]),
        [250, 4, 6, 7, 15, 24]
    );
}

#[test]
fn tiff_predictor_tracks_interleaved_color_components() {
    assert_eq!(
        decoded_tiff("/Colors 3 /Columns 2", &[10, 20, 30, 5, 7, 9]),
        [10, 20, 30, 15, 27, 39]
    );
}

#[test]
fn tiff_predictor_handles_packed_samples_and_padding() {
    for (bits, input, expected) in [
        (1, 0b1110_1011, 0b1010_1011),
        (2, 0b01_10_11_01, 0b01_11_10_01),
        (4, 0xfe, 0xfd),
    ] {
        let columns = if bits == 4 { 2 } else { 3 };
        let params = format!("/BitsPerComponent {bits} /Columns {columns}");
        assert_eq!(decoded_tiff(&params, &[input]), [expected]);
    }
}

#[test]
fn tiff_predictor_uses_16_bit_big_endian_sample_arithmetic() {
    assert_eq!(
        decoded_tiff("/BitsPerComponent 16 /Columns 3", &[255, 254, 0, 5, 1, 2]),
        [255, 254, 0, 3, 1, 5]
    );
}

#[test]
fn tiff_predictor_applies_after_lzw() {
    let codes = [(256, 9), (10, 9), (5, 9), (7, 9), (257, 9)];
    let filter = "/Filter /LZWDecode /DecodeParms << /Predictor 2 /Columns 3 /EarlyChange 0 >>";
    assert_eq!(decoded_lzw(filter, &codes), [10, 15, 22]);
}

#[test]
fn tiff_predictor_rejects_invalid_parameters_and_partial_rows() {
    let payload = zlib_bytes(&[1, 2]);
    for params in [
        "/Columns 0",
        "/Colors -1",
        "/BitsPerComponent 3",
        "/Columns 9223372036854775807 /Colors 9223372036854775807",
        "/Columns 1048577",
        "/Unknown 1",
    ] {
        let filter = format!("/Filter /FlateDecode /DecodeParms << /Predictor 2 {params} >>");
        assert_filter_error(&filter, &payload, ContentFilterError::UnsupportedParameters);
    }
    assert_filter_error(
        "/Filter /FlateDecode /DecodeParms << /Predictor 2 /Columns 3 >>",
        &payload,
        ContentFilterError::InvalidData,
    );
}

#[test]
fn predictor_one_preserves_bytes() {
    let payload = zlib_bytes(b"q Q");
    let stream = encoded_stream(
        "/Filter /FlateDecode /DecodeParms << /Predictor 1 >>",
        &payload,
    );
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    assert_eq!(
        decode_classic_page_contents(&pdf, 0).unwrap().streams[0].bytes,
        b"q Q"
    );
}

fn decoded_png(params: &str, bytes: &[u8]) -> Vec<u8> {
    let filter = format!("/Filter /FlateDecode /DecodeParms << {params} >>");
    let stream = encoded_stream(&filter, &zlib_bytes(bytes));
    let pdf = fixture("/Contents 4 0 R", &[&stream]);
    decode_classic_page_contents(&pdf, 0)
        .unwrap()
        .streams
        .remove(0)
        .bytes
}

#[test]
fn png_predictor_reconstructs_all_five_row_filters() {
    let encoded = [
        0, 10, 20, 30, 1, 5, 4, 7, 2, 5, 11, 14, 3, 10, 10, 10, 4, 1, 2, 3,
    ];
    assert_eq!(
        decoded_png("/Predictor 15 /Columns 3", &encoded),
        [10, 20, 30, 5, 9, 16, 10, 20, 30, 15, 27, 38, 16, 29, 41,]
    );
}

#[test]
fn png_predictor_handles_every_parameter_mode_and_wraparound() {
    for mode in 10..=15 {
        let params = format!("/Predictor {mode} /Columns 2");
        assert_eq!(decoded_png(&params, &[1, 250, 10]), [250, 4]);
    }
}

#[test]
fn png_predictor_handles_component_stride_and_packed_rows() {
    assert_eq!(
        decoded_png(
            "/Predictor 11 /Colors 3 /Columns 2",
            &[1, 10, 20, 30, 1, 2, 3]
        ),
        [10, 20, 30, 11, 22, 33]
    );
    assert_eq!(
        decoded_png(
            "/Predictor 11 /BitsPerComponent 1 /Columns 16",
            &[1, 0b1010_1010, 1]
        ),
        [0b1010_1010, 0b1010_1011]
    );
    assert_eq!(
        decoded_png(
            "/Predictor 11 /BitsPerComponent 16 /Columns 2",
            &[1, 255, 254, 2, 5]
        ),
        [255, 254, 1, 3]
    );
}

#[test]
fn png_predictor_applies_after_lzw() {
    let codes = [(256, 9), (1, 9), (10, 9), (5, 9), (257, 9)];
    let filter = "/Filter /LZWDecode /DecodeParms << /Predictor 11 /Columns 2 >>";
    assert_eq!(decoded_lzw(filter, &codes), [10, 15]);
}

#[test]
fn png_predictor_rejects_bad_tags_and_truncated_rows() {
    let filter = "/Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 2 >>";
    for bytes in [&[5, 1, 2][..], &[0, 1][..], &[0, 1, 2, 4][..]] {
        assert_filter_error(filter, &zlib_bytes(bytes), ContentFilterError::InvalidData);
    }
}

#[test]
fn png_predictor_accepts_empty_input_and_compacts_many_rows() {
    assert!(decoded_png("/Predictor 15 /Columns 1", b"").is_empty());
    let encoded = [2, 1].repeat(1024);
    let expected: Vec<_> = (0u8..=255).cycle().skip(1).take(1024).collect();
    assert_eq!(decoded_png("/Predictor 12 /Columns 1", &encoded), expected);
}
