// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-pdf/tests/device_color_tests.rs
// Amac: Aygit renk donusumu ve gecersiz bilesenleri dogrular
// Modul - FileType: Test - Rust
// Version: 0.1.0
// Aciklama: Public preview color contract and deterministic byte rounding
// Bagimli Oldugu Katman: Service -> Model

use turkuaz_office_pdf::{ColorConversionError, PdfDeviceColor, PdfRgb8, device_color_to_rgb8};

fn rgb(red: u8, green: u8, blue: u8) -> PdfRgb8 {
    PdfRgb8 {
        red,
        green,
        blue,
    }
}

#[test]
fn gray_maps_black_white_and_midpoint() {
    for (input, expected) in [(0.0, 0), (0.5, 128), (1.0, 255)] {
        assert_eq!(
            device_color_to_rgb8(PdfDeviceColor::Gray(input)),
            Ok(rgb(expected, expected, expected))
        );
    }
}

#[test]
fn rgb_preserves_channel_order_and_rounds_to_nearest() {
    assert_eq!(
        device_color_to_rgb8(PdfDeviceColor::Rgb([0.25, 0.5, 0.75])),
        Ok(rgb(64, 128, 191))
    );
    assert_eq!(
        device_color_to_rgb8(PdfDeviceColor::Rgb([1.0, 0.0, 0.0])),
        Ok(rgb(255, 0, 0))
    );
}

#[test]
fn cmyk_maps_primaries_and_black_white() {
    for (input, expected) in [
        ([0.0, 0.0, 0.0, 0.0], rgb(255, 255, 255)),
        ([1.0, 0.0, 0.0, 0.0], rgb(0, 255, 255)),
        ([0.0, 1.0, 0.0, 0.0], rgb(255, 0, 255)),
        ([0.0, 0.0, 1.0, 0.0], rgb(255, 255, 0)),
        ([0.0, 0.0, 0.0, 1.0], rgb(0, 0, 0)),
        ([1.0, 1.0, 1.0, 1.0], rgb(0, 0, 0)),
    ] {
        assert_eq!(
            device_color_to_rgb8(PdfDeviceColor::Cmyk(input)),
            Ok(expected)
        );
    }
}

#[test]
fn cmyk_preview_formula_is_explicit_and_deterministic() {
    assert_eq!(
        device_color_to_rgb8(PdfDeviceColor::Cmyk([0.25, 0.5, 0.75, 0.5])),
        Ok(rgb(96, 64, 32))
    );
}

#[test]
fn rejects_invalid_components_in_every_device_space() {
    for value in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            device_color_to_rgb8(PdfDeviceColor::Gray(value)),
            Err(ColorConversionError::InvalidComponent)
        );
        for index in 0..3 {
            let mut components = [0.5; 3];
            components[index] = value;
            assert_eq!(
                device_color_to_rgb8(PdfDeviceColor::Rgb(components)),
                Err(ColorConversionError::InvalidComponent)
            );
        }
        for index in 0..4 {
            let mut components = [0.5; 4];
            components[index] = value;
            assert_eq!(
                device_color_to_rgb8(PdfDeviceColor::Cmyk(components)),
                Err(ColorConversionError::InvalidComponent)
            );
        }
    }
}

#[test]
fn rgb8_round_trip_preserves_all_channel_byte_values() {
    for byte in 0..=u8::MAX {
        let value = f64::from(byte) / f64::from(u8::MAX);
        assert_eq!(
            device_color_to_rgb8(PdfDeviceColor::Rgb([value, 0.0, 1.0])),
            Ok(rgb(byte, 0, 255))
        );
    }
}
