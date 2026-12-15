// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/image_xobject_tests.rs
// Amac: Gorsel kaynak cozumleme ve ornek veri sinirlarini dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Synthetic classic PDF image resource fixtures
// Bagimli Oldugu Katman: Test -> Service

use std::fmt::Write as _;
use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};
use turkuaz_office_pdf::{
    ClassicContentError, ContentFilterError, ImageColorSpace, ImageXObjectError, PdfEnvelope,
    PdfRgb8, read_classic_image_xobject, read_pdf_envelope,
};

const GRAY: &str = "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray";
const RGB: &str = "/Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB";
const RESOURCES: &str = "/Resources << /XObject << /Im1 4 0 R >> >>";

fn pdf(parent: &str, page: &str, entries: &str, samples: &[u8]) -> PdfEnvelope {
    let mut stream = format!("<< /Length {} {entries} >>\nstream\n", samples.len()).into_bytes();
    stream.extend_from_slice(samples);
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        format!("<< /Type /Pages /Count 1 /Kids [3 0 R] {parent} >>\nendobj\n").into_bytes(),
        format!("<< /Type /Page /Parent 2 0 R {page} >>\nendobj\n").into_bytes(),
        stream,
        b"<< /Im1 4 0 R >>\nendobj\n".to_vec(),
        b"<< /XObject 5 0 R >>\nendobj\n".to_vec(),
    ];
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut records = String::from("0 7\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(records, "{:010} 00000 n ", body.len()).unwrap();
        body.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let offset = body.len();
    body.extend_from_slice(
        format!("xref\n{records}trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n")
            .as_bytes(),
    );
    read_pdf_envelope(body.as_slice()).unwrap()
}

fn image(entries: &str, samples: &[u8]) -> PdfEnvelope {
    pdf("", RESOURCES, entries, samples)
}

fn rgb(red: u8, green: u8, blue: u8) -> PdfRgb8 {
    PdfRgb8 { red, green, blue }
}

#[test]
fn image_reads_raw_gray_in_top_down_order() {
    let document = image(GRAY, &[0, 64, 128, 255]);
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.dimensions(), (2, 2));
    assert_eq!(result.color_space(), ImageColorSpace::DeviceGray);
    assert_eq!(result.reference.object_number, 4);
    assert_eq!(result.samples(), &[0, 64, 128, 255]);
    assert_eq!(result.pixel(1, 0), Some(rgb(64, 64, 64)));
    assert_eq!(result.pixel(0, 1), Some(rgb(128, 128, 128)));
    assert_eq!(result.pixel(2, 0), None);
    assert_eq!(result.pixel(0, 2), None);
}

#[test]
fn image_reads_rgb_and_inherited_indirect_resources() {
    let document = pdf("/Resources 6 0 R", "", RGB, &[255, 0, 0, 0, 0, 255]);
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.color_space(), ImageColorSpace::DeviceRgb);
    assert_eq!(result.pixel(0, 0), Some(rgb(255, 0, 0)));
    assert_eq!(result.pixel(1, 0), Some(rgb(0, 0, 255)));
}

#[test]
fn image_decodes_flate_and_ascii_hex() {
    let samples = [255, 0, 0, 0, 0, 255];
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&samples).unwrap();
    let compressed = encoder.finish().unwrap();
    // The single Flate stage emits the exact six decoded bytes.
    let document = image(&format!("{RGB} /Filter /FlateDecode"), &compressed);
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.samples(), samples);
    let document = image(&format!("{RGB} /Filter /ASCIIHexDecode"), b"FF00000000FF>");
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.samples(), samples);
}

#[test]
fn image_uses_nearest_resources_without_merging_ancestors() {
    let document = pdf(RESOURCES, "/Resources << >>", GRAY, &[0; 4]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::MissingImage)
    );
    let document = image(GRAY, &[0; 4]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"im1"),
        Err(ImageXObjectError::MissingImage)
    );
    assert_eq!(
        read_classic_image_xobject(&document, 1, b"Im1"),
        Err(ImageXObjectError::PageOutOfRange)
    );
}

#[test]
fn image_rejects_bad_resource_shapes_and_references() {
    for (resources, error) in [
        (
            "/Resources << /XObject 42 >>",
            ImageXObjectError::InvalidXObjectMap,
        ),
        (
            "/Resources << /XObject << /Im1 42 >> >>",
            ImageXObjectError::InvalidReference,
        ),
    ] {
        let document = pdf("", resources, GRAY, &[0; 4]);
        assert_eq!(read_classic_image_xobject(&document, 0, b"Im1"), Err(error));
    }
    let document = pdf(
        "",
        "/Resources << /XObject << /Im1 4 1 R >> >>",
        GRAY,
        &[0; 4],
    );
    assert!(matches!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::Stream(ClassicContentError::Object(_)))
    ));
}

#[test]
fn image_rejects_invalid_dimensions_and_pixel_budget() {
    for width in [0, -1, 8193] {
        let document = image(
            &format!("/Subtype /Image /Width {width} /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray"),
            b"",
        );
        assert_eq!(
            read_classic_image_xobject(&document, 0, b"Im1"),
            Err(ImageXObjectError::InvalidDimensions)
        );
    }
    let document = image(
        "/Subtype /Image /Width 8192 /Height 8192 /BitsPerComponent 8 /ColorSpace /DeviceRGB",
        b"",
    );
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::PixelLimit)
    );
}

#[test]
fn image_rejects_short_and_excess_samples() {
    let document = image(GRAY, &[0; 3]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::SampleLength)
    );
    let document = image(GRAY, &[0; 5]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::Filter(ContentFilterError::OutputLimit))
    );
}

#[test]
fn image_rejects_unsupported_features_without_silent_fallback() {
    for entry in [
        "/ImageMask true",
        "/Interpolate true",
        "/SMask 5 0 R",
        "/Mask [0 1]",
        "/Decode [1 0]",
        "/OC 5 0 R",
    ] {
        let document = image(&format!("{GRAY} {entry}"), &[0; 4]);
        assert_eq!(
            read_classic_image_xobject(&document, 0, b"Im1"),
            Err(ImageXObjectError::UnsupportedImageFeature)
        );
    }
    let document = image(&format!("{GRAY} /Filter /DCTDecode"), &[0; 4]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::Filter(ContentFilterError::UnsupportedFilter))
    );
    let document = image(&format!("{GRAY} /Filter /FlateDecode /DecodeParms << /Predictor 12 >>"), &[0; 4]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::UnsupportedParameters)
    );
}

#[test]
fn image_rejects_unsupported_subtype_color_and_depth() {
    for (entries, error) in [
        ("/Subtype /Form", ImageXObjectError::UnsupportedSubtype),
        (
            "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 1 /ColorSpace /DeviceGray",
            ImageXObjectError::UnsupportedBits,
        ),
        (
            "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceCMYK",
            ImageXObjectError::UnsupportedColorSpace,
        ),
    ] {
        let document = image(entries, &[0; 4]);
        assert_eq!(read_classic_image_xobject(&document, 0, b"Im1"), Err(error));
    }
}

#[test]
fn image_rejects_external_stream_and_excess_resource_count() {
    let document = image(&format!("{GRAY} /F /external"), &[0; 4]);
    assert!(matches!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::Stream(ClassicContentError::ExternalStream(_)))
    ));
    let mut resources = String::from("/Resources << /XObject << ");
    for i in 0..65 {
        write!(resources, "/Im{i} 4 0 R ").unwrap();
    }
    resources.push_str(">> >>");
    let document = pdf("", &resources, GRAY, &[0; 4]);
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::ResourceLimit)
    );
}
