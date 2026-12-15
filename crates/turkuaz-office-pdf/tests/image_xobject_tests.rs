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

use turkuaz_office_pdf::{
    ClassicTextRasterError, ImagePaintError, RasterError, rasterize_classic_mixed_page,
};

const GRAY: &str = "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray";
const RGB: &str = "/Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB";
const RESOURCES: &str = "/Resources << /XObject << /Im1 4 0 R >> >>";

fn pdf(parent: &str, page: &str, entries: &str, samples: &[u8]) -> PdfEnvelope {
    pdf_with_content(parent, page, entries, samples, b"")
}

fn pdf_with_content(
    parent: &str,
    page: &str,
    entries: &str,
    samples: &[u8],
    content: &[u8],
) -> PdfEnvelope {
    let mut stream = format!("<< /Length {} {entries} >>\nstream\n", samples.len()).into_bytes();
    stream.extend_from_slice(samples);
    stream.extend_from_slice(b"\nendstream\nendobj\n");
    let mut contents = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    contents.extend_from_slice(content);
    contents.extend_from_slice(b"\nendstream\nendobj\n");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec(),
        format!("<< /Type /Pages /Count 1 /Kids [3 0 R] {parent} >>\nendobj\n").into_bytes(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 16 16] /Contents 7 0 R {page} >>\nendobj\n"
        )
        .into_bytes(),
        stream,
        b"<< /Im1 4 0 R >>\nendobj\n".to_vec(),
        b"<< /XObject 5 0 R >>\nendobj\n".to_vec(),
        contents,
    ];
    let mut body = b"%PDF-1.7\n".to_vec();
    let mut records = String::from("0 8\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        writeln!(records, "{:010} 00000 n ", body.len()).unwrap();
        body.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend_from_slice(object);
    }
    let offset = body.len();
    body.extend_from_slice(
        format!("xref\n{records}trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n")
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
            &format!(
                "/Subtype /Image /Width {width} /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray"
            ),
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
        Err(ImageXObjectError::Filter(
            ContentFilterError::UnsupportedFilter
        ))
    );
    let document = image(
        &format!("{GRAY} /Filter /FlateDecode /DecodeParms << /Predictor 12 >>"),
        &[0; 4],
    );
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
            "/Subtype /Image /Width 2 /Height 2 /BitsPerComponent 3 /ColorSpace /DeviceGray",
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
        Err(ImageXObjectError::Stream(
            ClassicContentError::ExternalStream(_)
        ))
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

fn painted(content: &[u8]) -> PdfEnvelope {
    pdf_with_content("", RESOURCES, GRAY, &[0, 64, 128, 255], content)
}

#[test]
fn image_raster_scales_and_preserves_top_down_rows() {
    let document = painted(b"q 8 0 0 8 2 2 cm /Im1 Do Q");
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.dimensions(), (16, 16));
    assert_eq!(page.pixel(2, 6), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(6, 6), Some(rgb(64, 64, 64)));
    assert_eq!(page.pixel(2, 10), Some(rgb(128, 128, 128)));
    assert_eq!(page.pixel(6, 10), Some(rgb(255, 255, 255)));
    assert_eq!(page.pixel(1, 6), Some(rgb(255, 255, 255)));
}

#[test]
fn image_raster_handles_rotation_and_reflection() {
    let document = painted(b"q 0 8 -8 0 10 2 cm /Im1 Do Q");
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(2, 10), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(2, 6), Some(rgb(64, 64, 64)));
    assert_eq!(page.pixel(6, 10), Some(rgb(128, 128, 128)));
    let document = painted(b"q -8 0 0 8 10 2 cm /Im1 Do Q");
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(2, 6), Some(rgb(64, 64, 64)));
    assert_eq!(page.pixel(6, 6), Some(rgb(0, 0, 0)));
}

#[test]
fn image_raster_handles_shear_without_bounding_box_fill() {
    let document = painted(b"q 8 0 4 8 2 2 cm /Im1 Do Q");
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(2, 6), Some(rgb(255, 255, 255)));
    assert_eq!(page.pixel(7, 6), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(4, 12), Some(rgb(128, 128, 128)));
}

#[test]
fn image_raster_preserves_path_image_path_order_and_reuse() {
    let document = painted(
        b"1 0 0 rg 0 0 16 16 re f q 8 0 0 8 0 0 cm /Im1 Do Q q 8 0 0 8 8 8 cm /Im1 Do Q 0 0 1 rg 0 4 2 4 re f",
    );
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(0, 8), Some(rgb(0, 0, 255)));
    assert_eq!(page.pixel(3, 8), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(8, 0), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(0, 0), Some(rgb(255, 0, 0)));
}

#[test]
fn image_raster_clips_and_antialiases_fractional_edges() {
    let document = pdf_with_content(
        "",
        RESOURCES,
        "/Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
        &[0],
        b"q 4 0 0 4 -1.5 0 cm /Im1 Do Q",
    );
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(0, 15), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(2, 15), Some(rgb(128, 128, 128)));
    assert_eq!(page.pixel(3, 15), Some(rgb(255, 255, 255)));
}

#[test]
fn image_raster_rejects_singular_and_missing_images() {
    let document = painted(b"q 0 0 0 8 2 2 cm /Im1 Do Q");
    assert!(matches!(
        rasterize_classic_mixed_page(&document, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Image {
            error: ImagePaintError::Raster(RasterError::InvalidImageTransform),
            ..
        })
    ));
    let document = painted(b"/Missing Do");
    assert!(matches!(
        rasterize_classic_mixed_page(&document, 0, 72.0, 1.0),
        Err(ClassicTextRasterError::Image {
            error: ImagePaintError::Resource(ImageXObjectError::MissingImage),
            ..
        })
    ));
}

#[test]
fn image_raster_rejects_invalid_do_operands_and_construction_objects() {
    for content in [
        b"42 Do".as_slice(),
        b"BT /Im1 Do ET".as_slice(),
        b"0 0 m /Im1 Do".as_slice(),
    ] {
        let document = painted(content);
        assert!(rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).is_err());
    }
}

fn deflate(samples: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(samples).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn image_reads_packed_gray_rows_without_consuming_padding() {
    for (bits, samples, values) in [
        (1, vec![0b1011_1111, 0b0100_0000], [255, 0, 255, 0, 255, 0]),
        (
            2,
            vec![0b0001_1011, 0b1110_0100],
            [0, 85, 170, 255, 170, 85],
        ),
        (4, vec![0x05, 0xaf, 0xf8, 0x1f], [0, 85, 170, 255, 136, 17]),
    ] {
        let document = image(
            &format!(
                "/Subtype /Image /Width 3 /Height 2 /BitsPerComponent {bits} /ColorSpace /DeviceGray"
            ),
            &samples,
        );
        let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
        assert_eq!(result.bits_per_component(), bits);
        for y in 0..2 {
            for x in 0..3 {
                let value = values[usize::try_from(y * 3 + x).unwrap()];
                assert_eq!(result.pixel(x, y), Some(rgb(value, value, value)));
            }
        }
    }
}

#[test]
fn image_reads_packed_rgb_and_big_endian_16_bit_samples() {
    let document = image(
        "/Subtype /Image /Width 2 /Height 1 /BitsPerComponent 2 /ColorSpace /DeviceRGB",
        &[0b1100_0110, 0b1100_0000],
    );
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.pixel(0, 0), Some(rgb(255, 0, 85)));
    assert_eq!(result.pixel(1, 0), Some(rgb(170, 255, 0)));
    let document = image(
        "/Subtype /Image /Width 1 /Height 1 /BitsPerComponent 16 /ColorSpace /DeviceRGB",
        &[0xff, 0xff, 0x80, 0, 0, 0],
    );
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.pixel(0, 0), Some(rgb(255, 128, 0)));
}

#[test]
fn image_decodes_png_predictor_with_exact_row_tag_overhead() {
    let compressed = deflate(&[1, 10, 20, 2, 30, 40]);
    let document = image(
        &format!("{GRAY} /Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 2 >>"),
        &compressed,
    );
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.samples(), &[10, 30, 40, 70]);
    assert_eq!(result.pixel(1, 1), Some(rgb(70, 70, 70)));
}

#[test]
fn image_decodes_packed_tiff_predictor() {
    let compressed = deflate(&[0b0110_0100]);
    let document = image(
        "/Subtype /Image /Width 3 /Height 1 /BitsPerComponent 2 /ColorSpace /DeviceGray /Filter /FlateDecode /DecodeParms << /Predictor 2 /Columns 3 /BitsPerComponent 2 >>",
        &compressed,
    );
    let result = read_classic_image_xobject(&document, 0, b"Im1").unwrap();
    assert_eq!(result.pixel(0, 0), Some(rgb(85, 85, 85)));
    assert_eq!(result.pixel(1, 0), Some(rgb(255, 255, 255)));
    assert_eq!(result.pixel(2, 0), Some(rgb(0, 0, 0)));
}

#[test]
fn image_rejects_mismatched_predictor_geometry_and_excess_rows() {
    let compressed = deflate(&[0, 10, 20, 0, 30, 40, 0, 50, 60]);
    let document = image(
        &format!("{GRAY} /Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 1 >>"),
        &compressed,
    );
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::UnsupportedParameters)
    );
    let document = image(
        &format!("{GRAY} /Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 2 >>"),
        &compressed,
    );
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::Filter(ContentFilterError::OutputLimit))
    );
}

#[test]
fn image_raster_uses_packed_samples_without_expansion() {
    let document = pdf_with_content(
        "",
        RESOURCES,
        "/Subtype /Image /Width 2 /Height 1 /BitsPerComponent 1 /ColorSpace /DeviceGray",
        &[0b0100_0000],
        b"q 8 0 0 8 0 0 cm /Im1 Do Q",
    );
    let page = rasterize_classic_mixed_page(&document, 0, 72.0, 1.0).unwrap();
    assert_eq!(page.pixel(0, 15), Some(rgb(0, 0, 0)));
    assert_eq!(page.pixel(4, 15), Some(rgb(255, 255, 255)));
}

#[test]
fn image_rejects_oversized_16_bit_payload_before_decoding() {
    let document = image(
        "/Subtype /Image /Width 2048 /Height 2048 /BitsPerComponent 16 /ColorSpace /DeviceRGB",
        b"",
    );
    assert_eq!(
        read_classic_image_xobject(&document, 0, b"Im1"),
        Err(ImageXObjectError::PixelLimit)
    );
}
